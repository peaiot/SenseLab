# 从寄存器表到采样试运行

先确认要读的寄存器，再用独立读数核对字序和倍率。电脑直连仪表时，工具只发一条经确认的读请求。通过 SenseLab 管理口试运行时，只调整现有温湿度任务的周期。两条路径使用不同的串口，不能混接。

以下命令在 macOS 或 Linux 上运行，要求 Python 3.11+。从本分支构建的 CLI 已内置工具代码。也可以在本版解压目录中运行，跳过 make 并改设 `CLI=./senselab`。已发布的 v0.3.0 不含这些命令。

```sh
make cli
CLI=clients/cli/target/release/senselab
D=fixtures/meters
"$CLI" meter --manual "$D/voltage.csv" --samples "$D/voltage-pairs.csv"
"$CLI" meter --manual "$D/humidity.md" --samples "$D/humidity-pairs.csv"
```

## 1. 从厂家手册整理一段连续的读块

|示例|地址约定|读数如何核对|
|---|---|---|
|[Eastron SDM120，第 5 页](https://www.eastroneurope.com/images/uploads/products/protocol/SDM120-MODBUS_Protocol.pdf#page=5)|30001 对应功能码 04、地址 0|高字在前，`4366 0000` 为 230 V，两条均值 231.75 V|
|Vaisala HMP110 [寄存器表](https://docs.vaisala.com/r/M211060EN-N/en-US/GUID-899F92B4-583C-404B-A4BA-0D47330C6573/GUID-E824E3DB-16EE-4BB4-80A0-57E39B595A65/GUID-C5F41B53-3663-42E6-A334-B112697E4F4E)及[浮点格式](https://docs.vaisala.com/r/M211060EN-N/en-US/GUID-899F92B4-583C-404B-A4BA-0D47330C6573/GUID-F1D76D56-0F00-49E5-826F-0D5E8553F47B)|功能码 03、零基地址 0|低字在前，`0000 4248` 为 50 %RH，两条均值 52.5 %RH|

表格是按手册整理的最小示例，应答和参考值为独立构造的测试向量。两款外接仪表尚未实测。

- 输入 UTF-8 CSV、TSV 或 Markdown 表格，最多 64 KiB。手册可人工摘录或按下节调用外部 API，核对型号、手册版本与页码。参考 [CSV](../../fixtures/meters/voltage.csv)、[中文表格](../../fixtures/meters/humidity.md) 和[多字段表](../../fixtures/meters/bench.tsv)。
- `Register` 采用 30001 或 40001 起算的编号。若手册给出报文地址，填 `fc,address`，从 0 起算，可用 `0x`。一个文件只能有一个连续读块。
- 每个字段写明标识、类型、字序、倍率、加数和单位。工程值等于原值乘以倍率再加上加数。上下限同时给出或同时留空。`descriptor` 可保存后交给 [CLI 或 SDK](PROTOCOL.md)，`rows` 保留逐行质量码，无效值是 `null`。

### 需要时交给外部 API

客户端不解析 PDF，也不安装 PDF 或 OCR 组件。有寄存器表时直接用本地文件即可。只有本机操作者明确加上 `--send-pdf` 才会将整份 PDF 发送给配置的服务。请先确认文件可外发。指定寄存器只限制返回内容，仍会上传整份手册。

通过本机环境配置 `SL_PDF_API_URL`（完整 HTTPS 接口地址，例如 `https://api.openai.com/v1/chat/completions`）、`SL_PDF_MODEL` 和 `SL_PDF_API_KEY`。接口须支持 [Chat Completions PDF 文件输入](https://developers.openai.com/api/docs/guides/pdf-files/) 和 JSON 对象输出。该凭据独立于 AI 调试凭据。文件上限 16 MiB，客户端使用通用文件名，不跟随重定向，失败时不会改用其他服务。

```sh
"$CLI" meter --manual "$PDF" --send-pdf > catalog.json
jq -r '(["id","register","type","order","scale","bias","unit","page"], (.catalog[] | [.id,.register,.type,.order,.scale,.bias,.unit,.page])) | @csv' catalog.json > registers.csv
"$CLI" meter --manual registers.csv --register 30001 --samples "$D/voltage-pairs.csv"
```

第一条是唯一的联网步骤。外部服务返回 `registers` 数组，最多 125 项。CLI 校验字段、地址和数据格式，输出 `catalog`。请先对照原页确认型号、字序、倍率和单位，再用独立样本验证。后两条以 SDM120 电压为例，复用本地表格。也可以在第一条加 `--register 30001` 只请求一个字段。禁止把 PDF 上传与串口读取合并到同一命令。MCP 只能使用本地表格，无权发起手册上传。

### 复核私有二进制应答

```sh
"$CLI" meter --private "$D/fixed.json" --samples "$D/fixed-pairs.csv" > review.json
jq '.descriptor' review.json > reviewed.json
printf 'a5019cff41\na5019cff42\n' > frames.hex
"$CLI" meter --private reviewed.json --frames frames.hex
```

示例源于自定义台架向量。每帧 5 字节，前两个字节 `A5 01` 标识报文，接着是温度，最后一个字节等于前面各字节之和的低八位。参考 CSV 的两列是 `rx,value`，比对表显 −10 和 23.4 后，字段从无符号高字节在前修正为 `i16 / BA / 0.1`。第二条复核帧故意写错校验，结果是 `checksum` 和 `null`，均值只计第一条。

`senselab.fixed/1` 规定总长 4–256 字节、固定前缀和尾部校验，支持 `sum8`、`xor8`、`modbus-crc16-le`。校验覆盖尾部校验值之前的全部字节。`offset` 从帧首 0 起算，单位为字节。支持最多 16 个互不重叠的 i16、u16、i32、u32、f32 字段。用 `--frames` 按已有规则解码多字段。`--samples` 仅在已知偏移、宽度、校验和零加数的单字段内推断。没有唯一候选就停止。此格式不执行脚本，不主动探测未知设备，不下发固件，也不作为通用 Modbus 描述交给 SDK。

在第一条命令追加 `--model "$MODEL" --share-rules-and-summary` 可让模型通过 MCP 核对候选和统计，再以 `ai.patch` 给出修改项。本地重新检查每一项，模型无权改变偏移、帧长或访问串口。模型只收到原类型、字序、倍率、拟合结果和字段统计。请先确认字段名及单位允许分享。格式说明和原始帧保留在本地。

### MCP 客户端如何使用

以下命令分别作为 MCP 客户端的启动配置。每次启动只处理本机操作者指定的资料。换文件后重启服务。

```sh
"$CLI" mcp --stdio --meter --manual registers.csv
"$CLI" mcp --stdio --meter --manual registers.csv --register 30001 --samples "$D/voltage-pairs.csv"
"$CLI" mcp --stdio --meter --private "$D/fixed.json" --samples "$D/fixed-pairs.csv"
"$CLI" mcp --stdio --meter-plan --usb "$USB" --manual "$D/bench.tsv" --unit "$UNIT" --task "$TASK" --period-ms "$PERIOD"
```

新增工具参数均为 `{}`。第一条提供 `senselab_meter_catalog`。第二、三条提供 `senselab_meter_diagnose`、`senselab_meter_descriptor` 和 `senselab_meter_summary`。证据不足时先补采样，没有配置或统计时对应查询会失败。描述查询可见字段和私有帧前缀，请勿把敏感协议交给未授权客户端。

最后一条启动时通过管理口读取一次计划快照。`senselab_meter_preview` 仅返回前后周期数组和 `write=false`。调用不能改文件路径、指定端口或申请写入。实际试运行必须在本地按第 4 节重新预览并确认。

## 2. 不知道字序或符号时，用参照值排除错误解释

```sh
"$CLI" meter --samples "$D/ambiguous.csv" --label °C
"$CLI" meter --samples "$D/unknown.csv" --label °C
```

每行 `tx,rx,value` 依次填完整请求、应答（含 CRC）和当时的仪表显示值。需要同一请求的 2–64 组样本，原始数据和参考值都要有变化。前一例只有正数，无法区分有符号和无符号。后一例补入 −10 °C 后，只剩 `i16 / AB / 0.1`。`ambiguous` 或 `unsupported` 时返回非零退出码且不生成配置。

范围限于 Modbus RTU 03/04 单字段、一或两个寄存器。枚举 16/32 位整数、32 位浮点、常用字序及 0.001 到 1000 的十进制倍率，假设加数为零。`--tolerance` 为绝对误差，默认 0.00001。唯一匹配只在这组假设内成立，仍应另取一组数据复核。私有帧格式和自定义校验不在范围内。

### 让模型复核一次故意写错的字序

按[模型联测说明](MCP-LAB.md)准备服务地址和凭据。以下示例只改临时副本。

```sh
COPY=$(mktemp)
sed 's/低字在前/高字在前/' "$D/humidity.md" > "$COPY"
"$CLI" meter --manual "$COPY" --samples "$D/humidity-pairs.csv" \
  --model "$MODEL" --share-rules-and-summary
rm "$COPY"
```

本地先检查帧、参考值和唯一候选。模型通过 MCP 生成修正草稿、校验配置、解码并核对统计。预期 `corrected=true`，字序为 `CDAB`。工具参数或总结与本地结果不符会停止。`accept` 只说明本批应答全部有效，不授予设备操作权限。

默认本地运行。启用模型会分享规范化字段、单位、地址、站号、候选、引用及统计，请先脱敏。调试模型不会收到原始报文、文件路径、设备身份和部署凭据。单独指定 `--send-pdf` 时，PDF 服务会收到完整手册。输出包含现场数据，请在本地妥善保管。

## 3. 在独占的自动换向 RS485 适配器上单次读取

确认没有其他主站。先按现场参数设置 `UNIT`、`ADAPTER`、`BAUD` 和 `FRAMING`（8E1、8O1、8N1 或 8N2）。先运行第一条，对照手册核对 `request`，将原样的小写十六进制值填入 `REQUEST` 后才运行第二条。

```sh
"$CLI" meter --manual "$D/voltage.csv" --unit "$UNIT"
"$CLI" meter --manual "$D/voltage.csv" --unit "$UNIT" \
  --port "$ADAPTER" --baud "$BAUD" --framing "$FRAMING" --confirm-read "$REQUEST"
```

不会扫描站号、写寄存器或自动重试。总线忙或超时就停止。也可以用 `--frames samples.hex` 代替串口参数，每行一条完整应答。核对 `rows` 中的质量和仪表面板读数，不能仅凭程序退出码判断读数有效。直连路径已用伪终端验证，现场仍需核对接线、换向时序和实际读数。

## 4. 在管理口试运行并恢复

仅用于已配置的固定温湿度任务，必须与 `bench.tsv` 的字段、功能码、地址和指定站号一致。通用浮点描述不能直接写到这种固件。请在维护窗口执行，试运行会短暂停采、产生新运行号并改变回退记录。保持供电和 USB 连接。

```sh
# USB 是管理串口。TASK 和 UNIT 取自当前任务，PERIOD 为拟用的毫秒数。
"$CLI" --target "usb://$USB" task status
"$CLI" commission --usb "$USB" --manual "$D/bench.tsv" \
  --unit "$UNIT" --task "$TASK" --period-ms "$PERIOD"
```

预览只读。逐项比较 `before` 与 `plan.tasks`，确认只有一个周期改变。检查总线预算，确认现场允许试运行，再将预览的 `approval` 填入 `APPROVAL`。部署凭据由本机授权人员通过 `SL_DEPLOY_KEY_FILE` 指定文件路径，勿交给模型。确认摘要不能代替凭据。

```sh
"$CLI" commission --usb "$USB" --manual "$D/bench.tsv" \
  --unit "$UNIT" --task "$TASK" --period-ms "$PERIOD" --approve "$APPROVAL"
```

每次写入前 CLI 都核对设备、启动号、活动修订和操作序号。暂存后比对候选摘要，激活后检查每个任务的有效应答数是否增长，再回退并逐项核对原参数。`trial_valid` 和 `restored_valid` 分别列出两阶段各任务新增的有效应答数。S31 双 UART 台架已验证这一过程，台架从站由板上程序提供。

采样失败时脚本会尝试回退本次变更。断电、断线、进程终止、身份变化或其他人修改配置时无法保证自动恢复。若没有看到 `original_tasks_verified`，先查 `task status`，核对活动、候选和回退修订。保留凭据旁的待确认记录，结合预览的原参数和候选摘要核实操作结果。不要盲目重发或回退其他人的计划。
