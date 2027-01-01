#ifndef SENSELAB_PROTOCOL_H
#define SENSELAB_PROTOCOL_H

#include <stdint.h>
#include "senselab/codec.h"

/* Offline read blocks. These limits do not change the device scheduler. */
#define SL_PROTOCOL_MAX 125u
enum {
    SL_SAMPLE_GOOD, SL_SAMPLE_CRC, SL_SAMPLE_EXCEPTION, SL_SAMPLE_MISMATCH,
    SL_SAMPLE_RANGE, SL_SAMPLE_NONFINITE, SL_SAMPLE_MISSING
};

typedef struct {
    double scale, bias, minimum, maximum;
    uint16_t offset;
    uint8_t type, bytes, words, limited; /* SL_TYPE_*, SL_BYTES_*, SL_WORDS_*, 0/1 */
} sl_protocol_field_t;

typedef struct {
    uint16_t address, count, nfields;
    uint8_t function, unit;
} sl_protocol_read_t;

typedef struct {
    double value; /* NAN unless quality == SL_SAMPLE_GOOD */
    uint8_t quality;
} sl_protocol_sample_t;

/* 0 on success, -1 for invalid read or buffer, otherwise 1-based invalid field. */
int32_t sl_protocol_validate(const sl_protocol_read_t *read, const sl_protocol_field_t *fields);
/* One complete RTU response. Frame errors produce per-field quality, not API errors.
 * Pass NULL with length zero for a missing response. Output order matches fields. */
int32_t sl_protocol_decode(const sl_protocol_read_t *read, const sl_protocol_field_t *fields,
                           const uint8_t *frame, uint32_t length,
                           sl_protocol_sample_t *out, uint16_t capacity);
#endif
