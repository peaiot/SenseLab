#ifndef SENSELAB_SKU_H
#define SENSELAB_SKU_H

/*
 * 三款产品能力边界与权限校验（系统设计 §7.4、Runtime §3.1 / §9.1）。
 * 硬件支持、运行就绪、当前主体获准三项分开判断；拒绝请求不改变设备状态。
 */

#include <stdbool.h>
#include <stdint.h>

#include "senselab/status.h"

typedef enum {
    SL_SKU_STD = 0,  /* sl485-std */
    SL_SKU_PRO,      /* sl485-pro */
    SL_SKU_LITE,     /* sl485-lite（仅主机模拟） */
    SL_SKU_COUNT_
} sl_sku_t;

typedef enum {
    SL_ROLE_OBSERVE = 0,
    SL_ROLE_ACQUIRE,
    SL_ROLE_MAINTAIN,
    SL_ROLE_DEPLOY,
    SL_ROLE_ADMIN,
    SL_ROLE_COUNT_
} sl_role_t;

typedef enum {
    SL_CAP_JOB_SAMPLE = 0,
    SL_CAP_TASK_PERSIST,
    SL_CAP_NET_WIFI,
    SL_CAP_NET_CELLULAR,
    SL_CAP_TRANSPORT_DTU,
    SL_CAP_MAINT_REMOTE,
    SL_CAP_NET_SUBNETRA,
    SL_CAP_COUNT_
} sl_capability_t;

typedef struct {
    sl_sku_t sku;
    bool sim_present;
    bool power_ok;
    bool cell_link_up;
    bool port_busy_by_run;
} sl_device_state_t;

typedef struct {
    bool supported;
    bool ready;
    bool allowed;
    uint32_t max_slots; /* 仅 SL_CAP_JOB_SAMPLE 有意义 */
    const char *reason; /* NULL 或 "SIM_ABSENT" / "POWER_LIMIT" / "LINK_DOWN" / "PORT_BUSY" / "UNCONFIGURED" */
} sl_cap_decision_t;

const char *sl_sku_name(sl_sku_t sku);
bool sl_sku_parse(const char *name, sl_sku_t *out);
const char *sl_role_name(sl_role_t role);
bool sl_role_parse(const char *name, sl_role_t *out);
const char *sl_capability_name(sl_capability_t cap);
bool sl_capability_parse(const char *name, sl_capability_t *out);

/* 返回该板型允许的最大有限采样槽数（std/pro=3600，lite=600）。 */
uint32_t sl_sku_max_job_slots(sl_sku_t sku);

/*
 * 校验某次请求是否可执行。requested_slots 仅对 SL_CAP_JOB_SAMPLE 生效（0 表示只查能力）。
 * 返回 SL_OK 或 UNSUPPORTED / AUTH / NOT_READY / PORT_BUSY / LIMIT。
 */
sl_status_t sl_sku_check(const sl_device_state_t *dev, sl_role_t role, sl_capability_t cap,
                         uint32_t requested_slots, sl_cap_decision_t *out);

#endif
