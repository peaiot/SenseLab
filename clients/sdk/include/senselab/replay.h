#ifndef SENSELAB_REPLAY_H
#define SENSELAB_REPLAY_H

#include <stddef.h>
#include <stdint.h>
#include "senselab/status.h"

#define SL_REPLAY_MAX_ROWS 64u
#define SL_REPLAY_MAX_TEXT 65536u

/* Host API only. Result names have static lifetime. A non-ok row has no
 * readings (NaN). Only an exception row carries an exception code. */
typedef struct {
    const char *result;
    double temp;
    double rh;
    uint32_t line;
    uint8_t exception_code;
} sl_replay_row_t;

typedef struct {
    sl_replay_row_t rows[SL_REPLAY_MAX_ROWS];
    double temp_mean;
    double rh_mean;
    uint32_t count;
    uint32_t valid; /* Rows with both values in range. */
    uint32_t temp_valid;
    uint32_t rh_valid;
} sl_replay_report_t;

/* demo.th.v1, unit 1, FC04, address 0, count 2. One response per nonblank
 * line. Bad hex is a row error. Limit violations reject the entire batch. */
sl_status_t sl_th_replay(const uint8_t *text, size_t len, sl_replay_report_t *out);

#endif
