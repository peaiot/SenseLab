# SenseLab

[![Verify](https://github.com/peaiot/SenseLab/actions/workflows/ci.yml/badge.svg)](https://github.com/peaiot/SenseLab/actions/workflows/ci.yml)
[![Release CLI](https://github.com/peaiot/SenseLab/actions/workflows/release.yml/badge.svg)](https://github.com/peaiot/SenseLab/actions/workflows/release.yml)
[![Apache-2.0](https://img.shields.io/badge/license-Apache--2.0-blue)](LICENSE)

用一条命令复核 Modbus RTU 应答，连接 SenseLab 设备，检查采样计划。CLI 内置 10 个技能，支持离线查阅仪表资料、保存现场笔记和通过 MCP 提供只读工具。需要嵌入自己的应用时，可直接使用 C17 SDK。

**自定义仪表协议（v0.3.0 起）**　[从手册生成配置](clients/cli/PROTOCOL.md)，在[在线实验室](https://senselab.talkincode.net/lab/#custom)、CLI 和 [C17 SDK](clients/sdk/README.md) 中复核同一批应答。支持只读 MCP 工具，从 v0.2.0 升级后请重启 MCP 服务以刷新工具列表。

## 快速安装

先查看 [GitHub Releases](https://github.com/peaiot/SenseLab/releases)。**如果还没有正式版本，请先用下方的源码安装。** 有正式版本后，在 macOS 或 Linux 执行以下命令即可安装最新稳定版。需要 curl、tar 和 sha256sum 或 shasum。

```sh
curl -fsSL https://github.com/peaiot/SenseLab/releases/latest/download/install.sh -o install-senselab.sh &&
  sh install-senselab.sh
export PATH="$HOME/.local/bin:$PATH"
senselab --version
senselab doctor
```

安装脚本会校验压缩包的 SHA-256 和程序版本，再替换用户目录中的可执行文件。无需 sudo，不修改 shell 配置。重复执行即可升级，知识库和记忆保留。若需固定版本或校验独立取得的摘要，见 [CLI 安装指南](clients/cli/README.md)。

| 系统 | CPU | 离线包 |
|---|---|---|
| macOS | Apple Silicon | `senselab-Darwin-arm64.tar.gz` |
| Linux | Intel / AMD 64 位 | `senselab-Linux-x86_64.tar.gz` |
| Linux | ARM64 | `senselab-Linux-aarch64.tar.gz` |

### 从源码安装

准备 Rust 1.89+、Cargo、C17 编译器和 Make。运行测试还需要 Python 3.11+。首次构建会下载锁定的依赖。

```sh
git clone https://github.com/peaiot/SenseLab.git
cd SenseLab
make install-cli
export PATH="$HOME/.local/bin:$PATH"
senselab doctor
```

## 第一次使用

### 手上只有一帧应答

无需连接设备。先查演示仪表资料，再解码保存的十六进制应答。

```sh
senselab kb search TH100
senselab skill run decode '01 04 04 00 EA 02 29 1A CE'
```

按 TH-100 演示寄存器表，两个寄存器分别为 234 和 553，换算结果为 **23.4 °C、55.3 %RH**。现场使用前要核对仪表型号、请求和寄存器表。处理 JSON 时同时检查退出码、结果和字段质量。

### 已接入 SenseLab 设备

```sh
senselab --target usb:///dev/ttyUSB0 hello
senselab skill list
```

把串口路径换成实际设备。前面的 `doctor` 只检查本机环境，`hello` 才会访问设备。写入配置或部署任务前先核对设备身份和操作权限。

### 想接入 AI 助手

[真实模型与 MCP 联测教程](clients/cli/MCP-LAB.md)演示如何让助手查手册、生成配置、核对已有采样任务的新应答，再用符号位对照实验识别误读。可先用公开冷库样例验证，无需硬件。

[仪表接入与 AI 调试](clients/cli/COMMISSION.md)介绍内置的 `meter`、`commission` 和只读 MCP 工具。可从文本 PDF 提取寄存器，复核私有定长帧，用参考读数纠正字序，预览和试运行采样计划。需要本分支构建的 CLI 和 Python 3.11+，PDF 另需 pypdf。

在支持 MCP 的客户端配置标准输入输出服务。如果客户端找不到命令，请把 command 改为可执行文件的绝对路径。

```json
{
  "mcpServers": {
    "senselab": {"command": "senselab", "args": ["mcp", "--stdio"]}
  }
}
```

可选的 Agent 操作指南可通过 `senselab skill install "$HOME/.agents/skills"` 安装。个人资料保存在本机，使用方法见 [知识库与记忆](clients/cli/README.md)。

## 开发与测试

```sh
make check
senselab skill run validate fixtures/plans/job-60.json
senselab skill run inspect build/packages/demo.th.v1.slpkg
```

- [C17 SDK](clients/sdk/README.md) · 执行 `make sdk`，引入 common/include 和 clients/sdk/include，链接 build/libsenselab.a 和数学库。
- [设备协议](protocol/README.md) · 查看客户端与设备之间的消息约定。
- [原始帧模拟器](simulator/README.md) · 从请求生成应答字节。CLI 的 sim:// 目标需要另行运行兼容服务。
- [演示资料](knowledge/sources/demo.th.v1.yaml) · 修改后执行 `make compile-kb`，检查 build/packages 中的协议包和索引。修改 knowledge/guides 后需重建 CLI。
- [构建和发布](RELEASING.md) · 本地打包、三平台验收、标签规则与失败处理。

本仓库包含客户端和公共库。设备固件、移动应用单独维护。项目自有代码采用 [Apache-2.0](LICENSE)，第三方许可与声明见 [NOTICE](NOTICE.md)。
