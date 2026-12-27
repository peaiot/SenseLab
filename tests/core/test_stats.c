#include <math.h>

#include "senselab/stats.h"
#include "test.h"

void test_stats(void)
{
    sl_stats_t s;
    double out = 0.0;

    sl_stats_reset(&s);
    CHECK(!sl_stats_mean(&s, &out)); /* 零个有效值返回空 */
    CHECK(!sl_stats_stddev_population(&s, &out));

    /* 2,4,4,4,5,5,7,9：均值 5，总体标准差 2 */
    const double xs[] = {2, 4, 4, 4, 5, 5, 7, 9};
    for (unsigned i = 0; i < sizeof xs / sizeof xs[0]; ++i) {
        CHECK(sl_stats_add(&s, xs[i]));
    }
    CHECK(!sl_stats_add(&s, NAN));
    CHECK(!sl_stats_add(&s, INFINITY));
    CHECK_EQ_INT(s.count, 8);
    CHECK(sl_stats_mean(&s, &out));
    CHECK_NEAR(out, 5.0, 1e-12);
    CHECK(sl_stats_stddev_population(&s, &out));
    CHECK_NEAR(out, 2.0, 1e-12);
    CHECK(sl_stats_min(&s, &out));
    CHECK_NEAR(out, 2.0, 0);
    CHECK(sl_stats_max(&s, &out));
    CHECK_NEAR(out, 9.0, 0);

    /* 59 个 23.4（黄金场景均值） */
    sl_stats_reset(&s);
    for (int i = 0; i < 59; ++i) {
        sl_stats_add(&s, 23.4);
    }
    CHECK(sl_stats_mean(&s, &out));
    CHECK_NEAR(out, 23.4, 1e-4);
    CHECK(sl_stats_stddev_population(&s, &out));
    CHECK_NEAR(out, 0.0, 1e-9);
}
