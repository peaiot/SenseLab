#include "test.h"

int sl_test_failures = 0;
int sl_test_checks = 0;

static void run(const char *name, void (*fn)(void))
{
    int before = sl_test_failures;
    fn();
    printf("%-16s %s\n", name, sl_test_failures == before ? "pass" : "FAIL");
}

int main(void)
{
    run("replay", test_replay);
    run("protocol", test_protocol);
    run("ble", test_ble);
    run("crc16", test_crc16);
    run("modbus_rtu", test_modbus_rtu);
    run("codec", test_codec);
    run("stats", test_stats);
    run("sku", test_sku);
    run("sha256", test_sha256);
    printf("%d checks, %d failures\n", sl_test_checks, sl_test_failures);
    return sl_test_failures == 0 ? 0 : 1;
}
