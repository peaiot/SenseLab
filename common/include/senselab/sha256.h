#ifndef SENSELAB_SHA256_H
#define SENSELAB_SHA256_H

/* 标准 FIPS 180-4 SHA-256，纯 C17 零动态分配，用于配置与协议包摘要。 */

#include <stddef.h>
#include <stdint.h>

#define SL_SHA256_LEN 32u

typedef struct {
    uint32_t state[8];
    uint64_t bitlen;
    uint8_t buf[64];
    size_t buflen;
} sl_sha256_ctx_t;

void sl_sha256_init(sl_sha256_ctx_t *ctx);
void sl_sha256_update(sl_sha256_ctx_t *ctx, const uint8_t *data, size_t len);
void sl_sha256_final(sl_sha256_ctx_t *ctx, uint8_t out[SL_SHA256_LEN]);
void sl_sha256(const uint8_t *data, size_t len, uint8_t out[SL_SHA256_LEN]);

#endif
