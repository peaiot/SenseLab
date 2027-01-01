"""Run the packaged entry points outside the source checkout."""
import json
import os
import io
from pathlib import Path
import subprocess
import tempfile
import unittest

from tools import mcp_lab as lab, manual_api, meter
from unittest.mock import patch

CLI = str(Path("clients/cli/target/release/senselab").resolve())
DATA = Path("fixtures/meters").resolve()
FIXED = str(DATA / "fixed.json")
PAIRS = str(DATA / "fixed-pairs.csv")


class Instruments(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)
        self.input = self.root / "input"

    def run_cli(self, *args, ok=True):
        r = subprocess.run([CLI, *args], cwd=self.root, capture_output=True, timeout=15)
        self.assertEqual(r.returncode == 0, ok, r.stderr)
        return json.loads(r.stdout) if r.stdout else None

    def test_packaged(self):
        result = self.run_cli("meter", "--samples", DATA / "unknown.csv", "--label", "°C")
        self.assertEqual(result["descriptor"]["map"]["fields"][0]["type"], "i16")
        self.assertEqual(
            self.run_cli("meter", "--samples", DATA / "ambiguous.csv", ok=False)["fit"]["decision"],
            "ambiguous",
        )
        self.run_cli(
            "commission",
            "--usb",
            "tcp://invalid",
            "--manual",
            DATA / "bench.tsv",
            "--task",
            "1",
            "--unit",
            "1",
            "--period-ms",
            "2000",
            ok=False,
        )

    def test_fixed(self):
        out = self.run_cli("meter", "--private", FIXED, "--samples", PAIRS)
        self.assertTrue(out["corrected"])
        self.assertEqual(out["fit"]["candidates"], [dict(type="i16", order="BA", scale=0.1)])
        self.assertAlmostEqual(out["summary"]["temperature"]["mean"], 6.7)
        corrected = self.root / "corrected.json"
        corrected.write_text(json.dumps(out["descriptor"]))
        self.input.write_text("a5019cff41\na5019cff42\nb5019cff51\n0011\nxyz\n")
        report = self.run_cli("meter", "--private", corrected, "--frames", self.input)
        fields = [r["fields"]["temperature"] for r in report["rows"]]
        self.assertEqual([r["quality"] for r in fields], ["good", "checksum", "prefix", "length", "hex"])
        self.assertEqual([r["value"] for r in fields], [-10, None, None, None, None])
        self.run_cli("meter", "--private", FIXED, "--port", "/dev/null", ok=False)
        d = out["descriptor"]
        d["fields"][0]["offset"] = 3
        corrected.write_text(json.dumps(d))
        self.run_cli("meter", "--private", corrected, "--frames", self.input, ok=False)

    def test_more_checksums(self):
        d = json.loads(Path(FIXED).read_text())
        for checksum, line in [("xor8", "a5010001a5"), ("modbus-crc16-le", "01040200ea38bf")]:
            d.update(
                checksum=checksum, length=len(line) // 2, prefix=line[:-6] if checksum == "xor8" else "010402"
            )
            d["fields"][0]["offset"] = len(d["prefix"]) // 2
            self.input.write_text(json.dumps(d))
            frames = self.root / "frames"
            frames.write_text(line + "\n" + line[:-2] + "00\n")
            out = self.run_cli("meter", "--private", self.input, "--frames", frames)
            self.assertEqual(out["summary"]["temperature"]["invalidLines"], [2])

    def test_snapshot(self):
        self.input.write_text(Path(PAIRS).read_text())
        with lab.session(CLI, "--meter", "--private", FIXED, "--samples", str(self.input)) as c:
            self.input.unlink()
            self.assertTrue(c.call("senselab_meter_diagnose", {})["data"]["corrected"])
            self.assertEqual(c.call("senselab_meter_summary", {})["data"]["temperature"]["valid"], 2)
            self.assertNotIn("senselab_meter_preview", c.tools)
            with self.assertRaises(lab.Rejected):
                c.call("senselab_meter_descriptor", {"path": FIXED})
        for flags in [("--meter", "--port"), ("--meter-plan", "--approve"), ("--meter", "--cli")]:
            self.run_cli("mcp", "--stdio", *flags, "bad", ok=False)
        with lab.session(CLI) as c:
            self.assertNotIn("senselab_meter_descriptor", c.tools)

    def test_no_implicit_upload(self):
        pdf = self.root / "private.pdf"
        pdf.write_bytes(b"%PDF-1.7\nexample")
        with patch.dict(os.environ, {}, clear=False):
            for key in ("SL_PDF_API_KEY", "SL_PDF_MODEL", "SL_PDF_API_URL"):
                os.environ.pop(key, None)
            self.run_cli("meter", "--manual", pdf, ok=False)
            self.run_cli("meter", "--manual", pdf, "--send-pdf", ok=False)
            self.run_cli("mcp", "--stdio", "--meter", "--manual", pdf, "--send-pdf", ok=False)
        with lab.session(CLI, "--meter", "--manual", str(DATA / "voltage.csv")) as c:
            self.assertEqual(c.call("senselab_meter_catalog", {})["data"][0]["register"], 30001)

    @patch.dict(
        os.environ,
        SL_PDF_API_URL="https://example.invalid/v1/chat/completions",
        SL_PDF_API_KEY="test",
        SL_PDF_MODEL="demo",
    )
    @patch("urllib.request.build_opener")
    def test_external_contract(self, build):
        pdf = self.root / "private.pdf"
        pdf.write_bytes(b"%PDF-1.7\nexample")
        row = dict(id="voltage", register=30001, type="f32", order="ABCD", scale=1, bias=0, unit="V", page=5)

        def response():
            message = dict(content=json.dumps(dict(registers=[row])))
            return io.BytesIO(
                json.dumps(dict(choices=[dict(finish_reason="stop", message=message)])).encode()
            )

        send = build.return_value.open
        send.return_value = response()
        from types import SimpleNamespace

        args = SimpleNamespace(
            manual=str(pdf),
            send_pdf=True,
            private=None,
            port=None,
            register=30001,
            unit=None,
            frames=None,
            samples=None,
            model=None,
            cli=CLI,
            id="meter.review",
        )
        self.assertEqual(meter.run(args)["catalog"], [row])
        request = send.call_args.args[0]
        self.assertEqual(request.full_url, os.environ["SL_PDF_API_URL"])
        self.assertNotIn(b"private.pdf", request.data)
        self.assertEqual(
            json.loads(request.data)["messages"][0]["content"][1]["file"]["filename"], "manual.pdf"
        )
        args.send_pdf = False
        with self.assertRaises(lab.Rejected):
            meter.run(args)
        send.assert_called_once()
        row["register"] = 30007
        send.return_value = response()
        with self.assertRaises(lab.Rejected):
            manual_api.fetch(pdf, 30001)
        os.environ["SL_PDF_API_URL"] = "http://example.invalid"
        with self.assertRaises(lab.Rejected):
            manual_api.fetch(pdf, None)
        self.assertEqual(send.call_count, 2)
