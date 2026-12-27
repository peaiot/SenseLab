import hashlib
import json
import os
from pathlib import Path
import platform
import shutil
import subprocess
import tempfile
import unittest

from tools.release import assemble, PLATFORMS, version


class Release(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name).resolve()
        self.src = self.root / "input"
        self.src.mkdir()
        self.out = self.root / "release"

    def test_manifest(self):
        for label in PLATFORMS:
            (self.src / f"senselab-{label}.tar.gz").write_bytes(label.encode())
        with self.assertRaises(ValueError):
            assemble(self.src, self.out, "v0.0.0-invalid")
        assemble(self.src, self.out, version())
        sums = (self.out / "SHA256SUMS").read_text().splitlines()
        self.assertEqual(len(sums), 5)
        for line in sums:
            expected, name = line.split()
            self.assertEqual(hashlib.sha256((self.out / name).read_bytes()).hexdigest(), expected)
        with self.assertRaises(FileExistsError):
            assemble(self.src, self.out)

    def test_incomplete(self):
        with self.assertRaises(ValueError):
            assemble(self.src, self.out)
        self.assertFalse(self.out.exists())


class Install(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name).resolve()
        self.prefix = self.root / "install space"
        self.bin = self.prefix / "bin/senselab"
        self.env = dict(os.environ, PREFIX=str(self.prefix), SENSELAB_HOME=str(self.root / "data"),
                        PATH=f"{self.root}:{os.environ['PATH']}", MOCK=str(self.root),
                        TAG=version(), SENSELAB_VERSION="latest", SENSELAB_SHA256="")
        curl = self.root / "curl"
        curl.write_text("""#!/bin/sh
set -eu
while [ "$1" != -o ]; do shift; done
base=https://github.com/peaiot/SenseLab/releases
case "$3" in
  "$base/latest/download/VERSION") printf '%s\\n' "$TAG" > "$2" ;;
  "$base/download/$TAG/"*) cp "$MOCK/${3##*/}" "$2" ;;
  *) exit 22 ;;
esac
""")
        curl.chmod(0o755)
        name = f"senselab-{platform.system()}-{platform.machine()}.tar.gz"
        self.asset = self.root / name
        shutil.copyfile(Path("build") / name, self.asset)
        self.sha = hashlib.sha256(self.asset.read_bytes()).hexdigest()
        (self.root / "SHA256SUMS").write_text(f"{self.sha}  {name}\n")

    def install(self, success=True, **opts):
        result = subprocess.run(["sh", "install.sh"], env={**self.env, **opts},
                                capture_output=True, text=True)
        self.assertEqual(result.returncode == 0, success, result.stderr)

    def test_online_and_upgrade(self):
        self.install()
        data = Path(self.env["SENSELAB_HOME"])
        data.mkdir(exist_ok=True)
        (data / "keep").write_text("untouched")
        self.install(SENSELAB_VERSION=version(), SENSELAB_SHA256=self.sha)
        self.assertEqual((data / "keep").read_text(), "untouched")
        subprocess.run([self.bin, "doctor"], env=self.env, check=True)
        raw = subprocess.check_output([self.bin, "skill", "run", "decode",
                                       "01 04 04 00 EA 02 29 1A CE"], env=self.env)
        fields = json.loads(raw)["fields"]
        self.assertEqual([fields[key]["value"] for key in ("temp", "rh")], [23.4, 55.3])

    def test_failure_keeps_existing(self):
        self.bin.parent.mkdir(parents=True)
        self.bin.write_text("previous")
        self.install(False, SENSELAB_VERSION="../bad")
        self.install(False, TAG="v999.0.0")
        self.install(False, SENSELAB_SHA256="0" * 64)
        self.asset.write_bytes(b"corrupt")
        self.install(False)
        self.asset.unlink()
        self.install(False)
        self.assertEqual(self.bin.read_text(), "previous")
        self.assertEqual(list(self.bin.parent.iterdir()), [self.bin])

    def test_offline(self):
        offline = self.root / "offline"
        offline.mkdir()
        subprocess.run(["tar", "-xzf", self.asset], cwd=offline, check=True)
        check = ["sha256sum"] if shutil.which("sha256sum") else ["shasum", "-a", "256"]
        subprocess.run(check + ["-c", "SHA256SUMS"], cwd=offline, check=True,
                       stdout=subprocess.DEVNULL)
        subprocess.run(["sh", "install.sh"], cwd=offline, env=self.env, check=True)
        result = subprocess.check_output([self.bin, "--version"], env=self.env)
        self.assertEqual("v" + json.loads(result)["version"], version())
