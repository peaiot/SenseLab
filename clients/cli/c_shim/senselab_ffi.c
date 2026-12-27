/*
 * 稳定扁平 C ABI 桥接层：供 Rust 客户端静态调用公共 C17 基础库。
 * 避免跨语言镜像复杂 C 结构体布局；任何头文件改动都会在此触发编译期检查。
 */

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>
#include <string.h>

#include "senselab/codec.h"
#include "senselab/crc16.h"
#include "senselab/plan.h"
#include "senselab/modbus_rtu.h"
#include "senselab/pkg_format.h"
#include "senselab/sha256.h"
#include "senselab/sku.h"
#include "senselab/status.h"

typedef struct {
    const char *status;
    int32_t supported;
    int32_t ready;
    int32_t allowed;
    uint32_t max_slots;
    const char *reason;
} sl_ffi_cap_out_t;

int32_t sl_ffi_sku_check(const char *sku_name, int32_t sim_present, int32_t power_ok,
                         int32_t cell_link_up, int32_t port_busy, const char *role_name,
                         const char *cap_name, uint32_t requested_slots, sl_ffi_cap_out_t *out)
{
    if (out == NULL) {
        return -1;
    }
    memset(out, 0, sizeof *out);
    sl_sku_t sku;
    sl_role_t role;
    sl_capability_t cap;
    if (!sl_sku_parse(sku_name, &sku) || !sl_role_parse(role_name, &role) ||
        !sl_capability_parse(cap_name, &cap)) {
        out->status = sl_status_name(SL_ERR_INVALID_ARG);
        return (int32_t)SL_ERR_INVALID_ARG;
    }
    sl_device_state_t dev = {
        .sku = sku,
        .sim_present = sim_present != 0,
        .power_ok = power_ok != 0,
        .cell_link_up = cell_link_up != 0,
        .port_busy_by_run = port_busy != 0,
    };
    sl_cap_decision_t d;
    sl_status_t st = sl_sku_check(&dev, role, cap, requested_slots, &d);
    out->status = sl_status_name(st);
    out->supported = d.supported ? 1 : 0;
    out->ready = d.ready ? 1 : 0;
    out->allowed = d.allowed ? 1 : 0;
    out->max_slots = d.max_slots;
    out->reason = d.reason;
    return (int32_t)st;
}

typedef struct {
    const char *id;
    const char *type_name;
    uint16_t offset;
    int32_t scale_num;
    int32_t scale_den;
    double bias;
    int32_t has_range;
    double range_min;
    double range_max;
} sl_ffi_field_in_t;

static bool fill_fields(const sl_ffi_field_in_t *in_fields, uint32_t nfields,
                        sl_job_field_t out_fields[SL_JOB_MAX_FIELDS])
{
    if (nfields == 0 || nfields > SL_JOB_MAX_FIELDS || in_fields == NULL) {
        return false;
    }
    for (uint32_t i = 0; i < nfields; ++i) {
        memset(&out_fields[i], 0, sizeof out_fields[i]);
        if (in_fields[i].id != NULL) {
            strncpy(out_fields[i].id, in_fields[i].id, SL_JOB_FIELD_ID_MAX - 1u);
        }
        if (sl_field_type_parse(in_fields[i].type_name, &out_fields[i].spec) != SL_OK) {
            return false;
        }
        out_fields[i].spec.offset = in_fields[i].offset;
        out_fields[i].spec.scale_num = in_fields[i].scale_num;
        out_fields[i].spec.scale_den = in_fields[i].scale_den;
        out_fields[i].spec.bias = in_fields[i].bias;
        out_fields[i].has_range = in_fields[i].has_range != 0;
        out_fields[i].range_min = in_fields[i].range_min;
        out_fields[i].range_max = in_fields[i].range_max;
    }
    return true;
}

const char *sl_ffi_job_validate(const char *sku_name, const char *role_name, int32_t port_busy,
                                uint32_t baud, const char *format, uint8_t unit, uint8_t fc,
                                uint16_t address, uint16_t count, uint32_t period_ms,
                                uint32_t slots, uint32_t timeout_ms, uint8_t read_retries,
                                int32_t summary_tail, uint32_t tail_cap,
                                const sl_ffi_field_in_t *fields, uint32_t nfields)
{
    sl_sku_t sku;
    sl_role_t role;
    if (!sl_sku_parse(sku_name, &sku) || !sl_role_parse(role_name, &role) || format == NULL ||
        strlen(format) != 3) {
        return sl_status_name(SL_ERR_INVALID_ARG);
    }
    sl_device_state_t dev = {.sku = sku, .power_ok = true, .port_busy_by_run = port_busy != 0};
    sl_job_plan_t plan;
    memset(&plan, 0, sizeof plan);
    plan.serial.baud = baud;
    plan.serial.data_bits = (uint8_t)(format[0] - '0');
    plan.serial.parity = format[1];
    plan.serial.stop_bits = (uint8_t)(format[2] - '0');
    plan.read.unit = unit;
    plan.read.fc = fc;
    plan.read.address = address;
    plan.read.count = count;
    plan.period_ms = period_ms;
    plan.slots = slots;
    plan.timeout_ms = timeout_ms;
    plan.read_retries = read_retries;
    plan.retention =
        summary_tail != 0 ? SL_RETENTION_SUMMARY_PLUS_TAIL : SL_RETENTION_FULL_REQUIRED;
    plan.tail_cap = tail_cap;
    if (!fill_fields(fields, nfields, plan.fields)) {
        return sl_status_name(SL_ERR_INVALID_ARG);
    }
    plan.nfields = (uint8_t)nfields;
    return sl_status_name(sl_job_validate(&dev, role, &plan));
}

