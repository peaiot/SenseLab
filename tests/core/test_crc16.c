/* 向量来源：系统设计附录 A、Runtime §4.2（手工给定，非被测代码生成）。 */
#include "senselab/crc16.h"
#include "test.h"

void test_crc16(void)
{
    const uint8_t req[] = {0x01, 0x04, 0x00, 0x00, 0x00, 0x02, 0x71, 0xCB};
    const uint8_t rsp[] = {0x01, 0x04, 0x04, 0x00, 0xEA, 0x02, 0x29, 0x1A, 0xCE};
    const uint8_t neg[] = {0x01, 0x04, 0x04, 0xFF, 0x9C, 0x02, 0x29, 0xCB, 0x00};
    const uint8_t bad[] = {0x01, 0x04, 0x04, 0x00, 0xEA, 0x02, 0x29, 0x1A, 0xCF};

    CHECK_EQ_INT(sl_crc16_modbus(req, 6), 0xCB71);
    CHECK_EQ_INT(sl_crc16_modbus(rsp, 7), 0xCE1A);
    CHECK(sl_crc16_modbus_check(req, sizeof req));
    CHECK(sl_crc16_modbus_check(rsp, sizeof rsp));
    CHECK(sl_crc16_modbus_check(neg, sizeof neg));
    CHECK(!sl_crc16_modbus_check(bad, sizeof bad));
    CHECK(!sl_crc16_modbus_check(req, 2));
    CHECK_EQ_INT(sl_crc16_modbus(NULL, 0), 0xFFFF);
}
