#include "senselab/pkg_format.h"

#include <math.h>
#include <string.h>

#define PKG_MAGIC_0 0x53u /* 'S' */
#define PKG_MAGIC_1 0x4Cu /* 'L' */
#define PKG_MAGIC_2 0x50u /* 'P' */
#define PKG_MAGIC_3 0x4Bu /* 'K' */

#define PKG_READ_HDR_LEN 16u
#define PKG_FIELD_WIRE_LEN 88u

static uint16_t u16_le(const uint8_t *p)
{
    return (uint16_t)((uint16_t)p[0] | ((uint16_t)p[1] << 8));
}

static uint32_t u32_le(const uint8_t *p)
{
    return (uint32_t)p[0] | ((uint32_t)p[1] << 8) | ((uint32_t)p[2] << 16) |
           ((uint32_t)p[3] << 24);
}

static double f64_le(const uint8_t *p)
{
    uint64_t bits = 0;
    for (unsigned i = 0; i < 8u; ++i) {
        bits |= ((uint64_t)p[i]) << (8u * i);
    }
    double v = 0.0;
    memcpy(&v, &bits, sizeof v);
    return v;
}

sl_status_t sl_pkg_validate(const uint8_t *raw, size_t len, sl_pkg_t *out)
{
    if (raw == NULL || len < SL_PKG_HDR_LEN + PKG_READ_HDR_LEN || out == NULL) {
        return SL_ERR_INVALID_ARG;
    }
    if (raw[0] != PKG_MAGIC_0 || raw[1] != PKG_MAGIC_1 || raw[2] != PKG_MAGIC_2 ||
        raw[3] != PKG_MAGIC_3) {
        return SL_ERR_INVALID_ARG;
    }

    uint16_t schema_ver = u16_le(raw + 4);
    uint16_t min_rt = u16_le(raw + 6);
    if (schema_ver != SL_PKG_SCHEMA_V1 || min_rt > SL_PKG_RUNTIME_MAJOR) {
        return SL_ERR_VERSION;
    }

    uint32_t revision = u32_le(raw + 8);
    uint32_t codec_id = u32_le(raw + 12);
    if (revision == 0) {
        return SL_ERR_INVALID_ARG;
    }
    if (codec_id != SL_PKG_CODEC_MODBUS_RTU_V1) {
        return SL_ERR_UNSUPPORTED;
    }

    uint32_t payload_len = u32_le(raw + 144);
    if (len != SL_PKG_HDR_LEN + (size_t)payload_len || payload_len < PKG_READ_HDR_LEN) {
        return SL_ERR_INVALID_ARG;
    }

    /* 校验载荷 SHA-256 完整性 */
    const uint8_t *payload = raw + SL_PKG_HDR_LEN;
    uint8_t actual_payload_hash[SL_SHA256_LEN];
    sl_sha256(payload, payload_len, actual_payload_hash);
    if (memcmp(actual_payload_hash, raw + 112, SL_SHA256_LEN) != 0) {
        return SL_ERR_CONFLICT;
    }

    sl_pkg_t parsed;
    memset(&parsed, 0, sizeof parsed);
    memcpy(parsed.package_id, raw + 16, SL_PKG_ID_MAX);
    parsed.package_id[SL_PKG_ID_MAX - 1u] = '\0';
    memcpy(parsed.model, raw + 48, SL_PKG_MODEL_MAX);
    parsed.model[SL_PKG_MODEL_MAX - 1u] = '\0';
    if (parsed.package_id[0] == '\0') {
        return SL_ERR_INVALID_ARG;
    }
    parsed.revision = revision;
    parsed.codec_id = codec_id;
    memcpy(parsed.kb_digest, raw + 80, SL_SHA256_LEN);

    parsed.serial.baud = u32_le(payload);
    parsed.serial.data_bits = payload[4];
    parsed.serial.parity = (char)payload[5];
    parsed.serial.stop_bits = payload[6];
    if (parsed.serial.baud == 0 || parsed.serial.data_bits != 8u ||
        (parsed.serial.parity != 'N' && parsed.serial.parity != 'E' &&
         parsed.serial.parity != 'O') ||
        (parsed.serial.stop_bits != 1u && parsed.serial.stop_bits != 2u)) {
        return SL_ERR_INVALID_ARG;
    }

    parsed.read.unit = payload[8];
    parsed.read.fc = payload[9];
    parsed.read.address = u16_le(payload + 10);
    parsed.read.count = u16_le(payload + 12);
    parsed.nfields = payload[14];
    if (sl_rtu_read_validate(&parsed.read) != SL_RTU_OK || parsed.nfields == 0 ||
        parsed.nfields > SL_JOB_MAX_FIELDS) {
        return SL_ERR_INVALID_ARG;
    }
    if ((size_t)payload_len != PKG_READ_HDR_LEN + (size_t)parsed.nfields * PKG_FIELD_WIRE_LEN) {
        return SL_ERR_INVALID_ARG;
    }

    for (uint8_t i = 0; i < parsed.nfields; ++i) {
        const uint8_t *fp = payload + PKG_READ_HDR_LEN + (size_t)i * PKG_FIELD_WIRE_LEN;
        sl_pkg_field_t *f = &parsed.fields[i];
        memcpy(f->id, fp, SL_JOB_FIELD_ID_MAX);
        f->id[SL_JOB_FIELD_ID_MAX - 1u] = '\0';
        memcpy(f->unit, fp + 32, SL_PKG_UNIT_MAX);
        f->unit[SL_PKG_UNIT_MAX - 1u] = '\0';
        if (f->id[0] == '\0') {
            return SL_ERR_INVALID_ARG;
        }
        uint8_t tp = fp[48];
        uint8_t bo = fp[49];
        uint8_t wo = fp[50];
        uint8_t hr = fp[51];
        if (tp > SL_TYPE_F32 || bo > SL_BYTES_LE || wo > SL_WORDS_LOW_FIRST) {
            return SL_ERR_INVALID_ARG;
        }
        f->spec.type = (sl_value_type_t)tp;
        f->spec.bytes = (sl_byte_order_t)bo;
        f->spec.words = (sl_word_order_t)wo;
        f->spec.offset = u16_le(fp + 52);
        f->spec.scale_num = (int32_t)u32_le(fp + 56);
        f->spec.scale_den = (int32_t)u32_le(fp + 60);
        f->spec.bias = f64_le(fp + 64);
        f->has_range = hr != 0;
        f->range_min = f64_le(fp + 72);
        f->range_max = f64_le(fp + 80);

        unsigned width = sl_value_type_regs(f->spec.type);
        if (width == 0 || f->spec.scale_den == 0 || !isfinite(f->spec.bias) ||
            (uint32_t)f->spec.offset + width > parsed.read.count) {
            return SL_ERR_INVALID_ARG;
        }
        if (f->has_range &&
            (!isfinite(f->range_min) || !isfinite(f->range_max) || f->range_min > f->range_max)) {
            return SL_ERR_INVALID_ARG;
        }
    }

    sl_sha256(raw, len, parsed.pkg_digest);
    *out = parsed;
    return SL_OK;
}

