#include "senselab/ble.h"

#include <string.h>

static void put16(uint8_t *p, uint16_t value)
{
    p[0] = (uint8_t)value;
    p[1] = (uint8_t)(value >> 8);
}

static uint16_t get16(const uint8_t *p)
{
    return (uint16_t)(p[0] | ((uint16_t)p[1] << 8));
}

sl_status_t sl_ble_encode(uint16_t id, const uint8_t *data, uint16_t total,
                          uint16_t offset, uint8_t *out, uint16_t capacity, uint16_t *written)
{
    if (!written) return SL_ERR_INVALID_ARG;
    *written = 0;
    if (!data || !out || !id || offset >= total) return SL_ERR_INVALID_ARG;
    if (total > SL_BLE_MAX_MESSAGE || capacity <= SL_BLE_HEADER) return SL_ERR_LINK_LIMIT;

    uint16_t count = (uint16_t)(total - offset);
    if (count > capacity - SL_BLE_HEADER) count = (uint16_t)(capacity - SL_BLE_HEADER);
    put16(out, id);
    put16(out + 2, total);
    put16(out + 4, offset);
    out[6] = (uint8_t)(offset + count == total);
    memcpy(out + SL_BLE_HEADER, data + offset, count);
    *written = (uint16_t)(SL_BLE_HEADER + count);
    return SL_OK;
}

sl_status_t sl_ble_accept(sl_ble_rx_t *rx, uint16_t expected_id, uint64_t now_ms,
                          const uint8_t *frame, uint16_t length, uint16_t *size)
{
    if (!rx || !size) return SL_ERR_INVALID_ARG;
    *size = 0;
    uint16_t used = rx->used;
    rx->used = 0;
    if (!frame || length <= SL_BLE_HEADER || !expected_id) return SL_ERR_INVALID_ARG;

    uint16_t id = get16(frame);
    uint16_t total = get16(frame + 2);
    uint16_t offset = get16(frame + 4);
    uint16_t count = (uint16_t)(length - SL_BLE_HEADER);
    if (total > SL_BLE_MAX_MESSAGE) return SL_ERR_LINK_LIMIT;
    if (id != expected_id || offset != used || offset >= total || count > total - offset ||
        frame[6] != (uint8_t)(offset + count == total)) {
        return SL_ERR_INVALID_ARG;
    }
    if (used == 0) {
        rx->started_ms = now_ms;
        rx->id = id;
        rx->total = total;
    } else {
        if (rx->id != id || rx->total != total) return SL_ERR_CONFLICT;
        if (now_ms < rx->started_ms || now_ms - rx->started_ms >= SL_BLE_TIMEOUT_MS)
            return SL_ERR_NOT_READY;
    }
    memcpy(rx->bytes + used, frame + SL_BLE_HEADER, count);
    if (frame[6]) *size = total;
    else rx->used = (uint16_t)(used + count);
    return SL_OK;
}
