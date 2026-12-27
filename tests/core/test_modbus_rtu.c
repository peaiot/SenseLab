#include <string.h>

#include "senselab/codec.h"
#include "senselab/modbus_rtu.h"
#include "test.h"

static const sl_rtu_read_t TH_READ = {.unit = 1, .fc = 4, .address = 0, .count = 2};

static void build(void)
{
    const uint8_t expect[] = {0x01, 0x04, 0x00, 0x00, 0x00, 0x02, 0x71, 0xCB};
    uint8_t out[SL_RTU_REQ_LEN];
    CHECK_EQ_INT(sl_rtu_build_read(&TH_READ, out, sizeof out), 8);
    CHECK(memcmp(out, expect, sizeof expect) == 0);

    sl_rtu_read_t r = TH_READ;
    r.unit = 0; /* 广播禁止 */
    CHECK_EQ_INT(sl_rtu_build_read(&r, out, sizeof out), 0);
    r = TH_READ;
    r.fc = 6;
    CHECK_EQ_INT(sl_rtu_build_read(&r, out, sizeof out), 0);
    r = TH_READ;
    r.count = 9;
    CHECK_EQ_INT(sl_rtu_build_read(&r, out, sizeof out), 0);
    r = TH_READ;
    r.address = 0xFFFF;
    r.count = 2;
    CHECK_EQ_INT(sl_rtu_build_read(&r, out, sizeof out), 0);
    CHECK_EQ_INT(sl_rtu_build_read(&TH_READ, out, 7), 0);
}

static void normal_and_negative(void)
{
    const uint8_t rsp[] = {0x01, 0x04, 0x04, 0x00, 0xEA, 0x02, 0x29, 0x1A, 0xCE};
    const uint8_t neg[] = {0x01, 0x04, 0x04, 0xFF, 0x9C, 0x02, 0x29, 0xCB, 0x00};
    sl_field_spec_t temp = {0}, rh = {0};
    CHECK_EQ_INT(sl_field_type_parse("i16be", &temp), SL_OK);
    CHECK_EQ_INT(sl_field_type_parse("u16be", &rh), SL_OK);
    temp.offset = 0, temp.scale_num = 1, temp.scale_den = 10;
    rh.offset = 1, rh.scale_num = 1, rh.scale_den = 10;

    sl_rtu_response_t r;
    sl_field_value_t v;
    sl_rtu_parse_read_response(&TH_READ, rsp, sizeof rsp, &r);
    CHECK_EQ_INT(r.result, SL_RTU_OK);
    CHECK_EQ_INT(r.frame_len, 9);
    CHECK_EQ_INT(r.nregs, 2);
    CHECK_EQ_INT(r.regs[0], 234);
    CHECK_EQ_INT(r.regs[1], 553);
    CHECK_EQ_INT(sl_field_decode(r.regs, r.nregs, &temp, &v), SL_OK);
    CHECK_NEAR(v.value, 23.4, 1e-9);
    CHECK_EQ_INT(sl_field_decode(r.regs, r.nregs, &rh, &v), SL_OK);
    CHECK_NEAR(v.value, 55.3, 1e-9);

    sl_rtu_parse_read_response(&TH_READ, neg, sizeof neg, &r);
    CHECK_EQ_INT(r.result, SL_RTU_OK);
    CHECK_EQ_INT(sl_field_decode(r.regs, r.nregs, &temp, &v), SL_OK);
    CHECK_NEAR(v.value, -10.0, 1e-9);
    CHECK_EQ_INT(sl_field_decode(r.regs, r.nregs, &rh, &v), SL_OK);
    CHECK_NEAR(v.value, 55.3, 1e-9);
}

static void corrupt_and_partial(void)
{
    const uint8_t bad[] = {0x01, 0x04, 0x04, 0x00, 0xEA, 0x02, 0x29, 0x1A, 0xCF};
    const uint8_t rsp[] = {0x01, 0x04, 0x04, 0x00, 0xEA, 0x02, 0x29, 0x1A, 0xCE};
    sl_rtu_response_t r;

    sl_rtu_parse_read_response(&TH_READ, bad, sizeof bad, &r);
    CHECK_EQ_INT(r.result, SL_RTU_CRC_ERROR);
    CHECK_EQ_INT(r.nregs, 0); /* 坏帧不产生值 */

    /* 逐字节到达：完整前均为 INCOMPLETE，不依赖单次 read 长度。 */
    for (size_t n = 0; n < sizeof rsp; ++n) {
        sl_rtu_parse_read_response(&TH_READ, rsp, n, &r);
        CHECK_EQ_INT(r.result, SL_RTU_INCOMPLETE);
    }
    /* 尾随字节不计入帧。 */
    uint8_t longer[12];
    memcpy(longer, rsp, sizeof rsp);
    longer[9] = 0x01, longer[10] = 0x04, longer[11] = 0x04;
    sl_rtu_parse_read_response(&TH_READ, longer, sizeof longer, &r);
    CHECK_EQ_INT(r.result, SL_RTU_OK);
    CHECK_EQ_INT(r.frame_len, 9);
}

static void mismatch_and_exception(void)
{
    sl_rtu_response_t r;
    const uint8_t wrong_unit[] = {0x02, 0x04, 0x04, 0x00, 0xEA, 0x02, 0x29, 0x1A, 0xCE};
    sl_rtu_parse_read_response(&TH_READ, wrong_unit, sizeof wrong_unit, &r);
    CHECK_EQ_INT(r.result, SL_RTU_INVALID_RESPONSE);

    const uint8_t wrong_fc[] = {0x01, 0x03, 0x04, 0x00, 0xEA, 0x02, 0x29, 0x1A, 0xCE};
    sl_rtu_parse_read_response(&TH_READ, wrong_fc, sizeof wrong_fc, &r);
    CHECK_EQ_INT(r.result, SL_RTU_INVALID_RESPONSE);

    /* 异常响应 01 84 02 + CRC 0xC1C2（低字节先发 C2 C1）；由独立 Python 实现算出，
     * 同一实现对规范示例 01 83 02 得到 C0 F1。 */
    const uint8_t exc[] = {0x01, 0x84, 0x02, 0xC2, 0xC1};
    sl_rtu_parse_read_response(&TH_READ, exc, sizeof exc, &r);
    CHECK_EQ_INT(r.result, SL_RTU_EXCEPTION);
    CHECK_EQ_INT(r.exception_code, 2);
    CHECK_EQ_INT(r.nregs, 0);

    const uint8_t exc_bad[] = {0x01, 0x84, 0x02, 0xC2, 0xC2};
    sl_rtu_parse_read_response(&TH_READ, exc_bad, sizeof exc_bad, &r);
    CHECK_EQ_INT(r.result, SL_RTU_CRC_ERROR);
}

void test_modbus_rtu(void)
{
    build();
    normal_and_negative();
    corrupt_and_partial();
    mismatch_and_exception();
}
