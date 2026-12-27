#include "senselab/plan.h"

sl_status_t sl_job_validate(const sl_device_state_t *dev, sl_role_t role,
                            const sl_job_plan_t *plan)
{
    if (dev == NULL || plan == NULL) {
        return SL_ERR_INVALID_ARG;
    }
    if (plan->slots == 0 || plan->period_ms == 0 || plan->timeout_ms == 0 ||
        plan->read_retries > SL_JOB_MAX_RETRIES || plan->nfields == 0 ||
        plan->nfields > SL_JOB_MAX_FIELDS) {
        return SL_ERR_INVALID_ARG;
    }
    if (plan->retention == SL_RETENTION_SUMMARY_PLUS_TAIL && plan->tail_cap == 0) {
        return SL_ERR_INVALID_ARG;
    }
    if (sl_rtu_read_validate(&plan->read) != SL_RTU_OK) {
        return SL_ERR_INVALID_ARG;
    }
    for (uint8_t i = 0; i < plan->nfields; ++i) {
        const sl_job_field_t *f = &plan->fields[i];
        unsigned width = sl_value_type_regs(f->spec.type);
        if (width == 0 || f->spec.scale_den == 0 ||
            (uint32_t)f->spec.offset + width > plan->read.count) {
            return SL_ERR_INVALID_ARG;
        }
        if (f->has_range && f->range_min > f->range_max) {
            return SL_ERR_INVALID_ARG;
        }
    }
    return sl_sku_check(dev, role, SL_CAP_JOB_SAMPLE, plan->slots, NULL);
}

bool sl_prod_task_fields_valid(const sl_prod_task_spec_t *spec)
{
    if (spec == NULL || spec->task_id[0] == '\0' || spec->revision == 0 || spec->period_ms == 0 ||
        spec->timeout_ms == 0 || spec->read_retries > SL_JOB_MAX_RETRIES ||
        spec->window_slots == 0 || spec->min_valid == 0 || spec->min_valid > spec->window_slots ||
        spec->nfields == 0 || spec->nfields > SL_JOB_MAX_FIELDS) {
        return false;
    }
    if (sl_rtu_read_validate(&spec->read) != SL_RTU_OK) {
        return false;
    }
    for (uint8_t i = 0; i < spec->nfields; ++i) {
        const sl_job_field_t *f = &spec->fields[i];
        unsigned width = sl_value_type_regs(f->spec.type);
        if (width == 0 || f->spec.scale_den == 0 ||
            (uint32_t)f->spec.offset + width > spec->read.count) {
            return false;
        }
        if (f->has_range && f->range_min > f->range_max) {
            return false;
        }
    }
    return true;
}

sl_status_t sl_prod_task_validate(const sl_device_state_t *dev, sl_role_t role,
                                  const sl_prod_task_spec_t *spec)
{
    if (dev == NULL || !sl_prod_task_fields_valid(spec)) {
        return SL_ERR_INVALID_ARG;
    }
    return sl_sku_check(dev, role, SL_CAP_TASK_PERSIST, 0, NULL);
}
