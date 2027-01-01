#ifndef SENSELAB_TEST_H
#define SENSELAB_TEST_H

#include <math.h>
#include <stdio.h>

extern int sl_test_failures;
extern int sl_test_checks;

#define CHECK(cond)                                                                      \
    do {                                                                                 \
        sl_test_checks++;                                                                \
        if (!(cond)) {                                                                   \
            sl_test_failures++;                                                          \
            fprintf(stderr, "  FAIL %s:%d: %s\n", __FILE__, __LINE__, #cond);            \
        }                                                                                \
    } while (0)

#define CHECK_EQ_INT(a, b)                                                               \
    do {                                                                                 \
        long long a_ = (long long)(a), b_ = (long long)(b);                              \
        sl_test_checks++;                                                                \
        if (a_ != b_) {                                                                  \
            sl_test_failures++;                                                          \
            fprintf(stderr, "  FAIL %s:%d: %s == %s (%lld vs %lld)\n", __FILE__,         \
                    __LINE__, #a, #b, a_, b_);                                           \
        }                                                                                \
    } while (0)

#define CHECK_NEAR(a, b, tol)                                                            \
    do {                                                                                 \
        double a_ = (a), b_ = (b);                                                       \
        sl_test_checks++;                                                                \
        if (!(fabs(a_ - b_) <= (tol))) {                                                 \
            sl_test_failures++;                                                          \
            fprintf(stderr, "  FAIL %s:%d: %s ~= %s (%.9g vs %.9g)\n", __FILE__,         \
                    __LINE__, #a, #b, a_, b_);                                           \
        }                                                                                \
    } while (0)

void test_protocol(void);
void test_replay(void);
void test_ble(void);
void test_crc16(void);
void test_modbus_rtu(void);
void test_codec(void);
void test_stats(void);
void test_sku(void);
void test_sha256(void);

#endif
