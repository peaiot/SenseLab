#include "senselab/status.h"

#include <stddef.h>

static const char *const status_names[SL_STATUS_COUNT_] = {
    [SL_OK] = "OK",
    [SL_ERR_VERSION] = "VERSION",
    [SL_ERR_AUTH] = "AUTH",
    [SL_ERR_INVALID_ARG] = "INVALID_ARG",
    [SL_ERR_UNSUPPORTED] = "UNSUPPORTED",
    [SL_ERR_NOT_READY] = "NOT_READY",
    [SL_ERR_SESSION_BUSY] = "SESSION_BUSY",
    [SL_ERR_PORT_BUSY] = "PORT_BUSY",
    [SL_ERR_LIMIT] = "LIMIT",
    [SL_ERR_LINK_LIMIT] = "LINK_LIMIT",
    [SL_ERR_STALE_BOOT] = "STALE_BOOT",
    [SL_ERR_STALE_OP] = "STALE_OP",
    [SL_ERR_CONFLICT] = "CONFLICT",
    [SL_ERR_GAP] = "GAP",
    [SL_ERR_NO_DATA] = "NO_DATA",
    [SL_ERR_UNKNOWN_OUTCOME] = "UNKNOWN_OUTCOME",
};

static const char *const slot_names[SL_SLOT_COUNT_] = {
    [SL_SLOT_OK] = "ok",
    [SL_SLOT_TIMEOUT] = "timeout",
    [SL_SLOT_CRC_ERROR] = "crc_error",
    [SL_SLOT_EXCEPTION] = "exception",
    [SL_SLOT_INVALID_RESPONSE] = "invalid_response",
    [SL_SLOT_SKIPPED] = "skipped",
    [SL_SLOT_UNSTARTED] = "unstarted",
};

static const char *const quality_names[SL_QUALITY_COUNT_] = {
    [SL_QUALITY_GOOD] = "good",
    [SL_QUALITY_PARTIAL] = "partial",
    [SL_QUALITY_INSUFFICIENT] = "insufficient",
    [SL_QUALITY_INTERRUPTED] = "interrupted",
    [SL_QUALITY_INVALID] = "invalid",
    [SL_QUALITY_STALE] = "stale",
};

const char *sl_status_name(sl_status_t s)
{
    return ((unsigned)s < SL_STATUS_COUNT_) ? status_names[s] : "?";
}

const char *sl_slot_status_name(sl_slot_status_t s)
{
    return ((unsigned)s < SL_SLOT_COUNT_) ? slot_names[s] : "?";
}

const char *sl_quality_name(sl_quality_t q)
{
    return ((unsigned)q < SL_QUALITY_COUNT_) ? quality_names[q] : "?";
}