sl_rtu_result_t sl_pkg_decode_response(const sl_pkg_t *pkg, const uint8_t *frame, size_t len,
                                       sl_field_value_t out_values[SL_JOB_MAX_FIELDS])
{
    if (pkg == NULL || out_values == NULL) {
        return SL_RTU_BAD_REQUEST;
    }
    for (uint8_t i = 0; i < SL_JOB_MAX_FIELDS; ++i) {
        out_values[i].value = 0.0;
        out_values[i].quality = SL_QUALITY_INVALID;
    }
    sl_rtu_response_t rsp;
    sl_rtu_parse_read_response(&pkg->read, frame, len, &rsp);
    if (rsp.result != SL_RTU_OK) {
        return rsp.result;
    }
    for (uint8_t i = 0; i < pkg->nfields; ++i) {
        const sl_pkg_field_t *f = &pkg->fields[i];
        sl_field_value_t fv;
        if (sl_field_decode(rsp.regs, rsp.nregs, &f->spec, &fv) == SL_OK &&
            fv.quality == SL_QUALITY_GOOD) {
            if (f->has_range && (fv.value < f->range_min || fv.value > f->range_max)) {
                fv.quality = SL_QUALITY_INVALID;
            }
            out_values[i] = fv;
        }
    }
    return SL_RTU_OK;
}
