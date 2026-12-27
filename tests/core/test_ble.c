#include "test.h"
#include "senselab/ble.h"

#include <string.h>

void test_ble(void)
{
    /* Hand-encoded message 0x1234: three bytes, then two. */
    const uint8_t first[] = {0x34, 0x12, 5, 0, 0, 0, 0, 'h', 'e', 'l'};
    const uint8_t last[] = {0x34, 0x12, 5, 0, 3, 0, 1, 'l', 'o'};
    sl_ble_rx_t rx = {0};
    uint16_t size, written;
    uint8_t frame[514];
    CHECK_EQ_INT(sl_ble_encode(0x1234, (const uint8_t *)"hello", 5, 0, frame, 10, &written), SL_OK);
    CHECK_EQ_INT(written, sizeof first);
    CHECK(memcmp(frame, first, written) == 0);
    CHECK_EQ_INT(sl_ble_encode(0x1234, (const uint8_t *)"hello", 5, 3, frame, 10, &written), SL_OK);
    CHECK_EQ_INT(written, sizeof last);
    CHECK(memcmp(frame, last, written) == 0);

    CHECK_EQ_INT(sl_ble_accept(&rx, 0x1234, 0, last, sizeof last, &size), SL_ERR_INVALID_ARG);
    CHECK_EQ_INT(sl_ble_accept(&rx, 0x1234, 1, first, sizeof first, &size), SL_OK);
    CHECK_EQ_INT(sl_ble_accept(&rx, 0x1234, 2, first, sizeof first, &size), SL_ERR_INVALID_ARG);
    CHECK_EQ_INT(rx.used, 0);
    CHECK_EQ_INT(sl_ble_accept(&rx, 0x1234, 3, first, sizeof first, &size), SL_OK);
    CHECK_EQ_INT(sl_ble_accept(&rx, 0x1234, 3003, last, sizeof last, &size), SL_ERR_NOT_READY);
    CHECK_EQ_INT(size, 0);
    CHECK_EQ_INT(sl_ble_accept(&rx, 0x1234, 4, first, sizeof first, &size), SL_OK);
    CHECK_EQ_INT(sl_ble_accept(&rx, 0x1234, 3003, last, sizeof last, &size), SL_OK);
    CHECK_EQ_INT(size, 5);
    CHECK(memcmp(rx.bytes, "hello", 5) == 0);

    uint8_t payload[385];
    for (uint16_t i = 0; i < sizeof payload; ++i) payload[i] = (uint8_t)i;
    CHECK_EQ_INT(sl_ble_encode(1, payload, 385, 0, frame, 20, &written), SL_ERR_LINK_LIMIT);
    CHECK_EQ_INT(sl_ble_encode(1, payload, 1, 0, frame, 7, &written), SL_ERR_LINK_LIMIT);
    const uint16_t capacities[] = {20, 64, 182, 244, 514};
    for (uint16_t k = 0; k < 5; ++k) {
        uint16_t offset = 0;
        while (offset < 384) {
            CHECK_EQ_INT(sl_ble_encode(1, payload, 384, offset, frame, capacities[k], &written), SL_OK);
            CHECK(written <= capacities[k]);
            if (written <= SL_BLE_HEADER) break;
            offset = (uint16_t)(offset + written - SL_BLE_HEADER);
            CHECK_EQ_INT(sl_ble_accept(&rx, 1, 0, frame, written, &size), SL_OK);
            CHECK_EQ_INT(size, offset == 384 ? 384 : 0);
        }
        CHECK(memcmp(rx.bytes, payload, 384) == 0);
    }
}
