import json
from pathlib import Path
import subprocess
import tempfile
import unittest

from simulator.modbus_slave import VirtualModbusSlave

BIN = "clients/cli/target/release/senselab"
PACKAGE = Path("build/packages/demo.th.v1.slpkg")


class PublicClient(unittest.TestCase):
    def test_raw_frames(self):
        vector = json.loads(Path("fixtures/vectors/modbus_rtu_th100.json").read_text())
        frames = {v["id"]: bytes.fromhex(v["hex"]) for v in vector["vectors"]}
        slave = VirtualModbusSlave("demo", 1, input_registers={0: 234, 1: 553})
        request = frames["read_request"]
        self.assertEqual(slave.handle_request(request), frames["normal"])
        self.assertIsNone(slave.handle_request(request[:-1] + b"\0"))
        self.assertIsNone(VirtualModbusSlave("other", 2).handle_request(request))
        responses = [v["hex"] for v in vector["vectors"] if v["dir"] == "response"]
        result = subprocess.run([BIN, "replay", "--profile", vector["profile"]],
                                input="\n".join(responses), text=True, capture_output=True)
        self.assertEqual(result.returncode, 1)
        report = json.loads(result.stdout)
        for key, value in vector["summary"].items():
            self.assertAlmostEqual(report["summary"][key], value)

    def test_package(self):
        result = subprocess.check_output([BIN, "pkg", "inspect", PACKAGE])
        self.assertEqual(json.loads(result)["package_id"], "demo.th.v1")
        with tempfile.TemporaryDirectory() as directory:
            bad = Path(directory) / "short.slpkg"
            bad.write_bytes(PACKAGE.read_bytes()[:-1])
            self.assertNotEqual(subprocess.run([BIN, "pkg", "inspect", bad],
                                               capture_output=True).returncode, 0)
