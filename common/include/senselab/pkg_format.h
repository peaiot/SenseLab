#ifndef SENSELAB_PKG_FORMAT_H
#define SENSELAB_PKG_FORMAT_H

#include "senselab/plan.h"
#include "senselab/sha256.h"

#define SL_PKG_SCHEMA_V1 1u
#define SL_PKG_RUNTIME_MAJOR 1u
#define SL_PKG_CODEC_MODBUS_RTU_V1 1u
#define SL_PKG_HDR_LEN 148u
#define SL_PKG_ID_MAX 32u
#define SL_PKG_MODEL_MAX 32u
#define SL_PKG_UNIT_MAX 16u

typedef struct {
    char id[SL_JOB_FIELD_ID_MAX];
    char unit[SL_PKG_UNIT_MAX];
    sl_field_spec_t spec;
    bool has_range;
    double range_min;
    double range_max;
} sl_pkg_field_t;

typedef struct {
    char package_id[SL_PKG_ID_MAX];
    char model[SL_PKG_MODEL_MAX];
    uint32_t revision;
    uint32_t codec_id;
    uint8_t kb_digest[SL_SHA256_LEN];
    uint8_t pkg_digest[SL_SHA256_LEN];
    sl_serial_config_t serial;
    sl_rtu_read_t read;
    uint8_t nfields;
    sl_pkg_field_t fields[SL_JOB_MAX_FIELDS];
} sl_pkg_t;

/* 校验并解析二进制 .slpkg 载荷；返回 OK 或 VERSION / UNSUPPORTED / CONFLICT / INVALID_ARG。 */
sl_status_t sl_pkg_validate(const uint8_t *raw, size_t len, sl_pkg_t *out);

/* 按已校验设备包解码原始 Modbus RTU 应答字节（坏帧不产出替代值）。 */
sl_rtu_result_t sl_pkg_decode_response(const sl_pkg_t *pkg, const uint8_t *frame, size_t len,
                                       sl_field_value_t out_values[SL_JOB_MAX_FIELDS]);

#endif
