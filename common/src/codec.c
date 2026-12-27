#include "senselab/codec.h"

#include <math.h>
#include <string.h>

unsigned sl_value_type_regs(sl_value_type_t t)
{
    switch (t) {
    case SL_TYPE_I16:
    case SL_TYPE_U16:
        return 1;
    case SL_TYPE_I32:
    case SL_TYPE_U32:
    case SL_TYPE_F32:
        return 2;
    }
    return 0;
}

sl_status_t sl_field_type_parse(const char *name, sl_field_spec_t *spec)
{
    static const struct {
        const char *prefix;
        sl_value_type_t type;
    } types[] = {
        {"i16", SL_TYPE_I16}, {"u16", SL_TYPE_U16}, {"i32", SL_TYPE_I32},
        {"u32", SL_TYPE_U32}, {"f32", SL_TYPE_F32},
    };
    if (name == NULL || spec == NULL || strlen(name) < 5) {
        return SL_ERR_INVALID_ARG;
    }
    size_t i;
    for (i = 0; i < sizeof types / sizeof types[0]; ++i) {
        if (strncmp(name, types[i].prefix, 3) == 0) {
            break;
        }
    }
    if (i == sizeof types / sizeof types[0]) {
        return SL_ERR_INVALID_ARG;
    }
    const char *rest = name + 3;
    sl_byte_order_t bytes;
    if (strncmp(rest, "be", 2) == 0) {
        bytes = SL_BYTES_BE;
    } else if (strncmp(rest, "le", 2) == 0) {
        bytes = SL_BYTES_LE;
    } else {
        return SL_ERR_INVALID_ARG;
    }
    rest += 2;
    sl_word_order_t words = SL_WORDS_HIGH_FIRST;
    if (strcmp(rest, "_ws") == 0) {
        if (sl_value_type_regs(types[i].type) < 2) {
            return SL_ERR_INVALID_ARG;
        }
        words = SL_WORDS_LOW_FIRST;
    } else if (*rest != '\0') {
        return SL_ERR_INVALID_ARG;
    }
    spec->type = types[i].type;
    spec->bytes = bytes;
    spec->words = words;
    return SL_OK;
}

static uint16_t reg_at(const uint16_t *regs, size_t idx, sl_byte_order_t bytes)
{
    uint16_t r = regs[idx];
    if (bytes == SL_BYTES_LE) {
        return (uint16_t)((r << 8) | (r >> 8));
    }
    return r;
}

sl_status_t sl_field_decode(const uint16_t *regs, size_t nregs, const sl_field_spec_t *spec,
                            sl_field_value_t *out)
{
    if (regs == NULL || spec == NULL || out == NULL || spec->scale_den == 0) {
        return SL_ERR_INVALID_ARG;
    }
    unsigned width = sl_value_type_regs(spec->type);
    if (width == 0 || (size_t)spec->offset + width > nregs) {
        return SL_ERR_INVALID_ARG;
    }

    double raw;
    if (width == 1) {
        uint16_t r = reg_at(regs, spec->offset, spec->bytes);
        raw = spec->type == SL_TYPE_I16 ? (double)(int16_t)r : (double)r;
    } else {
        uint16_t a = reg_at(regs, spec->offset, spec->bytes);
        uint16_t b = reg_at(regs, (size_t)spec->offset + 1, spec->bytes);
        uint32_t u = spec->words == SL_WORDS_HIGH_FIRST ? ((uint32_t)a << 16) | b
                                                        : ((uint32_t)b << 16) | a;
        switch (spec->type) {
        case SL_TYPE_I32:
            raw = (double)(int32_t)u;
            break;
        case SL_TYPE_U32:
            raw = (double)u;
            break;
        default: {
            float f;
            memcpy(&f, &u, sizeof f); /* IEEE-754 binary32，位模式已按声明顺序组装 */
            raw = (double)f;
            break;
        }
        }
    }

    double v = raw * (double)spec->scale_num / (double)spec->scale_den + spec->bias;
    if (!isfinite(v)) {
        out->value = 0.0;
        out->quality = SL_QUALITY_INVALID;
        return SL_OK;
    }
    out->value = v;
    out->quality = SL_QUALITY_GOOD;
    return SL_OK;
}
