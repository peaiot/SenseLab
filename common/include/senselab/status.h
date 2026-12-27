#ifndef SENSELAB_STATUS_H
#define SENSELAB_STATUS_H

/*
 * 管理协议 v1 错误码（系统设计 §7.2、§7.4）与采样槽结算状态（§9.2）。
 * 数值仅用于进程内；线上传输使用名称或 protobuf 枚举，不依赖此处数值。
 */

typedef enum {
    SL_OK = 0,
    SL_ERR_VERSION,
    SL_ERR_AUTH,
    SL_ERR_INVALID_ARG,
    SL_ERR_UNSUPPORTED,
    SL_ERR_NOT_READY,
    SL_ERR_SESSION_BUSY,
    SL_ERR_PORT_BUSY,
    SL_ERR_LIMIT,
    SL_ERR_LINK_LIMIT,
    SL_ERR_STALE_BOOT,
    SL_ERR_STALE_OP,
    SL_ERR_CONFLICT,
    SL_ERR_GAP,
    SL_ERR_NO_DATA,
    SL_ERR_UNKNOWN_OUTCOME,
    SL_STATUS_COUNT_
} sl_status_t;

/* 每个已结算槽唯一归类；取消时未开始的槽为 UNSTARTED。 */
typedef enum {
    SL_SLOT_OK = 0,
    SL_SLOT_TIMEOUT,
    SL_SLOT_CRC_ERROR,
    SL_SLOT_EXCEPTION,
    SL_SLOT_INVALID_RESPONSE,
    SL_SLOT_SKIPPED,
    SL_SLOT_UNSTARTED,
    SL_SLOT_COUNT_
} sl_slot_status_t;

/* 字段与窗口质量（§9.3）。 */
typedef enum {
    SL_QUALITY_GOOD = 0,
    SL_QUALITY_PARTIAL,
    SL_QUALITY_INSUFFICIENT,
    SL_QUALITY_INTERRUPTED,
    SL_QUALITY_INVALID,
    SL_QUALITY_STALE,
    SL_QUALITY_COUNT_
} sl_quality_t;

const char *sl_status_name(sl_status_t s);
const char *sl_slot_status_name(sl_slot_status_t s);
const char *sl_quality_name(sl_quality_t q);

#endif
