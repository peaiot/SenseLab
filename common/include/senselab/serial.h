#ifndef SENSELAB_SERIAL_H
#define SENSELAB_SERIAL_H

#include <stdint.h>

typedef struct {
    uint32_t baud;
    uint8_t data_bits;
    char parity; /* 'N' 'E' 'O' */
    uint8_t stop_bits;
} sl_serial_config_t;

#endif
