#ifndef SENSELAB_CRC16_H
#define SENSELAB_CRC16_H

#include <stddef.h>
#include <stdint.h>

/* Modbus CRC-16（多项式 0xA001 反射，初值 0xFFFF）。线上低字节先发。 */
uint16_t sl_crc16_modbus(const uint8_t *data, size_t len);

/* 校验以 CRC 结尾的完整帧，len 含两字节 CRC。 */
int sl_crc16_modbus_check(const uint8_t *frame, size_t len);

#endif
