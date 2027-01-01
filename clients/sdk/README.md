# C17 SDK

## TH-100 原始应答复核

C17 [复核接口](include/senselab/replay.h) 使用公共库的 Modbus RTU 校验、字段解码和在线统计。Rust CLI、只读 MCP 和 Android JNI 都调用这一接口。仅支持 [demo.th.v1](../../profiles/demo.th.v1.yaml)，即从站 1、FC04、起始地址 0、两个大端寄存器。温度为有符号数，湿度为无符号数，均除以 10。应答本身不含起始地址，使用前须核对采样请求和型号。

## 命令行

在仓库根目录构建并输入 [T06 独立向量](../../fixtures/vectors/modbus_rtu_th100.json)。

```sh
make cli
cli=clients/cli/target/release/senselab
jq -r '.vectors[] | select(.dir == "response") | .hex' fixtures/vectors/modbus_rtu_th100.json |
  "$cli" replay --profile demo.th.v1
```

每个非空行是一帧应答，支持连续十六进制、空格、制表符以及 LF 和 CRLF 换行。保留原行号。每批最多 64 帧、65536 字节，超过任一上限整批拒绝。单帧不能含下一帧的字节。串口接收仍使用流式解析器。

| 退出码 | 语义 |
|---|---|
| 0 | 全部帧和字段有效 |
| 1 | 报告已生成，存在无效帧或越界字段。上面的示例预期返回 1 |
| 2 | 参数无效、无输入、批次超限或输入读取失败 |

`rows` 中的 `result` 区分正常、CRC 损坏、设备异常、帧不完整、应答不匹配和非十六进制输入。只有合法异常帧才给出 `exception_code`。坏帧的 `fields` 为空。湿度超出 0–100 %RH 时，该字段为 `invalid` 且值为空，温度仍参与统计。整行质量为 `partial`。`summary.valid` 计完整有效帧数，`temp_valid` 和 `rh_valid` 分别计有效字段数。没有有效值的字段均值为空。

四帧示例中，正常和负温应答的温度均值为 (23.4 − 10.0) / 2 = 6.7 °C，湿度均值为 55.3 %RH。第三帧 CRC 错误，第四帧为异常码 0x02。后两帧不计入均值。

运行 `make test-core` 检查 C17 接口。MCP 也提供只读工具 `senselab_rtu_replay`。

## 自定义寄存器读块

按[协议教程](../cli/PROTOCOL.md)生成 meter.json，或使用实验室导出的完整协议。下面的命令在仓库根目录执行。头文件只有只读描述，不含原始应答。修改后重新生成，运行时无需 JSON 解析器。

```sh
make sdk cli
clients/cli/target/release/senselab protocol header meter.json |
  python3 -c 'import json,sys; print(json.load(sys.stdin)["header"])' > build/meter.h
cc -std=c17 -Icommon/include -Iclients/sdk/include -Ibuild clients/sdk/examples/meter.c build/libsenselab.a -lm -o build/meter
build/meter
```

示例用第一条冷库应答，预期为 −10 和 55.3。生成的 meter_read 使用占位站号 1，在副本上按实际站号修改。字段顺序与 JSON 数组一致。sl_protocol_validate 返回 0 表示有效，负值表示读块或指针错误，正值为第一个错误字段的序号，从 1 开始。

sl_protocol_decode 每次处理一条完整应答，输入和输出内存由调用方提供。返回值非零时不能消费结果。成功时仍需逐字段检查 quality，只有 SL_SAMPLE_GOOD 才能参与统计。其他读数为 NAN。缺测传入 NULL 和长度 0。协议描述只供离线解码，不改变设备端任务上限。
