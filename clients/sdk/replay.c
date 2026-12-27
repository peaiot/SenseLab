#include "senselab/replay.h"

#include <math.h>
#include <string.h>
#include "senselab/codec.h"
#include "senselab/modbus_rtu.h"
#include "senselab/stats.h"

static int32_t digit(uint8_t c)
{
    if (c >= '0' && c <= '9') return c - '0';
    if (c >= 'A' && c <= 'F') return c - 'A' + 10;
    if (c >= 'a' && c <= 'f') return c - 'a' + 10;
    return -1;
}

static void decode_line(const uint8_t *text, size_t len, sl_replay_row_t *row)
{
    uint8_t bytes[SL_RTU_MAX_ADU];
    size_t n = 0;
    int32_t high = -1;
    row->result = "invalid_hex";
    row->temp = row->rh = NAN;
    for (size_t i = 0; i < len; ++i) {
        if (text[i] == ' ' || text[i] == '\t') continue;
        int32_t d = digit(text[i]);
        if (d < 0) return;
        if (high < 0) {
            high = d;
        } else {
            if (n == sizeof bytes) {
                row->result = "invalid_response";
                return;
            }
            bytes[n++] = (uint8_t)(high * 16 + d);
            high = -1;
        }
    }
    if (high >= 0) return;
    const sl_rtu_read_t read = {.unit = 1, .fc = 4, .address = 0, .count = 2};
    sl_rtu_response_t response;
    sl_rtu_parse_read_frame(&read, bytes, n, &response);
    row->result = sl_rtu_result_name(response.result);
    if (response.result != SL_RTU_OK) {
        row->exception_code = response.exception_code;
        return;
    }
    const sl_field_spec_t temp = {SL_TYPE_I16, SL_BYTES_BE, SL_WORDS_HIGH_FIRST, 0, 1, 10, 0};
    const sl_field_spec_t rh = {SL_TYPE_U16, SL_BYTES_BE, SL_WORDS_HIGH_FIRST, 1, 1, 10, 0};
    sl_field_value_t t, h;
    if (sl_field_decode(response.regs, response.nregs, &temp, &t) != SL_OK ||
        sl_field_decode(response.regs, response.nregs, &rh, &h) != SL_OK ||
        t.quality != SL_QUALITY_GOOD || h.quality != SL_QUALITY_GOOD) {
        row->result = "invalid_response";
        return;
    }
    row->temp = t.value;
    /* profiles/demo.th.v1.yaml limits humidity, independently of temperature. */
    if (h.value >= 0.0 && h.value <= 100.0) row->rh = h.value;
}

sl_status_t sl_th_replay(const uint8_t *text, size_t len, sl_replay_report_t *out)
{
    if (!out) return SL_ERR_INVALID_ARG;
    memset(out, 0, sizeof *out);
    out->temp_mean = out->rh_mean = NAN;
    if (!text) return SL_ERR_INVALID_ARG;
    if (len > SL_REPLAY_MAX_TEXT) return SL_ERR_LIMIT;
    sl_stats_t temp = {0}, rh = {0};
    uint32_t line = 0;
    for (size_t start = 0; start < len; ++start) {
        ++line;
        size_t end = start;
        while (end < len && text[end] != '\n') ++end;
        size_t stop = end;
        if (stop > start && text[stop - 1] == '\r') --stop;
        while (start < stop && (text[start] == ' ' || text[start] == '\t')) ++start;
        if (start < stop) {
            if (out->count == SL_REPLAY_MAX_ROWS) {
                out->count = 0;
                return SL_ERR_LIMIT;
            }
            sl_replay_row_t *row = &out->rows[out->count++];
            row->line = line;
            decode_line(text + start, stop - start, row);
            if (isfinite(row->temp)) sl_stats_add(&temp, row->temp);
            if (isfinite(row->rh)) sl_stats_add(&rh, row->rh);
        }
        start = end;
    }
    if (!out->count) return SL_ERR_INVALID_ARG;
    out->temp_valid = temp.count;
    out->rh_valid = rh.count;
    /* A valid humidity always implies a decoded temperature for this profile. */
    out->valid = rh.count;
    sl_stats_mean(&temp, &out->temp_mean);
    sl_stats_mean(&rh, &out->rh_mean);
    return SL_OK;
}
