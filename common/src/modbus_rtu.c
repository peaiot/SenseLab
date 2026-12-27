#include "senselab/modbus_rtu.h"

#include <string.h>

#include "senselab/crc16.h"

sl_rtu_result_t sl_rtu_read_validate(const sl_rtu_read_t *req)
{
    if (req == NULL || req->unit < 1 || req->unit > 247 || (req->fc != 3 && req->fc != 4) ||
        req->count < 1 || req->count > SL_RTU_MAX_READ_REGS ||
        (uint32_t)req->address + req->count > 0x10000u) {
        return SL_RTU_BAD_REQUEST;
    }
    return SL_RTU_OK;
}

size_t sl_rtu_build_read(const sl_rtu_read_t *req, uint8_t *out, size_t out_cap)
{
    if (out == NULL || out_cap < SL_RTU_REQ_LEN || sl_rtu_read_validate(req) != SL_RTU_OK) {
        return 0;
    }
    out[0] = req->unit;
    out[1] = req->fc;
    out[2] = (uint8_t)(req->address >> 8);
    out[3] = (uint8_t)(req->address & 0xFFu);
    out[4] = (uint8_t)(req->count >> 8);
    out[5] = (uint8_t)(req->count & 0xFFu);
    uint16_t crc = sl_crc16_modbus(out, 6);
    out[6] = (uint8_t)(crc & 0xFFu);
    out[7] = (uint8_t)(crc >> 8);
    return SL_RTU_REQ_LEN;
}

static void set(sl_rtu_response_t *out, sl_rtu_result_t r, size_t frame_len)
{
    out->result = r;
    out->frame_len = frame_len;
}

void sl_rtu_parse_read_response(const sl_rtu_read_t *req, const uint8_t *buf, size_t len,
                                sl_rtu_response_t *out)
{
    if (out == NULL) {
        return;
    }
    memset(out, 0, sizeof *out);
    if (sl_rtu_read_validate(req) != SL_RTU_OK || (buf == NULL && len > 0)) {
        set(out, SL_RTU_BAD_REQUEST, 0);
        return;
    }
    if (len < 2) {
        set(out, SL_RTU_INCOMPLETE, 0);
        return;
    }
    if (buf[0] != req->unit) {
        set(out, SL_RTU_INVALID_RESPONSE, 0);
        return;
    }

    /* 异常响应：功能码最高位置 1，固定 5 字节。 */
    if (buf[1] == (uint8_t)(req->fc | 0x80u)) {
        if (len < 5) {
            set(out, SL_RTU_INCOMPLETE, 5);
            return;
        }
        if (!sl_crc16_modbus_check(buf, 5)) {
            set(out, SL_RTU_CRC_ERROR, 5);
            return;
        }
        out->exception_code = buf[2];
        set(out, SL_RTU_EXCEPTION, 5);
        return;
    }
    if (buf[1] != req->fc) {
        set(out, SL_RTU_INVALID_RESPONSE, 0);
        return;
    }
    if (len < 3) {
        set(out, SL_RTU_INCOMPLETE, 0);
        return;
    }

    size_t expect_bytes = (size_t)req->count * 2u;
    size_t frame_len = 3u + expect_bytes + 2u;
    if (buf[2] != expect_bytes) {
        /* 字节数与请求不符：若能凑齐按其声明长度核对 CRC 以区分坏帧与错配。 */
        size_t declared = 3u + (size_t)buf[2] + 2u;
        if (len >= declared && !sl_crc16_modbus_check(buf, declared)) {
            set(out, SL_RTU_CRC_ERROR, declared);
        } else {
            set(out, SL_RTU_INVALID_RESPONSE, len >= declared ? declared : 0);
        }
        return;
    }
    if (len < frame_len) {
        set(out, SL_RTU_INCOMPLETE, frame_len);
        return;
    }
    if (!sl_crc16_modbus_check(buf, frame_len)) {
        set(out, SL_RTU_CRC_ERROR, frame_len);
        return;
    }
    for (uint16_t i = 0; i < req->count; ++i) {
        out->regs[i] = (uint16_t)(((uint16_t)buf[3 + 2 * i] << 8) | buf[4 + 2 * i]);
    }
    out->nregs = req->count;
    set(out, SL_RTU_OK, frame_len);
}

void sl_rtu_parse_read_frame(const sl_rtu_read_t *req, const uint8_t *buf, size_t len,
                             sl_rtu_response_t *out)
{
    sl_rtu_parse_read_response(req, buf, len, out);
    if (out && out->frame_len && len > out->frame_len) {
        memset(out, 0, sizeof *out);
        set(out, SL_RTU_INVALID_RESPONSE, len);
    }
}

const char *sl_rtu_result_name(sl_rtu_result_t r)
{
    switch (r) {
    case SL_RTU_OK:
        return "ok";
    case SL_RTU_INCOMPLETE:
        return "incomplete";
    case SL_RTU_CRC_ERROR:
        return "crc_error";
    case SL_RTU_EXCEPTION:
        return "exception";
    case SL_RTU_INVALID_RESPONSE:
        return "invalid_response";
    case SL_RTU_BAD_REQUEST:
        return "bad_request";
    }
    return "?";
}
