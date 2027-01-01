/* Generate meter.h using "senselab protocol header" as shown in the SDK guide. */
#include "meter.h"
#include <stdio.h>

int main(void)
{
    const uint8_t frame[] = {1, 4, 4, 0xff, 0x9c, 2, 0x29, 0xcb, 0};
    sl_protocol_read_t request = meter_read;
    request.unit = 1;
    sl_protocol_sample_t samples[SL_PROTOCOL_MAX];
    if (sl_protocol_decode(&request, meter_fields, frame, sizeof frame, samples, SL_PROTOCOL_MAX))
        return 2;
    for (uint16_t i = 0; i < request.nfields; ++i) {
        if (samples[i].quality == SL_SAMPLE_GOOD)
            printf("%.9g\n", samples[i].value);
        else
            printf("invalid (quality %u)\n", (unsigned)samples[i].quality);
    }
    return 0;
}
