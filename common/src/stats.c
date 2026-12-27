#include "senselab/stats.h"

#include <math.h>
#include <stddef.h>

void sl_stats_reset(sl_stats_t *s)
{
    s->count = 0;
    s->mean = 0.0;
    s->m2 = 0.0;
    s->min = 0.0;
    s->max = 0.0;
}

bool sl_stats_add(sl_stats_t *s, double v)
{
    if (s == NULL || !isfinite(v) || s->count == UINT32_MAX) {
        return false;
    }
    s->count++;
    if (s->count == 1) {
        s->min = v;
        s->max = v;
    } else {
        if (v < s->min) {
            s->min = v;
        }
        if (v > s->max) {
            s->max = v;
        }
    }
    double delta = v - s->mean;
    s->mean += delta / (double)s->count;
    s->m2 += delta * (v - s->mean);
    return true;
}

bool sl_stats_mean(const sl_stats_t *s, double *out)
{
    if (s == NULL || s->count == 0) {
        return false;
    }
    *out = s->mean;
    return true;
}

bool sl_stats_min(const sl_stats_t *s, double *out)
{
    if (s == NULL || s->count == 0) {
        return false;
    }
    *out = s->min;
    return true;
}

bool sl_stats_max(const sl_stats_t *s, double *out)
{
    if (s == NULL || s->count == 0) {
        return false;
    }
    *out = s->max;
    return true;
}

bool sl_stats_stddev_population(const sl_stats_t *s, double *out)
{
    if (s == NULL || s->count == 0) {
        return false;
    }
    double var = s->m2 / (double)s->count;
    *out = var > 0.0 ? sqrt(var) : 0.0;
    return true;
}

sl_quality_t sl_window_quality(uint32_t valid_count, uint32_t window_slots, uint32_t min_valid,
                               bool interrupted)
{
    if (interrupted) {
        return SL_QUALITY_INTERRUPTED;
    }
    if (window_slots == 0 || valid_count < min_valid) {
        return SL_QUALITY_INSUFFICIENT;
    }
    if (valid_count >= window_slots) {
        return SL_QUALITY_GOOD;
    }
    return SL_QUALITY_PARTIAL;
}
