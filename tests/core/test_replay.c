#include "test.h"
#include "senselab/replay.h"

#include <string.h>

#define SL_REPLAY(text) sl_th_replay((const uint8_t *)(text), sizeof(text) - 1u, &report)

void test_replay(void)
{
    sl_replay_report_t report;
    /* Appendix A plus the independently computed FC04 exception in test_modbus_rtu. */
    CHECK_EQ_INT(SL_REPLAY("01 04 04 00 EA 02 29 1A CE\r\n\t\n010404ff9c0229cb00\n"
                           "01040400ea02291acf\n018402c2c1"), SL_OK);
    CHECK_EQ_INT(report.count, 4);
    CHECK_EQ_INT(report.valid, 2);
    CHECK_NEAR(report.rows[0].temp, 23.4, 1e-9);
    CHECK_NEAR(report.rows[1].temp, -10, 1e-9);
    CHECK_EQ_INT(report.rows[1].line, 3);
    CHECK(strcmp(report.rows[2].result, "crc_error") == 0);
    CHECK(strcmp(report.rows[3].result, "exception") == 0);
    CHECK_EQ_INT(report.rows[3].exception_code, 2);
    CHECK(isnan(report.rows[2].temp) && isnan(report.rows[3].rh));
    CHECK_NEAR(report.temp_mean, 6.7, 1e-9);
    CHECK_NEAR(report.rh_mean, 55.3, 1e-9);

    CHECK_EQ_INT(SL_REPLAY("018402c2c2\n0104\n01040400ea02291ace00\n018402c2c100\ng0\n0"), SL_OK);
    CHECK_EQ_INT(report.valid, 0);
    CHECK(isnan(report.temp_mean) && isnan(report.rh_mean));
    CHECK(strcmp(report.rows[0].result, "crc_error") == 0);
    CHECK(strcmp(report.rows[1].result, "incomplete") == 0);
    CHECK(strcmp(report.rows[2].result, "invalid_response") == 0);
    CHECK(strcmp(report.rows[3].result, "invalid_response") == 0);
    CHECK(strcmp(report.rows[4].result, "invalid_hex") == 0);
    CHECK(strcmp(report.rows[5].result, "invalid_hex") == 0);
    /* FC04 responses for 100.0 and 100.1 %RH, independent CRC-16/Modbus. */
    CHECK_EQ_INT(SL_REPLAY("01040400ea03e8dace\n01040400ea03e91b0e"), SL_OK);
    CHECK_EQ_INT(report.valid, 1);
    CHECK_EQ_INT(report.temp_valid, 2);
    CHECK_EQ_INT(report.rh_valid, 1);
    CHECK_NEAR(report.temp_mean, 23.4, 1e-9);
    CHECK_NEAR(report.rh_mean, 100.0, 1e-9);
    CHECK(isnan(report.rows[1].rh));
    CHECK_EQ_INT(SL_REPLAY("\r\n  "), SL_ERR_INVALID_ARG);
    uint8_t rows[65 * 3];
    for (size_t i = 0; i < sizeof rows; i += 3) memcpy(rows + i, "01\n", 3);
    CHECK_EQ_INT(sl_th_replay(rows, sizeof rows - 3, &report), SL_OK);
    CHECK_EQ_INT(report.count, 64);
    CHECK_EQ_INT(sl_th_replay(rows, sizeof rows, &report), SL_ERR_LIMIT);
    CHECK_EQ_INT(report.count, 0);
}
