# CLI 发布操作

## 验收候选版本

首个候选版本为 v0.2.0。版本号来自 clients/cli/Cargo.toml。使用 rustup 管理的工具链，并确保 rustc 和 cargo 来自同一个工具链。打包需要标准库声明。

```sh
rustup component add rust-docs
make check cli-bundle test-install
```

test-install 使用本机包和临时下载目录验证安装、升级、摘要错误、版本错误、离线安装与演示帧。测试不访问正式发布地址。若在 macOS 交叉打包 Linux，安装 Zig、cargo-zigbuild 和下列目标。

```sh
rustup target add aarch64-unknown-linux-musl x86_64-unknown-linux-musl
python3 tools/bundle_cli.py --target aarch64-unknown-linux-musl
python3 tools/bundle_cli.py --target x86_64-unknown-linux-musl
```

在 GitHub Actions 选择 **Release CLI → Run workflow** 可演练全流程。PR 和 main 推送也会跑相同的构建。三个原生运行器分别编译、运行测试和试装。Linux 使用 musl-gcc，并检查 ELF 没有动态解释器。任一平台失败，后续汇总与发布都会停止。

下载 Actions 中名为 release 的产物，解压后执行 `shasum -a 256 -c SHA256SUMS`，核对 VERSION、install.sh 和三个压缩包。压缩包内有独立的文件校验清单、第三方声明与离线安装脚本。发布前复核许可、更新说明及目标提交。当前流程提供摘要校验，未配置代码签名或公证。

## 创建正式版本

以下命令会触发对外发布。仅在 main 上的目标提交已通过 Verify 和 Release CLI 且获准发布时执行。将示例版本替换为实际版本。

```sh
git fetch origin main --tags
git tag -a v0.2.0 origin/main -m "SenseLab CLI v0.2.0"
git push origin refs/tags/v0.2.0
```

只有 peaiot/SenseLab 的 v 开头标签推送可进入发布流程。标签必须与清单中的稳定版号完全一致。标签构建重新验收后，发布作业使用临时写权限创建 GitHub Release，上传全部六个文件并生成更新说明。手动执行工作流不会发布。

发布后从 README 的链接安装到临时 PREFIX，核对版本、doctor 和示例帧。若构建失败，检查失败平台日志。环境故障可在同一提交重跑。若已有同名 Release 或草稿，先检查已上传的资产，流程不会覆盖已有发布。代码修复使用新版本，保留已发布标签。用户可用 SENSELAB_VERSION 重新安装指定旧版本。
