# SenseLab CLI 0.3

## 安装和升级

### 使用 GitHub Release

正式版可从 https://github.com/peaiot/SenseLab/releases 下载。安装前可先查看脚本。下例以 v0.3.0 为例。

```sh
curl -fsSL https://github.com/peaiot/SenseLab/releases/download/v0.3.0/install.sh -o install-senselab.sh &&
  SENSELAB_VERSION=v0.3.0 PREFIX="$HOME/.local" sh install-senselab.sh
```

省略 SENSELAB_VERSION 时读取最新正式版的 VERSION。可用 SENSELAB_SHA256 指定从可信渠道独立取得的安装包摘要（64 位小写十六进制）。同一 Release 的 SHA256SUMS 可以检查传输完整性，不能独立证明发布者身份。

### 从源码安装

在 SenseLab 仓库根目录执行。需要 Rust 1.89 以上、Cargo、Make 和 C17 编译器。默认安装到当前用户的 `~/.local/bin`，可用绝对路径 `PREFIX=/opt/senselab` 改安装前缀。重复执行会更新该位置的 senselab 可执行文件，保留个人库。安装器不修改 shell 配置。

```sh
make install-cli
export PATH="$HOME/.local/bin:$PATH"
senselab --version
senselab doctor
senselab skill list
```

### 离线安装

将对应系统的压缩包和 Release 的 SHA256SUMS 一起复制到现场。解压前用 sha256sum 或 shasum -a 256 核对压缩包摘要，解压到空目录后用 `shasum -a 256 -c SHA256SUMS` 校验包内文件，再执行 `sh install.sh`。包内脚本不联网。正式 Linux 包使用静态 musl 构建。

自行制作离线包时，在相同操作系统和架构的构建机上运行 `make cli-bundle`。将 `build/senselab-系统-架构.tar.gz` 复制到现场电脑的空目录，解压后执行 `sh install.sh`。请使用可信构建机生成的包。自行打包的 Linux 默认构建还需兼容构建机的系统动态库。已解压的包也可直接运行 `./senselab doctor`。

可选的 Agent 操作指南用 `senselab skill install "$HOME/.agents/skills"` 安装。它创建 `senselab/SKILL.md`，遇到同名不同内容会退出，先比较本地改动。10 个内置技能无需另装。若要卸载，仅移除安装位置的 senselab 和自行安装的指南。

## 第一次接仪表

先查资料。TH-100 为演示型号，现场必须核对仪表型号、固件、接线、串口参数和地址。以下第一组命令只在本地运行。

```sh
senselab kb search TH100
senselab kb show demo.th.v1
senselab skill show decode
senselab skill run decode '01 04 04 00 EA 02 29 1A CE'
printf '%s\n' '01 04 04 FF 9C 02 29 CB 00' | senselab skill run replay
```

正常示例返回温度 23.4 °C、湿度 55.3 %RH。第二帧温度为 −10 °C。坏帧看质量码，无效值不能计为零。`skill run validate PLAN.json` 在本地按标准版 deploy 角色校验计划，不向设备写入。`skill run inspect FILE.slpkg` 检查协议包。

已知设备管理端口后，替换下面的目标。也可使用设备已启用的 `tcp://IP:7485` 管理通道。查询只读，不发起新的仪表轮询。仿真请使用原有的显式仿真命令。

```sh
SENSELAB_TARGET=usb:///dev/ttyUSB0
senselab skill run identity --target "$SENSELAB_TARGET"
senselab skill run sampling --target "$SENSELAB_TARGET"
senselab skill run history --target "$SENSELAB_TARGET"
senselab skill run trace --target "$SENSELAB_TARGET"
senselab skill run mqtt --target "$SENSELAB_TARGET"
senselab skill run gaps --target "$SENSELAB_TARGET"
```

先核对身份和启动号，再按运行号比较任务计数。历史技能只读一页，继续翻页用 `senselab --target "$SENSELAB_TARGET" history page 2 CURSOR`。MQTT 计数仅说明设备侧状态。

## 资料与个人记忆

知识库包括演示协议源、Agent 操作指南，以及采样、存储、网络和诊断手册。导入仅保存 UTF-8 文本，不加载可执行协议。不同版本使用不同 ID。个人记忆按键更新，建议使用站点、设备和用途组合的键。

```sh
senselab kb list
senselab kb import meter.v2 manual.md
senselab kb search 量程
senselab kb show meter.v2
printf '%s\n' '上次核对使用任务 11' | senselab memory put north.s31.task -
senselab memory search north.s31
senselab memory show north.s31.task
senselab memory export notes.json
senselab memory restore notes.json
senselab memory remove north.s31.task
```

两库都支持 list、show、search、remove、export、restore。导入文本或写笔记可用 `-` 从标准输入读取。ID 允许文字、数字和点、下划线、短横线，最多 96 字节。每条最多 256 KiB，每库最多 512 条，JSON 最多 8 MiB。检索不区分大小写，返回最多 40 处匹配、来源、从 1 开始的行号和摘录。可用 show 取全文。导出仅含本地条目，目标文件须不存在；恢复时相同记录去重，同名内容冲突则整批取消。两种库不能混用。

数据目录依次取 `SENSELAB_HOME`、`$XDG_DATA_HOME/senselab`、`~/.local/share/senselab`。使用绝对路径。文件为本机明文，禁止存放凭据。新建目录和文件在 Unix 分别限制为 0700 和 0600。更换数据目录不迁移数据。遇到损坏文件先另存原件，在空目录恢复备份。

## 脚本与 MCP

标准输出为 JSON，帮助和诊断在标准错误。`doctor` 与 `--json doctor` 等价，只检查本地库，不验证设备在线。新增本地命令失败时退出 2 并在标准错误返回 `{"error":"..."}`。技能执行沿用底层命令的结果、错误和退出码。脚本同时检查退出码、result 和字段质量。原生命令见 `senselab --help`。

`senselab mcp --stdio` 增加 `senselab_skills` 和 `senselab_kb_search`，只公开内置说明和参考资料。此限制仅适用于这两个工具，拥有本机 shell 权限的调用方仍可按操作系统权限读取本地文件。

## 自定义仪表协议（v0.3.0 起）

见[手册摘录、CLI、MCP 与 SDK 完整示例](PROTOCOL.md)。`protocol draft` 接受结构化手册摘录，`validate` 校验完整 JSON，`analyze` 按字段统计，`header` 导出 C17 定义。新增六个工具只处理离线配置和启动时选定的应答样本。

[真实模型联测](MCP-LAB.md)提供可重复执行的冷库样例和 USB 台架流程，列出了模型可见数据、所需权限及错误排查方法。

[仪表接入与 AI 调试](COMMISSION.md)介绍内置的 `meter`、`commission` 和只读 MCP 工具。可从文本 PDF 提取寄存器，复核私有定长帧，用参考读数纠正字序，预览和试运行采样计划。需要本分支构建的 CLI 和 Python 3.11+，PDF 另需 pypdf。
