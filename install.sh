#!/bin/sh
# Download the CLI from a stable GitHub Release. No shell profile changes.
set -eu
fail() { echo "SenseLab: $*" >&2; exit 1; }

main() (
    prefix=${PREFIX:-"$HOME/.local"}
    case "$prefix" in /*) ;; *) fail 'PREFIX 必须是绝对路径';; esac
    case "$(uname -s)-$(uname -m)" in
        Darwin-arm64) platform=Darwin-arm64 ;;
        Linux-x86_64) platform=Linux-x86_64 ;;
        Linux-aarch64|Linux-arm64) platform=Linux-aarch64 ;;
        *) fail '此平台没有预编译包，请从源码构建' ;;
    esac
    dest="$prefix/bin/senselab"
    if [ -d "$dest" ] || [ -L "$dest" ]; then fail "目标为目录或符号链接 $dest"; fi
    tmp=$(mktemp -d)
    staged=''
    trap 'rm -rf "$tmp"; if [ -n "$staged" ]; then rm -f "$staged"; fi' EXIT
    trap 'exit 1' INT TERM HUP
    base=https://github.com/peaiot/SenseLab/releases
    fetch() {
        curl -fsSL --proto '=https' --proto-redir '=https' --retry 2 --connect-timeout 15 \
            -o "$tmp/$2" "$base/$1/$2" || fail "下载 $2 失败，请检查网络和 Release 是否存在"
    }
    version=${SENSELAB_VERSION:-latest}
    if [ "$version" = latest ]; then
        fetch latest/download VERSION
        version=$(cat "$tmp/VERSION")
    fi
    case "$version" in *[!0-9.v]*|'') fail '版本格式应为 vX.Y.Z';; esac
    echo "$version" | grep -Eq '^v[0-9]+\.[0-9]+\.[0-9]+$' || fail '版本格式应为 vX.Y.Z'
    asset="senselab-$platform.tar.gz"
    expected=${SENSELAB_SHA256:-}
    if [ -z "$expected" ]; then
        fetch "download/$version" SHA256SUMS
        expected=$(awk -v file="$asset" '$2 == file {print $1}' "$tmp/SHA256SUMS")
    fi
    case "$expected" in *[!a-f0-9]*) fail 'SHA-256 格式错误';; esac
    [ "${#expected}" -eq 64 ] || fail '缺少有效的 SHA-256'
    fetch "download/$version" "$asset"
    if command -v sha256sum >/dev/null 2>&1; then
        actual=$(sha256sum < "$tmp/$asset")
    else
        actual=$(shasum -a 256 < "$tmp/$asset")
    fi
    [ "${actual%% *}" = "$expected" ] || fail '安装包 SHA-256 不符'
    mkdir -p "$prefix/bin"
    staged=$(mktemp "$prefix/bin/.senselab.XXXXXXXX")
    tar -xzOf "$tmp/$asset" senselab > "$staged"
    chmod 755 "$staged"
    [ "$("$staged" --version)" = "{\"version\":\"${version#v}\"}" ] || fail 'CLI 版本不符'
    mv -f "$staged" "$dest"
    staged=''
    echo "已安装 SenseLab $version 到 $dest"
    echo "运行 \"$dest\" doctor 检查环境"
)
main "$@"
