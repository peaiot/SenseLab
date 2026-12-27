"""Assemble the three tested archives without publishing or creating a tag."""
import argparse
import hashlib
from pathlib import Path
import re
import shutil
import tomllib

PLATFORMS = ("Darwin-arm64", "Linux-aarch64", "Linux-x86_64")


def version(tag=None):
    manifest = tomllib.loads(Path("clients/cli/Cargo.toml").read_text())
    expected = "v" + manifest["package"]["version"]
    if not re.fullmatch(r"v[0-9]+\.[0-9]+\.[0-9]+", expected) or tag not in (None, expected):
        raise ValueError(f"expected stable tag {expected}, got {tag}")
    return expected


def assemble(source, out, tag=None):
    selected = version(tag)
    packages = {f"senselab-{platform}.tar.gz" for platform in PLATFORMS}
    if {p.name for p in source.iterdir()} != packages:
        raise ValueError("expected exactly three platform archives")
    out.mkdir(parents=True, exist_ok=False)
    for name in packages:
        shutil.copyfile(source / name, out / name)
    shutil.copyfile("install.sh", out / "install.sh")
    (out / "VERSION").write_text(selected + "\n")
    sums = "".join(f"{hashlib.sha256(p.read_bytes()).hexdigest()}  {p.name}\n"
                   for p in sorted(out.iterdir()))
    (out / "SHA256SUMS").write_text(sums)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--tag")
    parser.add_argument("--source", type=Path, default=Path("artifacts"))
    parser.add_argument("--out", type=Path, default=Path("dist"))
    args = parser.parse_args()
    assemble(args.source, args.out, args.tag)