const char *sl_ffi_prod_task_validate(const char *sku_name, const char *role_name,
                                      const char *task_id, uint32_t revision, uint32_t baud,
                                      const char *format, uint8_t unit, uint8_t fc,
                                      uint16_t address, uint16_t count, uint32_t period_ms,
                                      uint32_t timeout_ms, uint8_t read_retries,
                                      uint32_t window_slots, uint32_t min_valid,
                                      const sl_ffi_field_in_t *fields, uint32_t nfields)
{
    sl_sku_t sku;
    sl_role_t role;
    if (!sl_sku_parse(sku_name, &sku) || !sl_role_parse(role_name, &role) || task_id == NULL ||
        format == NULL || strlen(format) != 3) {
        return sl_status_name(SL_ERR_INVALID_ARG);
    }
    sl_device_state_t dev = {.sku = sku, .power_ok = true};
    sl_prod_task_spec_t sp;
    memset(&sp, 0, sizeof sp);
    strncpy(sp.task_id, task_id, SL_TASK_ID_MAX - 1u);
    sp.revision = revision;
    sp.autostart = true;
    sp.serial.baud = baud;
    sp.serial.data_bits = (uint8_t)(format[0] - '0');
    sp.serial.parity = format[1];
    sp.serial.stop_bits = (uint8_t)(format[2] - '0');
    sp.read.unit = unit;
    sp.read.fc = fc;
    sp.read.address = address;
    sp.read.count = count;
    sp.period_ms = period_ms;
    sp.timeout_ms = timeout_ms;
    sp.read_retries = read_retries;
    sp.window_slots = window_slots;
    sp.min_valid = min_valid;
    if (!fill_fields(fields, nfields, sp.fields)) {
        return sl_status_name(SL_ERR_INVALID_ARG);
    }
    sp.nfields = (uint8_t)nfields;
    return sl_status_name(sl_prod_task_validate(&dev, role, &sp));
}

typedef struct {
    const char *result;
    uint8_t exception_code;
    uint16_t nregs;
    uint16_t regs[SL_RTU_MAX_READ_REGS];
} sl_ffi_rtu_parse_out_t;

void sl_ffi_rtu_parse_read(uint8_t unit, uint8_t fc, uint16_t address, uint16_t count,
                           const uint8_t *buf, size_t len, sl_ffi_rtu_parse_out_t *out)
{
    if (out == NULL) {
        return;
    }
    memset(out, 0, sizeof *out);
    sl_rtu_read_t req = {.unit = unit, .fc = fc, .address = address, .count = count};
    sl_rtu_response_t rsp;
    sl_rtu_parse_read_frame(&req, buf, len, &rsp);
    out->result = sl_rtu_result_name(rsp.result);
    out->exception_code = rsp.exception_code;
    out->nregs = rsp.nregs;
    memcpy(out->regs, rsp.regs, sizeof out->regs);
}

int32_t sl_ffi_field_decode(const uint16_t *regs, size_t nregs, const char *type_name,
                            uint16_t offset, int32_t scale_num, int32_t scale_den, double bias,
                            double *out_val, const char **out_quality)
{
    sl_field_spec_t spec;
    memset(&spec, 0, sizeof spec);
    if (sl_field_type_parse(type_name, &spec) != SL_OK) {
        return (int32_t)SL_ERR_INVALID_ARG;
    }
    spec.offset = offset;
    spec.scale_num = scale_num;
    spec.scale_den = scale_den;
    spec.bias = bias;
    sl_field_value_t fv;
    sl_status_t st = sl_field_decode(regs, nregs, &spec, &fv);
    if (st == SL_OK) {
        if (out_val != NULL) {
            *out_val = fv.value;
        }
        if (out_quality != NULL) {
            *out_quality = sl_quality_name(fv.quality);
        }
    }
    return (int32_t)st;
}

uint16_t sl_ffi_crc16_modbus(const uint8_t *data, size_t len)
{
    return sl_crc16_modbus(data, len);
}

typedef struct {
    const char *status;
    char package_id[SL_PKG_ID_MAX];
    char model[SL_PKG_MODEL_MAX];
    uint32_t revision;
    uint32_t codec_id;
    uint32_t baud;
    uint8_t unit;
    uint8_t fc;
    uint16_t address;
    uint16_t count;
    uint8_t nfields;
    uint8_t pkg_digest[SL_SHA256_LEN];
} sl_ffi_pkg_info_t;

int32_t sl_ffi_pkg_validate(const uint8_t *raw, size_t len, sl_ffi_pkg_info_t *out)
{
    if (out == NULL) {
        return -1;
    }
    memset(out, 0, sizeof *out);
    sl_pkg_t pkg;
    sl_status_t st = sl_pkg_validate(raw, len, &pkg);
    out->status = sl_status_name(st);
    if (st == SL_OK) {
        memcpy(out->package_id, pkg.package_id, SL_PKG_ID_MAX);
        memcpy(out->model, pkg.model, SL_PKG_MODEL_MAX);
        out->revision = pkg.revision;
        out->codec_id = pkg.codec_id;
        out->baud = pkg.serial.baud;
        out->unit = pkg.read.unit;
        out->fc = pkg.read.fc;
        out->address = pkg.read.address;
        out->count = pkg.read.count;
        out->nfields = pkg.nfields;
        memcpy(out->pkg_digest, pkg.pkg_digest, SL_SHA256_LEN);
    }
    return (int32_t)st;
}
