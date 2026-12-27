#include <math.h>

#include "senselab/codec.h"
#include "test.h"

static sl_field_spec_t spec(const char *type, uint16_t offset)
{
    sl_field_spec_t s = {0};
    s.scale_num = 1;
    s.scale_den = 1;
    s.offset = offset;
    if (sl_field_type_parse(type, &s) != SL_OK) {
        s.scale_den = 0; /* 让后续解码显式失败 */
    }
    return s;
}

void test_codec(void)
{
    sl_field_value_t v;
    sl_field_spec_t s;

    /* 类型名解析 */
    CHECK_EQ_INT(sl_field_type_parse("i16be", &s), SL_OK);
    CHECK_EQ_INT(sl_field_type_parse("f32le_ws", &s), SL_OK);
    CHECK_EQ_INT(s.type, SL_TYPE_F32);
    CHECK_EQ_INT(s.bytes, SL_BYTES_LE);
    CHECK_EQ_INT(s.words, SL_WORDS_LOW_FIRST);
    CHECK_EQ_INT(sl_field_type_parse("i16be_ws", &s), SL_ERR_INVALID_ARG);
    CHECK_EQ_INT(sl_field_type_parse("i64be", &s), SL_ERR_INVALID_ARG);
    CHECK_EQ_INT(sl_field_type_parse("u16", &s), SL_ERR_INVALID_ARG);

    /* 32 位：0x0001 0x86A0 = 100000 */
    const uint16_t u32_hi_first[] = {0x0001, 0x86A0};
    const uint16_t u32_lo_first[] = {0x86A0, 0x0001};
    s = spec("u32be", 0);
    CHECK_EQ_INT(sl_field_decode(u32_hi_first, 2, &s, &v), SL_OK);
    CHECK_NEAR(v.value, 100000.0, 0);
    s = spec("u32be_ws", 0);
    CHECK_EQ_INT(sl_field_decode(u32_lo_first, 2, &s, &v), SL_OK);
    CHECK_NEAR(v.value, 100000.0, 0);
    s = spec("u32le", 0); /* 寄存器内字节交换 */
    const uint16_t u32_byteswapped[] = {0x0100, 0xA086};
    CHECK_EQ_INT(sl_field_decode(u32_byteswapped, 2, &s, &v), SL_OK);
    CHECK_NEAR(v.value, 100000.0, 0);

    /* i32 负数：-2 = 0xFFFF 0xFFFE */
    const uint16_t i32_neg[] = {0xFFFF, 0xFFFE};
    s = spec("i32be", 0);
    CHECK_EQ_INT(sl_field_decode(i32_neg, 2, &s, &v), SL_OK);
    CHECK_NEAR(v.value, -2.0, 0);

    /* f32：23.4f = 0x41BB3333 */
    const uint16_t f32_regs[] = {0x41BB, 0x3333};
    s = spec("f32be", 0);
    CHECK_EQ_INT(sl_field_decode(f32_regs, 2, &s, &v), SL_OK);
    CHECK_NEAR(v.value, 23.4, 1e-5);

    /* NaN 位模式 → INVALID，不填替代值 */
    const uint16_t f32_nan[] = {0x7FC0, 0x0000};
    CHECK_EQ_INT(sl_field_decode(f32_nan, 2, &s, &v), SL_OK);
    CHECK_EQ_INT(v.quality, SL_QUALITY_INVALID);

    /* 越界、分母为零 */
    s = spec("u32be", 1);
    CHECK_EQ_INT(sl_field_decode(u32_hi_first, 2, &s, &v), SL_ERR_INVALID_ARG);
    s = spec("u16be", 0);
    s.scale_den = 0;
    CHECK_EQ_INT(sl_field_decode(u32_hi_first, 2, &s, &v), SL_ERR_INVALID_ARG);

    /* 倍率与偏移 */
    const uint16_t raw[] = {1000};
    s = spec("u16be", 0);
    s.scale_num = 1;
    s.scale_den = 100;
    s.bias = -5.0;
    CHECK_EQ_INT(sl_field_decode(raw, 1, &s, &v), SL_OK);
    CHECK_NEAR(v.value, 5.0, 1e-12);
    CHECK_EQ_INT(v.quality, SL_QUALITY_GOOD);
}
