#ifndef SENSELAB_STATS_H
#define SENSELAB_STATS_H

#include <stdbool.h>
#include <stdint.h>

#include "senselab/status.h"

/*
 * 在线统计（Welford）。只累加有效值；零个有效值时不产生结果。
 * 状态固定大小，可放入预分配窗口。
 */
typedef struct {
    uint32_t count;
    double mean;
    double m2;
    double min;
    double max;
} sl_stats_t;

void sl_stats_reset(sl_stats_t *s);
/* 非有限值被拒绝并返回 false，不影响状态。 */
bool sl_stats_add(sl_stats_t *s, double v);

bool sl_stats_mean(const sl_stats_t *s, double *out);
bool sl_stats_min(const sl_stats_t *s, double *out);
bool sl_stats_max(const sl_stats_t *s, double *out);
bool sl_stats_stddev_population(const sl_stats_t *s, double *out);

/* 判定窗口质量（系统设计 §9.3 / T08）：满槽 GOOD、达 min_valid 为 PARTIAL、不足为 INSUFFICIENT。 */
sl_quality_t sl_window_quality(uint32_t valid_count, uint32_t window_slots, uint32_t min_valid,
                               bool interrupted);

#endif
