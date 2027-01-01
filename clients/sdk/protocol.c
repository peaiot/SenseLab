#include "senselab/protocol.h"
#include "senselab/crc16.h"
#include <math.h>

int32_t sl_protocol_validate(const sl_protocol_read_t *r, const sl_protocol_field_t *fields)
{
    if (!r || !fields || !r->unit || r->unit > 247 || (r->function != 3 && r->function != 4)
        || !r->count || r->count > SL_PROTOCOL_MAX || !r->nfields || r->nfields > r->count
        || (uint32_t)r->address + r->count > 65536u) {
        return -1;
    }
    uint8_t used[SL_PROTOCOL_MAX] = {0};
    for (uint16_t i = 0; i < r->nfields; ++i) {
        const sl_protocol_field_t *f = &fields[i];
        uint16_t width = (uint16_t)sl_value_type_regs((sl_value_type_t)f->type);
        if (!width || f->offset + width > r->count || f->bytes > 1 || f->words >= width
            || !isfinite(f->scale) || !isfinite(f->bias) || fabs(f->scale) > 1e9
            || fabs(f->bias) > 1e9 || f->limited > 1
            || (f->limited && (!isfinite(f->minimum) || !isfinite(f->maximum)
                              || f->minimum > f->maximum))) {
            return i + 1;
        }
        for (uint16_t j = 0; j < width; ++j) {
            if (used[f->offset + j]++) return i + 1;
        }
    }
    return 0;
}

static uint8_t frame_quality(const sl_protocol_read_t *r, const uint8_t *p, uint32_t n)
{
    if (!n) return SL_SAMPLE_MISSING;
    if (n < 5 || n > 256) return SL_SAMPLE_MISMATCH;
    if (!sl_crc16_modbus_check(p, n)) return SL_SAMPLE_CRC;
    if (p[0] != r->unit) return SL_SAMPLE_MISMATCH;
    if (n == 5 && p[1] == (r->function | 0x80)) return SL_SAMPLE_EXCEPTION;
    if (p[1] != r->function || p[2] != 2 * r->count || n != 5u + p[2]) return SL_SAMPLE_MISMATCH;
    return SL_SAMPLE_GOOD;
}

int32_t sl_protocol_decode(const sl_protocol_read_t *r, const sl_protocol_field_t *fields,
                           const uint8_t *p, uint32_t n, sl_protocol_sample_t *out, uint16_t capacity)
{
    if (!r || !out || (!p && n) || capacity < r->nfields) return -1;
    int32_t status = sl_protocol_validate(r, fields);
    if (status) return status;
    uint8_t q = frame_quality(r, p, n);
    uint16_t regs[SL_PROTOCOL_MAX];
    if (q == SL_SAMPLE_GOOD) {
        for (uint16_t i = 0; i < r->count; ++i)
            regs[i] = (uint16_t)(((uint16_t)p[3 + 2*i] << 8) | p[4 + 2*i]);
    }
    for (uint16_t i = 0; i < r->nfields; ++i) {
        out[i].value = NAN;
        out[i].quality = q;
        if (q != SL_SAMPLE_GOOD) continue;
        const sl_protocol_field_t *f = &fields[i];
        sl_field_spec_t spec = {(sl_value_type_t)f->type, (sl_byte_order_t)f->bytes,
                                (sl_word_order_t)f->words, f->offset, 1, 1, 0};
        sl_field_value_t raw;
        if (sl_field_decode(regs, r->count, &spec, &raw) != SL_OK || raw.quality != SL_QUALITY_GOOD) {
            out[i].quality = SL_SAMPLE_NONFINITE;
            continue;
        }
        /* Round the product before addition, matching browser arithmetic. */
        volatile double product = raw.value * f->scale;
        double value = product + f->bias;
        if (!isfinite(value)) out[i].quality = SL_SAMPLE_NONFINITE;
        else if (f->limited && (value < f->minimum || value > f->maximum))
            out[i].quality = SL_SAMPLE_RANGE;
        else out[i].value = value;
    }
    return 0;
}
