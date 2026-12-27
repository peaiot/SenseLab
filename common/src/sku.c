#include "senselab/sku.h"

#include <string.h>

static const char *const sku_names[SL_SKU_COUNT_] = {
    [SL_SKU_STD] = "sl485-std",
    [SL_SKU_PRO] = "sl485-pro",
    [SL_SKU_LITE] = "sl485-lite",
};

static const char *const role_names[SL_ROLE_COUNT_] = {
    [SL_ROLE_OBSERVE] = "observe",
    [SL_ROLE_ACQUIRE] = "acquire",
    [SL_ROLE_MAINTAIN] = "maintain",
    [SL_ROLE_DEPLOY] = "deploy",
    [SL_ROLE_ADMIN] = "admin",
};

static const char *const cap_names[SL_CAP_COUNT_] = {
    [SL_CAP_JOB_SAMPLE] = "job.sample",
    [SL_CAP_TASK_PERSIST] = "task.persist",
    [SL_CAP_NET_SUBNETRA] = "net.subnetra",
    [SL_CAP_NET_WIFI] = "net.wifi",
    [SL_CAP_NET_CELLULAR] = "net.cellular",
    [SL_CAP_TRANSPORT_DTU] = "transport.dtu",
    [SL_CAP_MAINT_REMOTE] = "maintenance.remote",
};

const char *sl_sku_name(sl_sku_t sku)
{
    return ((unsigned)sku < SL_SKU_COUNT_) ? sku_names[sku] : "?";
}

bool sl_sku_parse(const char *name, sl_sku_t *out)
{
    if (name == NULL || out == NULL) {
        return false;
    }
    for (unsigned i = 0; i < SL_SKU_COUNT_; ++i) {
        if (strcmp(name, sku_names[i]) == 0) {
            *out = (sl_sku_t)i;
            return true;
        }
    }
    return false;
}

const char *sl_role_name(sl_role_t role)
{
    return ((unsigned)role < SL_ROLE_COUNT_) ? role_names[role] : "?";
}

bool sl_role_parse(const char *name, sl_role_t *out)
{
    if (name == NULL || out == NULL) {
        return false;
    }
    for (unsigned i = 0; i < SL_ROLE_COUNT_; ++i) {
        if (strcmp(name, role_names[i]) == 0) {
            *out = (sl_role_t)i;
            return true;
        }
    }
    return false;
}

const char *sl_capability_name(sl_capability_t cap)
{
    return ((unsigned)cap < SL_CAP_COUNT_) ? cap_names[cap] : "?";
}

bool sl_capability_parse(const char *name, sl_capability_t *out)
{
    if (name == NULL || out == NULL) {
        return false;
    }
    for (unsigned i = 0; i < SL_CAP_COUNT_; ++i) {
        if (strcmp(name, cap_names[i]) == 0) {
            *out = (sl_capability_t)i;
            return true;
        }
    }
    return false;
}

uint32_t sl_sku_max_job_slots(sl_sku_t sku)
{
    switch (sku) {
    case SL_SKU_STD:
    case SL_SKU_PRO:
        return 3600u;
    case SL_SKU_LITE:
        return 600u;
    default:
        return 0u;
    }
}

static bool cap_supported(sl_sku_t sku, sl_capability_t cap)
{
    switch (cap) {
    case SL_CAP_JOB_SAMPLE:
        return sku == SL_SKU_STD || sku == SL_SKU_PRO || sku == SL_SKU_LITE;
    case SL_CAP_TASK_PERSIST:
    case SL_CAP_NET_SUBNETRA:
    case SL_CAP_NET_WIFI:
    case SL_CAP_MAINT_REMOTE:
        return sku == SL_SKU_STD || sku == SL_SKU_PRO;
    case SL_CAP_NET_CELLULAR:
    case SL_CAP_TRANSPORT_DTU:
        return sku == SL_SKU_PRO;
    default:
        return false;
    }
}

static bool role_allowed(sl_role_t role, sl_capability_t cap)
{
    switch (cap) {
    case SL_CAP_JOB_SAMPLE:
        return role >= SL_ROLE_ACQUIRE;
    case SL_CAP_MAINT_REMOTE:
        return role >= SL_ROLE_MAINTAIN;
    case SL_CAP_TASK_PERSIST:
    case SL_CAP_TRANSPORT_DTU:
        return role >= SL_ROLE_DEPLOY;
    case SL_CAP_NET_SUBNETRA:
    case SL_CAP_NET_WIFI:
    case SL_CAP_NET_CELLULAR:
        return role >= SL_ROLE_OBSERVE;
    default:
        return false;
    }
}

sl_status_t sl_sku_check(const sl_device_state_t *dev, sl_role_t role, sl_capability_t cap,
                         uint32_t requested_slots, sl_cap_decision_t *out)
{
    if (dev == NULL || (unsigned)dev->sku >= SL_SKU_COUNT_ || (unsigned)role >= SL_ROLE_COUNT_ ||
        (unsigned)cap >= SL_CAP_COUNT_) {
        return SL_ERR_INVALID_ARG;
    }

    sl_cap_decision_t d;
    memset(&d, 0, sizeof d);
    d.supported = cap_supported(dev->sku, cap);
    d.allowed = role_allowed(role, cap);
    d.ready = d.supported;
    if (cap == SL_CAP_JOB_SAMPLE) {
        d.max_slots = sl_sku_max_job_slots(dev->sku);
    }

    if (d.supported && cap == SL_CAP_NET_SUBNETRA) {
        d.ready = false;
        d.reason = "UNCONFIGURED";
    }

    if (d.supported && (cap == SL_CAP_NET_CELLULAR || cap == SL_CAP_TRANSPORT_DTU)) {
        if (!dev->sim_present) {
            d.ready = false;
            d.reason = "SIM_ABSENT";
        } else if (!dev->power_ok) {
            d.ready = false;
            d.reason = "POWER_LIMIT";
        } else if (cap == SL_CAP_TRANSPORT_DTU && !dev->cell_link_up) {
            d.ready = false;
            d.reason = "LINK_DOWN";
        }
    }

    bool port_busy = false;
    if (dev->port_busy_by_run && (cap == SL_CAP_JOB_SAMPLE || cap == SL_CAP_TRANSPORT_DTU)) {
        port_busy = true;
        if (d.reason == NULL) {
            d.reason = "PORT_BUSY";
        }
    }

    if (out != NULL) {
        *out = d;
    }

    if (!d.supported) {
        return SL_ERR_UNSUPPORTED;
    }
    if (!d.allowed) {
        return SL_ERR_AUTH;
    }
    if (!d.ready) {
        return SL_ERR_NOT_READY;
    }
    if (port_busy) {
        return SL_ERR_PORT_BUSY;
    }
    if (cap == SL_CAP_JOB_SAMPLE && requested_slots > d.max_slots) {
        return SL_ERR_LIMIT;
    }
    return SL_OK;
}
