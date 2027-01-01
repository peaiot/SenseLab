"""Package the CLI, Cargo dependency notices and toolchain licenses, without local data."""
import argparse
import hashlib
import io
import os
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


def build(target, native_musl=False):
    env = os.environ.copy()
    flags = env.get("CARGO_ENCODED_RUSTFLAGS")
    if flags is None:
        flags = "\x1f".join(env.get("RUSTFLAGS", "").split())
    paths = [(Path.home(), "/builder"), (Path.cwd().resolve(), "/src")]
    if "CARGO_HOME" in env:
        paths.append((Path(env["CARGO_HOME"]).resolve(), "/cargo"))
    remap = [f"--remap-path-prefix={path}={dest}" for path, dest in paths]
    env["CARGO_ENCODED_RUSTFLAGS"] = "\x1f".join(filter(None, [flags, *remap]))
    args = ["cargo", "zigbuild" if target and not native_musl else "build", "--release", "--locked",
            "--manifest-path", "clients/cli/Cargo.toml", "--target-dir", "clients/cli/target"]
    if target:
        args += ["--target", target]
    subprocess.run(args, env=env, check=True)
    binary = Path("clients/cli/target") / (target or "") / "release/senselab"
    label = ("Linux-" + target.split("-")[0]) if target else f"{platform.system()}-{platform.machine()}"
    return binary, label


def bundle(binary, label, sources):
    if not re.fullmatch(r"[A-Za-z0-9_-]+", label):
        raise ValueError("invalid platform")
    files = notices()
    files.update({"senselab": binary.read_bytes(),
                  "README.md": Path("clients/cli/README.md").read_bytes(),
                  "install.sh": Path("clients/cli/install.sh").read_bytes()})
    for guide in ("COMMISSION.md", "MCP-LAB.md", "PROTOCOL.md"):
        files[guide] = (Path("clients/cli") / guide).read_bytes().replace(b"../../fixtures/meters/", b"fixtures/meters/")
    # Never collect local manuals, captures or device data by glob.
    for sample in ("ambiguous.csv", "bench.tsv", "fixed-pairs.csv", "fixed.json", "humidity-pairs.csv",
                   "humidity.md", "unknown.csv", "voltage-pairs.csv", "voltage.csv"):
        fixture = Path("fixtures/meters") / sample
        files[fixture.as_posix()] = fixture.read_bytes()
    for name in ("LICENSE", "NOTICE.md"):
        files[name] = (sources / name).read_bytes()
    mono = "third_party/monocypher/LICENCE.md"
    files[mono] = Path(mono).read_bytes()
    markers = [b"/Users/", b"/Volumes/", str(Path.cwd().resolve()).encode()]
    if Path.home() != Path("/"):
        markers.append((str(Path.home()) + "/").encode())
    if any(marker in files["senselab"] for marker in markers):
        raise ValueError("local build path in CLI binary")
    files["SHA256SUMS"] = "".join(
        f"{hashlib.sha256(data).hexdigest()}  {name}\n" for name, data in sorted(files.items())
    ).encode()
    out = Path("build") / f"senselab-{label}.tar.gz"
    out.parent.mkdir(exist_ok=True)
    with tempfile.TemporaryDirectory(dir=out.parent) as tmp:
        temp = Path(tmp) / out.name
        with tarfile.open(temp, "w:gz") as tar:
            for name, data in sorted(files.items()):
                entry = tarfile.TarInfo(name)
                entry.size = len(data)
                entry.mode = 0o755 if name in ("senselab", "install.sh") else 0o644
                tar.addfile(entry, io.BytesIO(data))
        temp.replace(out)
    print(out)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--target", choices=("aarch64-unknown-linux-musl", "x86_64-unknown-linux-musl"))
    parser.add_argument("--native-musl", action="store_true", help="use local musl-gcc on Linux")
    parser.add_argument("--notices", type=Path, default=Path("."))
    args = parser.parse_args()
    if args.native_musl:
        if platform.system() != "Linux" or args.target != f"{platform.machine()}-unknown-linux-musl":
            parser.error("--native-musl requires the matching Linux host and --target")
        os.environ["CC"] = "musl-gcc"
    bundle(*build(args.target, args.native_musl), args.notices)
