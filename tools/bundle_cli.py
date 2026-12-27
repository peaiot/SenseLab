"""Package the CLI, Cargo dependency notices and toolchain licenses, without local data."""
import argparse
import hashlib
import json
from pathlib import Path
import platform
import re
import subprocess
import tarfile
import tempfile


def run(*args):
    return subprocess.check_output(args, text=True).strip()


def notices():
    meta = json.loads(run("cargo", "metadata", "--locked", "--offline", "--format-version", "1",
                          "--manifest-path", "clients/cli/Cargo.toml"))
    lines = ["# Rust dependencies", "", run("rustc", "--version"), "",
             "| Package | Version | License |", "|---|---|---|"]
    files = {}
    for pkg in sorted(meta["packages"], key=lambda p: p["id"]):
        if pkg["id"] == meta["resolve"]["root"]:
            continue
        name, version = pkg["name"], pkg["version"]
        folder = Path(pkg["manifest_path"]).parent
        licenses = [p for p in folder.iterdir() if p.is_file() and
                    p.name.upper().startswith(("LICENSE", "LICENCE", "COPYING", "NOTICE", "UNLICENSE"))]
        if not licenses or not pkg["license"]:
            raise ValueError(f"missing license data for {name} {version}")
        lines.append(f"| {name} | {version} | {pkg['license']} |")
        for item in licenses:
            files[f"licenses/{name}-{version}/{item.name}"] = item.read_bytes()
    rust = Path(run("rustc", "--print", "sysroot")) / "share/doc/rust"
    files["licenses/rust/COPYRIGHT-library.html"] = (rust / "COPYRIGHT-library.html").read_bytes()
    for item in (rust / "licenses").glob("*.txt"):
        files[f"licenses/rust/licenses/{item.name}"] = item.read_bytes()
    files["THIRD-PARTY.md"] = ("\n".join(lines) + "\n").encode()
    return files


def bundle(binary, label, sources):
    if not re.fullmatch(r"[A-Za-z0-9_-]+", label):
        raise ValueError("invalid platform")
    files = notices()
    files.update({"senselab": binary.read_bytes(),
                  "README.md": Path("clients/cli/README.md").read_bytes(),
                  "install.sh": Path("clients/cli/install.sh").read_bytes()})
    for name in ("LICENSE", "NOTICE.md"):
        files[name] = (sources / name).read_bytes()
    mono = "third_party/monocypher/LICENCE.md"
    files[mono] = Path(mono).read_bytes()
    files["SHA256SUMS"] = "".join(
        f"{hashlib.sha256(data).hexdigest()}  {name}\n" for name, data in sorted(files.items())
    ).encode()
    out = Path("build") / f"senselab-{label}.tar.gz"
    out.parent.mkdir(exist_ok=True)
    with tempfile.TemporaryDirectory(dir=out.parent) as tmp:
        temp = Path(tmp) / out.name
        with tarfile.open(temp, "w:gz") as tar:
            import io
            for name, data in sorted(files.items()):
                entry = tarfile.TarInfo(name)
                entry.size = len(data)
                entry.mode = 0o755 if name in ("senselab", "install.sh") else 0o644
                tar.addfile(entry, io.BytesIO(data))
        temp.replace(out)
    print(out)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, default=Path("clients/cli/target/release/senselab"))
    parser.add_argument("--platform", default=f"{platform.system()}-{platform.machine()}")
    parser.add_argument("--notices", type=Path, default=Path("."))
    args = parser.parse_args()
    bundle(args.binary, args.platform, args.notices)
