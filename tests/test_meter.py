import json
import os
import pty
import select
import subprocess
from pathlib import Path
import tempfile
import unittest
from unittest.mock import Mock, patch
from types import SimpleNamespace

from tools import meter as m, commission as c

DATA = Path("fixtures/meters")
CLI = "clients/cli/target/release/senselab"


class Meters(unittest.TestCase):
    def run_tool(self, *args):
        return json.loads(subprocess.check_output(["python3", "tools/meter.py", "--cli", CLI, *args]))

    def test_manuals(self):
        for name, ext, order, fc, mean in [
            ("voltage", "csv", "ABCD", 4, 231.75),
            ("humidity", "md", "CDAB", 3, 52.5),
        ]:
            out = self.run_tool("--manual", DATA / f"{name}.{ext}", "--samples", DATA / f"{name}-pairs.csv")
            self.assertFalse(out["corrected"])
            self.assertEqual(out["fit"]["function"], fc)
            self.assertEqual(out["fit"]["candidates"], [dict(type="f32", order=order, scale=1)])
            self.assertEqual(next(iter(out["summary"].values()))["mean"], mean)

    def test_repair_and_quality(self):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "data"
            path.write_text((DATA / "humidity.md").read_text().replace("低字在前", "高字在前"))
            out = self.run_tool("--manual", path, "--samples", DATA / "humidity-pairs.csv")
            self.assertTrue(out["corrected"])
            self.assertEqual(out["descriptor"]["map"]["fields"][0]["order"], "CDAB")
            path.write_text("010404436600000e1e\n")
            out = self.run_tool("--manual", DATA / "voltage.csv", "--unit", "1", "--frames", path)
            self.assertEqual(out["rows"][0]["fields"]["voltage"], {"value": None, "quality": "crc"})
            self.assertIsNone(out["summary"]["voltage"]["mean"])

    def test_unknown(self):
        out = self.run_tool("--samples", DATA / "unknown.csv", "--label", "°C")
        self.assertEqual(out["fit"]["candidates"], [dict(type="i16", order="AB", scale=0.1)])
        self.assertEqual(m.candidates((DATA / "ambiguous.csv").read_text(), 0.0001)["decision"], "ambiguous")
        text = (DATA / "unknown.csv").read_text()
        self.assertEqual(m.candidates(text.replace("-10", "-11"), 0.0001)["decision"], "unsupported")
        for corrupted in [
            text.replace("f8a9", "f8a8"),
            text.replace("31ca", "31cb"),
            text.replace("31ca", "31cb", 1),
        ]:
            with self.assertRaises(c.lab.Rejected):
                m.candidates(corrupted, 0.001)
        for fc in (6, 16):
            with self.assertRaises(c.lab.Rejected):
                m.rtu_request(1, fc, 0, 1)

    def test_serial(self):
        master, slave = pty.openpty()
        try:
            args = [
                "python3",
                "tools/meter.py",
                "--cli",
                CLI,
                "--manual",
                DATA / "voltage.csv",
                "--unit",
                "1",
                "--port",
                os.ttyname(slave),
                "--baud",
                "9600",
                "--framing",
                "8N1",
                "--confirm-read",
            ]
            self.assertNotEqual(subprocess.run([*args, "bad"], capture_output=True).returncode, 0)
            self.assertFalse(select.select([master], [], [], 0)[0])
            with subprocess.Popen([*args, "01040000000271cb"], stdout=subprocess.PIPE) as proc:
                self.assertTrue(select.select([master], [], [], 5)[0])
                self.assertEqual(os.read(master, 256).hex(), "01040000000271cb")
                os.write(master, bytes.fromhex("010404436600000e1f"))
                out = json.loads(proc.communicate(timeout=6)[0])
                self.assertEqual(out["summary"]["voltage"]["mean"], 230)
        finally:
            os.close(master)
            os.close(slave)


class Trial(unittest.TestCase):
    def setUp(self):
        self.args = SimpleNamespace(manual=DATA / "bench.tsv", unit=1, task=1, period_ms=1500)
        self.h = dict(bridge_id="demo", boot_id="5", op_seq_hwm=7, firmware_version="test", active_revision=1)
        self.s = dict(
            fault="",
            deactivated=False,
            candidate_revision=0,
            candidate_digest="",
            active_revision=1,
            rollback_revision=0,
            tasks=[
                dict(
                    task_id=1,
                    unit=1,
                    fc=4,
                    address=0,
                    period_ms=1000,
                    timeout_ms=120,
                    window_slots=5,
                    min_valid=4,
                )
            ],
        )
        self.r = c.preview(self.args, self.h, self.s)

    def test_stale(self):
        dev = Mock()
        for key in ("boot_id", "op_seq_hwm", "bridge_id"):
            h = {**self.h, key: 42}
            with self.assertRaises(c.lab.Rejected):
                c.trial(dev, h, c.preview(self.args, h, self.s), self.r["approval"])
        dev.call.assert_not_called()
        self.args.manual = DATA / "voltage.csv"
        with self.assertRaises(c.lab.Rejected):
            c.preview(self.args, self.h, self.s)

    def test_failure_restores_only_own_trial(self):
        for concurrent in (False, True):
            dev = Mock()
            dev.call.return_value = {"candidate_digest": self.r["digest"]}
            dev.snapshot.side_effect = [
                (
                    dict(self.h, op_seq_hwm=8),
                    dict(self.s, candidate_revision=2, candidate_digest=self.r["digest"]),
                ),
                (
                    dict(self.h, op_seq_hwm=10 if concurrent else 9, active_revision=2),
                    dict(self.s, active_revision=2, rollback_revision=1, tasks=self.r["plan"]["tasks"]),
                ),
            ]
            with patch.object(c, "observe", side_effect=[c.lab.Rejected("timeout"), [1]]):
                with self.assertRaises(c.lab.Rejected):
                    c.trial(dev, self.h, self.r, self.r["approval"])
            ops = [a.args[2] for a in dev.call.call_args_list]
            self.assertEqual(ops, ["stage", "activate"] + ([] if concurrent else ["rollback"]))
