#include <string.h>

#include "senselab/sku.h"
#include "senselab/stats.h"
#include "test.h"

void test_sku(void)
{
    sl_cap_decision_t d;

    /* 1. sl485-std：支持 Wi-Fi / 持久任务 / 3600 槽；拒绝蜂窝与 DTU */
    sl_device_state_t std = {.sku = SL_SKU_STD, .power_ok = true};
    CHECK_EQ_INT(sl_sku_check(&std, SL_ROLE_ACQUIRE, SL_CAP_JOB_SAMPLE, 3600, &d), SL_OK);
    CHECK(d.supported && d.ready && d.allowed);
    CHECK_EQ_INT(d.max_slots, 3600);
    CHECK_EQ_INT(sl_sku_check(&std, SL_ROLE_ACQUIRE, SL_CAP_JOB_SAMPLE, 3601, &d), SL_ERR_LIMIT);
    CHECK_EQ_INT(sl_sku_check(&std, SL_ROLE_DEPLOY, SL_CAP_TASK_PERSIST, 0, &d), SL_OK);
    CHECK_EQ_INT(sl_sku_check(&std, SL_ROLE_DEPLOY, SL_CAP_NET_CELLULAR, 0, &d),
                 SL_ERR_UNSUPPORTED);
    CHECK_EQ_INT(sl_sku_check(&std, SL_ROLE_DEPLOY, SL_CAP_TRANSPORT_DTU, 0, &d),
                 SL_ERR_UNSUPPORTED);

    /* 2. sl485-pro：无 SIM、供电不足、未建链、生产占线 */
    sl_device_state_t pro = {
        .sku = SL_SKU_PRO, .sim_present = false, .power_ok = true, .cell_link_up = false};
    CHECK_EQ_INT(sl_sku_check(&pro, SL_ROLE_ACQUIRE, SL_CAP_JOB_SAMPLE, 60, &d), SL_OK);
    CHECK_EQ_INT(sl_sku_check(&pro, SL_ROLE_OBSERVE, SL_CAP_NET_CELLULAR, 0, &d),
                 SL_ERR_NOT_READY);
    CHECK(d.supported && !d.ready && d.allowed);
    CHECK(d.reason != NULL && strcmp(d.reason, "SIM_ABSENT") == 0);

    pro.sim_present = true;
    pro.power_ok = false;
    CHECK_EQ_INT(sl_sku_check(&pro, SL_ROLE_OBSERVE, SL_CAP_NET_CELLULAR, 0, &d),
                 SL_ERR_NOT_READY);
    CHECK(d.reason != NULL && strcmp(d.reason, "POWER_LIMIT") == 0);

    pro.power_ok = true;
    CHECK_EQ_INT(sl_sku_check(&pro, SL_ROLE_DEPLOY, SL_CAP_TRANSPORT_DTU, 0, &d),
                 SL_ERR_NOT_READY);
    CHECK(d.reason != NULL && strcmp(d.reason, "LINK_DOWN") == 0);

    pro.cell_link_up = true;
    CHECK_EQ_INT(sl_sku_check(&pro, SL_ROLE_DEPLOY, SL_CAP_TRANSPORT_DTU, 0, &d), SL_OK);

    pro.port_busy_by_run = true;
    CHECK_EQ_INT(sl_sku_check(&pro, SL_ROLE_DEPLOY, SL_CAP_TRANSPORT_DTU, 0, &d),
                 SL_ERR_PORT_BUSY);
    CHECK_EQ_INT(sl_sku_check(&pro, SL_ROLE_ACQUIRE, SL_CAP_JOB_SAMPLE, 60, &d), SL_ERR_PORT_BUSY);

    /* 3. sl485-lite：仅模拟，最多 600 槽，拒绝持久任务 */
    sl_device_state_t lite = {.sku = SL_SKU_LITE, .power_ok = true};
    CHECK_EQ_INT(sl_sku_check(&lite, SL_ROLE_ACQUIRE, SL_CAP_JOB_SAMPLE, 60, &d), SL_OK);
    CHECK_EQ_INT(d.max_slots, 600);
    CHECK_EQ_INT(sl_sku_check(&lite, SL_ROLE_ACQUIRE, SL_CAP_JOB_SAMPLE, 601, &d), SL_ERR_LIMIT);
    CHECK_EQ_INT(sl_sku_check(&lite, SL_ROLE_DEPLOY, SL_CAP_TASK_PERSIST, 0, &d),
                 SL_ERR_UNSUPPORTED);
    CHECK_EQ_INT(sl_sku_check(&lite, SL_ROLE_OBSERVE, SL_CAP_NET_WIFI, 0, &d), SL_ERR_UNSUPPORTED);

    CHECK_EQ_INT(sl_sku_check(&lite, SL_ROLE_ADMIN, SL_CAP_NET_SUBNETRA, 0, &d),
                 SL_ERR_UNSUPPORTED);
    CHECK(!d.supported && !d.ready);
    CHECK_EQ_INT(sl_sku_check(&std, SL_ROLE_OBSERVE, SL_CAP_NET_SUBNETRA, 0, &d),
                 SL_ERR_NOT_READY);
    CHECK(d.supported && !d.ready && d.reason && !strcmp(d.reason, "UNCONFIGURED"));
    CHECK_EQ_INT(sl_sku_check(&pro, SL_ROLE_DEPLOY, SL_CAP_NET_SUBNETRA, 0, &d),
                 SL_ERR_NOT_READY);
    CHECK(d.supported && !d.ready);

    /* 4. 权限校验：observe 不可发帧 */
    CHECK_EQ_INT(sl_sku_check(&std, SL_ROLE_OBSERVE, SL_CAP_JOB_SAMPLE, 10, &d), SL_ERR_AUTH);
    CHECK_EQ_INT(sl_sku_check(&std, SL_ROLE_ACQUIRE, SL_CAP_TASK_PERSIST, 0, &d), SL_ERR_AUTH);

    /* 5. T08 窗口质量规则 */
    CHECK_EQ_INT(sl_window_quality(12, 12, 10, false), SL_QUALITY_GOOD);
    CHECK_EQ_INT(sl_window_quality(11, 12, 10, false), SL_QUALITY_PARTIAL);
    CHECK_EQ_INT(sl_window_quality(10, 12, 10, false), SL_QUALITY_PARTIAL);
    CHECK_EQ_INT(sl_window_quality(9, 12, 10, false), SL_QUALITY_INSUFFICIENT);
    CHECK_EQ_INT(sl_window_quality(0, 12, 10, false), SL_QUALITY_INSUFFICIENT);
    CHECK_EQ_INT(sl_window_quality(12, 12, 10, true), SL_QUALITY_INTERRUPTED);
}
