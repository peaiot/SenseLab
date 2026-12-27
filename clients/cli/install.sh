#!/bin/sh
# Works from a source checkout or an extracted, platform-specific bundle.
set -eu
base=$(CDPATH='' cd -P "$(dirname "$0")" && pwd)
prefix=${PREFIX:-"$HOME/.local"}
case "$prefix" in /*) ;; *) echo "PREFIX 必须是绝对路径" >&2; exit 2;; esac
if [ -f "$base/Cargo.toml" ]; then
    cargo build --release --locked --manifest-path "$base/Cargo.toml" --target-dir "$base/target"
    src="$base/target/release/senselab"
else
    src="$base/senselab"
fi
dest="$prefix/bin/senselab"
mkdir -p "$prefix/bin"
if [ -d "$dest" ] || [ -L "$dest" ]; then
    echo "安装位置已被目录或链接占用: $dest" >&2
    exit 1
fi
tmp=$(mktemp "$prefix/bin/.senselab.XXXXXXXX")
trap 'rm -f "$tmp"' EXIT
install -m 755 "$src" "$tmp"
"$tmp" --version
mv -f "$tmp" "$dest"
trap - EXIT
echo "已安装 $dest" >&2
case ":${PATH:-}:" in *:"$prefix/bin":*) ;; *) echo "将 $prefix/bin 加入 PATH 后运行 senselab doctor" >&2;; esac
