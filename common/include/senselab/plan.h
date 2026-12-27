#ifndef SENSELAB_PLAN_H
#define SENSELAB_PLAN_H

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#include "senselab/codec.h"
#include "senselab/modbus_rtu.h"
#include "senselab/serial.h"
#include "senselab/sku.h"
#include "senselab/status.h"

#define SL_JOB_MAX_FIELDS 4u
#define SL_JOB_MAX_RETRIES 1u
#define SL_JOB_FIELD_ID_MAX 32u

typedef enum {
    SL_RETENTION_FULL_REQUIRED = 0,
    SL_RETENTION_SUMMARY_PLUS_TAIL,
} sl_job_retention_t;

typedef struct {
    char id[SL_JOB_FIELD_ID_MAX];
    sl_field_spec_t spec;
    bool has_range;
    double range_min;
    double range_max;
} sl_job_field_t;

typedef struct {
    sl_serial_config_t serial;
    sl_rtu_read_t read;
    uint32_t period_ms;
    uint32_t slots;
    uint32_t timeout_ms;
    uint8_t read_retries;
    sl_job_retention_t retention;
    uint32_t tail_cap; /* 仅 SL_RETENTION_SUMMARY_PLUS_TAIL 使用 */
    sl_job_field_t fields[SL_JOB_MAX_FIELDS];
    uint8_t nfields;
} sl_job_plan_t;

#define SL_TASK_ID_MAX 32u

typedef struct {
    char task_id[SL_TASK_ID_MAX];
    uint32_t revision;
    bool autostart;
    sl_serial_config_t serial;
    sl_rtu_read_t read;
    uint32_t period_ms;
    uint32_t timeout_ms;
    uint8_t read_retries;
    uint32_t window_slots; /* 如 12 */
    uint32_t min_valid;    /* 如 10 */
    sl_job_field_t fields[SL_JOB_MAX_FIELDS];
    uint8_t nfields;
} sl_prod_task_spec_t;

/* 校验计划参数、板型能力与权限。 */
sl_status_t sl_job_validate(const sl_device_state_t *dev, sl_role_t role,
                            const sl_job_plan_t *plan);

bool sl_prod_task_fields_valid(const sl_prod_task_spec_t *spec);

/* 校验生产任务参数、板型持久任务能力及部署权限。 */
sl_status_t sl_prod_task_validate(const sl_device_state_t *dev, sl_role_t role,
                                  const sl_prod_task_spec_t *spec);

#endif
