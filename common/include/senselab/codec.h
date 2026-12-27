#ifndef SENSELAB_CODEC_H
#define SENSELAB_CODEC_H

#include <stddef.h>
#include <stdint.h>

#include "senselab/status.h"

/*
 * 寄存器字段解码（Runtime §3.2）。寄存器按线上顺序给出，每个寄存器为
 * 线上两字节组成的 16 位值（高字节先到）。多寄存器值必须显式声明字节序
 * 与字序，禁止按主机内存布局转换。
 */

typedef enum {
    SL_TYPE_I16 = 0,
    SL_TYPE_U16,
    SL_TYPE_I32,
    SL_TYPE_U32,
    SL_TYPE_F32,
} sl_value_type_t;

typedef enum {
    SL_BYTES_BE = 0, /* 寄存器内高字节在前（Modbus 默认） */
    SL_BYTES_LE,     /* 寄存器内字节交换 */
} sl_byte_order_t;

typedef enum {
    SL_WORDS_HIGH_FIRST = 0, /* 高位寄存器在前 */
    SL_WORDS_LOW_FIRST,
} sl_word_order_t;

typedef struct {
    sl_value_type_t type;
    sl_byte_order_t bytes;
    sl_word_order_t words;
    uint16_t offset; /* 以寄存器计 */
    int32_t scale_num;
    int32_t scale_den; /* 部署时拒绝 0 */
    double bias;
} sl_field_spec_t;

typedef struct {
    double value;
    sl_quality_t quality; /* GOOD 或 INVALID */
} sl_field_value_t;

/* 类型占用的寄存器数，未知类型返回 0。 */
unsigned sl_value_type_regs(sl_value_type_t t);

/* 解析 "i16be" "u32le" "f32be_ws" 形式的类型名（_ws 表示低字在前）。 */
sl_status_t sl_field_type_parse(const char *name, sl_field_spec_t *spec);

/*
 * 解码并换算：value = raw * scale_num / scale_den + bias。
 * 越界、非有限值、分母为零返回 INVALID_ARG 或 quality=INVALID，不写入替代值。
 */
sl_status_t sl_field_decode(const uint16_t *regs, size_t nregs, const sl_field_spec_t *spec,
                            sl_field_value_t *out);

#endif
