"""Run the packaged entry points outside the source checkout."""
import json
from pathlib import Path
import subprocess
import tempfile
import unittest

from tools import mcp_lab as lab, manual_pdf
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

    def test_sdm_catalog_and_address(self):
        pages = [
            "SDM120-Modbus RTU Protocol V2.4",
            "30001 Voltage 4 Volts Float 00 00\n30007 Current 4 Amps Float 00 06",
        ]
        with patch.object(manual_pdf, "pages", return_value=pages):
            catalog = manual_pdf.extract("manual.pdf", inventory=True)["catalog"]
            self.assertEqual([r["register"] for r in catalog], [30001, 30007])
            self.assertEqual(catalog[0]["page"], 2)
            self.assertIn("current,30007,f32,ABCD,1,0,A,2", manual_pdf.extract("manual.pdf", 30007))
            pages[1] = pages[1].replace("00 06", "00 07")
            with self.assertRaisesRegex(lab.Rejected, "pdf_address_conflict"):
                manual_pdf.extract("manual.pdf", 30007)

    def test_pdf(self):
        try:
            from pypdf import PdfWriter
            from pypdf.generic import DictionaryObject, NameObject, DecodedStreamObject
        except ImportError:
            self.skipTest("optional pypdf unavailable")
        pdf = self.root / "meter.pdf"
        w = PdfWriter()
        page = w.add_blank_page(width=610, height=300)
        w.write(str(pdf))
        self.run_cli("meter", "--manual", pdf, "--unit", "1", ok=False)
        font = DictionaryObject(
            {
                NameObject("/Type"): NameObject("/Font"),
                NameObject("/Subtype"): NameObject("/Type1"),
                NameObject("/BaseFont"): NameObject("/Courier"),
            }
        )
        page[NameObject("/Resources")] = DictionaryObject(
            {NameObject("/Font"): DictionaryObject({NameObject("/F1"): font})}
        )
        stream = DecodedStreamObject()
        stream.set_data(
            b"BT /F1 11 Tf 30 220 Td (Field Register Format Order Scale Bias Unit) Tj 0 -20 Td (voltage 30001 f32 ABCD 1 0 V) Tj ET"
        )
        page[NameObject("/Contents")] = w._add_object(stream)
        w.write(str(pdf))
        with lab.session(CLI, "--meter", "--manual", str(pdf)) as c:
            self.assertEqual(c.call("senselab_meter_catalog", {})["data"][0]["id"], "voltage")
        out = self.run_cli("meter", "--manual", pdf, "--unit", "1")
        self.assertEqual(out["request"], "01040000000271cb")
        self.assertEqual(out["descriptor"]["map"]["fields"][0]["page"], 1)
        with lab.session(CLI, "--meter", "--manual", str(pdf), "--unit", "1") as c:
            self.assertEqual(c.call("senselab_meter_descriptor", {})["data"], out["descriptor"])
