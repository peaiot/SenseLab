#ifndef SENSELAB_BLE_H
#define SENSELAB_BLE_H

#include <stdint.h>

#include "senselab/status.h"

/* One bounded message at a time per direction and connection. */
#define SL_BLE_HEADER 7u
#define SL_BLE_MAX_MESSAGE 384u
#define SL_BLE_TIMEOUT_MS 3000u

typedef struct {
    uint64_t started_ms;
    uint16_t id;
    uint16_t total;
    uint16_t used;
    uint8_t bytes[SL_BLE_MAX_MESSAGE];
} sl_ble_rx_t;

/* Encode one characteristic value, excluding the ATT overhead. */
sl_status_t sl_ble_encode(uint16_t id, const uint8_t *data, uint16_t total,
                          uint16_t offset, uint8_t *out, uint16_t capacity, uint16_t *written);

/* Zero-initialize per connection. The caller supplies monotonic time and
 * expected message number. A failed fragment discards the partial message.
 * Only a complete message sets *size > 0. Bytes remain valid until next call. */
sl_status_t sl_ble_accept(sl_ble_rx_t *rx, uint16_t expected_id, uint64_t now_ms,
                          const uint8_t *frame, uint16_t length, uint16_t *size);

#endif
