#ifndef SENSELAB_MODBUS_RTU_H
#define SENSELAB_MODBUS_RTU_H

#include <stddef.h>
#include <stdint.h>

/*
 * 首版 Modbus RTU 编解码：仅 FC03 / FC04 单从站连续读块（系统设计 §9.1、附录 A）。
 * 不涉及帧间隔与超时，这些由调度器基于注入时钟处理。
 */

#define SL_RTU_REQ_LEN 8u
#define SL_RTU_MAX_READ_REGS 8u /* 首版能力上限 */
#define SL_RTU_MAX_ADU 256u

typedef struct {
    uint8_t unit;    /* 1..247，禁止广播 */
    uint8_t fc;      /* 3 或 4 */
    uint16_t address;
    uint16_t count;  /* 1..SL_RTU_MAX_READ_REGS */
} sl_rtu_read_t;

typedef enum {
    SL_RTU_OK = 0,
    SL_RTU_INCOMPLETE,       /* 需要更多字节 */
    SL_RTU_CRC_ERROR,        /* 长度符合但 CRC 不符 */
    SL_RTU_EXCEPTION,        /* 合法异常响应 */
    SL_RTU_INVALID_RESPONSE, /* 从站、功能码、字节数不匹配或超长 */
    SL_RTU_BAD_REQUEST,      /* 读参数越界 */
} sl_rtu_result_t;

typedef struct {
    sl_rtu_result_t result;
    size_t frame_len;          /* 已判定帧的长度（INCOMPLETE 时为期望长度，未知为 0） */
    uint8_t exception_code;    /* 仅 EXCEPTION */
    uint16_t regs[SL_RTU_MAX_READ_REGS];
    uint16_t nregs;
} sl_rtu_response_t;

/* 校验读参数，合法返回 SL_RTU_OK，否则 SL_RTU_BAD_REQUEST。 */
sl_rtu_result_t sl_rtu_read_validate(const sl_rtu_read_t *req);

/* 生成 8 字节读请求，out 至少 SL_RTU_REQ_LEN。返回写入字节数，参数非法返回 0。 */
size_t sl_rtu_build_read(const sl_rtu_read_t *req, uint8_t *out, size_t out_cap);

/*
 * 按请求解析应答。buf 是从应答起点开始累积的字节，可能不完整。
 * 不依赖单次 read 的块边界；多余尾随字节不计入 frame_len。
 */
void sl_rtu_parse_read_response(const sl_rtu_read_t *req, const uint8_t *buf, size_t len,
                                sl_rtu_response_t *out);

/* 完整单帧输入。尾随字节使整帧无效，不能用于流式接收。 */
void sl_rtu_parse_read_frame(const sl_rtu_read_t *req, const uint8_t *buf, size_t len,
                             sl_rtu_response_t *out);

const char *sl_rtu_result_name(sl_rtu_result_t r);

#endif
