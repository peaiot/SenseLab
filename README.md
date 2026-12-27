# SenseLab

用 CLI 或只读 MCP 连接 SenseLab 设备，离线复核原始 Modbus RTU 帧，管理仪表资料、采样计划和本地记忆。也可直接使用 C17 SDK 开发自己的客户端。

## 从一帧应答开始

在 macOS 或 Linux 安装 Rust 1.89+、Cargo、C17 编译器、Make 和 Python 3.11+。首次构建需要下载 Cargo.lock 中的依赖。以下示例无需设备。

```sh
make check
make install-cli
export PATH="$HOME/.local/bin:$PATH"
senselab doctor
senselab skill run decode '01 04 04 00 EA 02 29 1A CE'
senselab skill run validate fixtures/plans/job-60.json
senselab skill run inspect build/packages/demo.th.v1.slpkg
senselab kb search TH100
```

按演示型号解析应得到 23.4 °C 和 55.3 %RH。现场请先核对型号、请求和寄存器表。连接真实设备时执行 `senselab --target usb:///dev/ttyUSB0 hello`，端口替换为实际路径。写配置和下发任务会改变设备，先核对身份与权限。

## 开发入口

- [CLI、技能、知识库与安装包](clients/cli/README.md)。MCP 客户端使用命令 `senselab` 和参数 `["mcp","--stdio"]`。个人数据保存在本机，不要放进仓库。
- [C17 SDK](clients/sdk/README.md)。运行 `make sdk`，引入 common/include 和 clients/sdk/include，链接 build/libsenselab.a 和数学库。
- [设备协议](protocol/README.md) 和 [原始帧模拟器](simulator/README.md)。模拟器只生成应答字节。CLI 中的 sim:// 目标需要另行运行兼容服务。
- 修改 [演示资料](knowledge/sources/demo.th.v1.yaml) 后运行 `make compile-kb`，检查 build/packages 中的协议包和索引。内置指南在 knowledge/guides，修改后需重建 CLI。

本仓库可单独构建客户端，不包含设备固件或移动应用。发布状态见 [NOTICE](NOTICE.md)。

## 许可证与分发

项目自有代码采用 [Apache-2.0](LICENSE)，第三方声明见 [NOTICE](NOTICE.md)。
运行 `make cli-bundle` 构建当前平台离线安装包。构建机需安装 Rust 文档组件（rustup component add rust-docs），以便附带标准库版权声明。解压后可用 `shasum -a 256 -c SHA256SUMS` 校验文件，核对可信来源后再运行安装脚本。

交叉打包 Linux 时需安装 cargo-zigbuild、Zig 和对应 Rust 目标。运行 `python3 tools/bundle_cli.py --target aarch64-unknown-linux-musl`，x86_64 使用 `x86_64-unknown-linux-musl`。脚本重映射编译路径并检查本地路径残留。请使用生成的归档作为分发包。
