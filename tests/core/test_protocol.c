#include "test.h"
#include "senselab/protocol.h"

void test_protocol(void)
{
    sl_protocol_read_t r = {0, 2, 2, 4, 1};
    sl_protocol_field_t f[] = {
        {.scale=.1, .type=SL_TYPE_I16},
        {.scale=.1, .offset=1, .type=SL_TYPE_U16, .limited=1, .maximum=100}
    };
    sl_protocol_sample_t s[2];
    const uint8_t partial[] = {1,4,4,0xff,0xa0,3,0xe9,0x0a,0xcc};
    CHECK_EQ_INT(sl_protocol_decode(&r, f, partial, sizeof partial, s, 2), 0);
    CHECK_NEAR(s[0].value, -9.6, 1e-9);
    CHECK(s[1].quality == SL_SAMPLE_RANGE && isnan(s[1].value));
    CHECK(sl_protocol_decode(&r, f, partial, sizeof partial, s, 1) < 0);
    CHECK_EQ_INT(sl_protocol_decode(&r, f, NULL, 0, s, 2), 0);
    CHECK(s[0].quality == SL_SAMPLE_MISSING && isnan(s[0].value));
    f[1].offset=0;
    CHECK_EQ_INT(sl_protocol_validate(&r, f), 2);
    r.nfields=1;
    f[0]=(sl_protocol_field_t){.type=SL_TYPE_F32, .scale=2, .bias=-1, .words=SL_WORDS_LOW_FIRST};
    const uint8_t one[] = {1,4,4,0,0,0x3f,0x80,0xeb,0xd4};
    CHECK_EQ_INT(sl_protocol_decode(&r, f, one, sizeof one, s, 2), 0);
    CHECK_NEAR(s[0].value, 1, 1e-9);
    f[0].words=0;
    const uint8_t nan[] = {1,4,4,0x7f,0xc0,0,0,0xe2,0x6c};
    CHECK_EQ_INT(sl_protocol_decode(&r, f, nan, sizeof nan, s, 2), 0);
    CHECK(s[0].quality == SL_SAMPLE_NONFINITE && isnan(s[0].value));
    const uint8_t full[255] = {1,4,250,[253]=0xf0,[254]=0xa3};
    r.count=125;
    f[0].offset=123;
    CHECK_EQ_INT(sl_protocol_decode(&r, f, full, sizeof full, s, 2), 0);
    CHECK_NEAR(s[0].value, -1, 1e-9);
    r.address=65535;
    CHECK(sl_protocol_validate(&r, f)<0);
}
