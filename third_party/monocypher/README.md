# Monocypher 4.0.3

主机和固件使用 [上游源码](https://github.com/LoupVaillant/Monocypher/tree/ab2b16dd619ad5f6979a4fbe69cfa324a6fcc35f)。保留原始 [BSD-2-Clause / CC0 双许可](LICENCE.md)。下列文件从该提交直接复制，内容未修改。

| 上游路径 | SHA-256 |
|---|---|
| src/monocypher.c | `f1f838cdd483bdebe0df0ff5c5ed60535e496f769c6a2f933ac4c0b114207123` |
| src/monocypher.h | `fcaf6ed771358bb4f40fba016f6518ae86ec02b1b877d2cc35ad92d3a26fd7b3` |
| LICENCE.md | `a5781770269d2516e52ba4863f790c10a16da4089a1e81823aee19ff1e9026b0` |

[隧道 HAL](../../hal/crypto/subnetra_crypto.c) 调用 [带密钥的 BLAKE2b](https://monocypher.org/manual/blake2b) 和 [IETF ChaCha20-Poly1305](https://monocypher.org/manual/aead)。每份数据报单独初始化上下文。Runtime 通过函数表调用。主机与 S31 共用此适配和[远程请求认证](../../hal/crypto/remote.c)。Rust CLI 也链接同一版源码计算请求认证码。升级时核对来源、许可证与摘要，执行 `make check` 和两种板型的镜像隔离验收。
