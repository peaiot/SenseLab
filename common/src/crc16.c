#include "senselab/crc16.h"

uint16_t sl_crc16_modbus(const uint8_t *data, size_t len)
{
    uint16_t crc = 0xFFFFu;
    for (size_t i = 0; i < len; ++i) {
        crc ^= data[i];
        for (int b = 0; b < 8; ++b) {
            if (crc & 1u) {
                crc = (uint16_t)((crc >> 1) ^ 0xA001u);
            } else {
                crc = (uint16_t)(crc >> 1);
            }
        }
    }
    return crc;
}

int sl_crc16_modbus_check(const uint8_t *frame, size_t len)
{
    if (frame == NULL || len < 3) {
        return 0;
    }
    uint16_t crc = sl_crc16_modbus(frame, len - 2);
    return frame[len - 2] == (uint8_t)(crc & 0xFFu) && frame[len - 1] == (uint8_t)(crc >> 8);
}
