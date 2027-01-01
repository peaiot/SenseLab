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

class Protocol(unittest.TestCase):
    batch = Path("fixtures/protocol/cold.hex")
    manual = json.loads(Path("fixtures/protocol/manual.json").read_text())

    def test_analysis(self):
        raw = subprocess.check_output([BIN, "protocol", "draft"], input=json.dumps(self.manual), text=True)
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "meter.json"
            path.write_text(raw)
            def analyze(text):
                return json.loads(subprocess.check_output([BIN, "protocol", "analyze", path, "1"],
                                                          input=text, text=True))
            r = analyze(self.batch.read_text())
            self.assertEqual(r["summary"]["temp"]["valid"], 4)
            self.assertAlmostEqual(r["summary"]["temp"]["mean"], -9.3)
            self.assertAlmostEqual(r["summary"]["rh"]["mean"], 55.9)
            self.assertEqual(r["summary"]["rh"]["invalidLines"], [3, 5])
            bad = analyze("\n01 84 02 C2 C1\n-\nAB\n")
            self.assertIsNone(bad["summary"]["temp"]["mean"])
            self.assertEqual([v["fields"]["temp"]["quality"] for v in bad["rows"]],
                             ["exception", "missing", "mismatch"])
            header = json.loads(subprocess.check_output([BIN, "protocol", "header", path]))["header"]
            (Path(tmp) / "meter.h").write_text(header)
            binary = Path(tmp) / "meter"
            subprocess.run(["cc", "-std=c17", "-Icommon/include", "-Iclients/sdk/include",
                            "-I", tmp, "clients/sdk/examples/meter.c", "build/libsenselab.a",
                            "-lm", "-o", binary], check=True)
            self.assertEqual(subprocess.check_output([binary], text=True).splitlines(), ["-10", "55.3"])
            for invalid in ['{"id":"x",'+raw[1:], raw.replace('"offset":1', '"offset":0'),
                            raw.replace('"AB"', '"DCBA"'), raw.replace('"revision":1', '"revision":0')]:
                path.write_text(invalid)
                self.assertNotEqual(subprocess.run([BIN, "protocol", "validate", path],
                                                   capture_output=True).returncode, 0)

    def test_session(self):
        for opts in ([], ["--frames", self.batch], ["--frames", self.batch, "--allow-evidence", "--allow-details"]):
            with subprocess.Popen([BIN, "mcp", "--stdio", *opts], stdin=subprocess.PIPE,
                                  stdout=subprocess.PIPE, text=True) as proc:
                def call(op, **args):
                    params = {"name": "senselab_protocol_"+op, "arguments": args}
                    proc.stdin.write(json.dumps({"jsonrpc":"2.0", "id":1,"method":"tools/call","params":params})+"\n")
                    proc.stdin.flush()
                    return json.loads(proc.stdout.readline())["result"]["structuredContent"]
                try:
                    d = call("draft", manual=self.manual)["descriptor"]
                    ref = call("validate", descriptor=d)["protocolRef"]
                    args = dict(unit=1, protocolRef=ref)
                    self.assertFalse(call("decode", framesRef="other", **args)["ok"])
                    r = call("decode", framesRef="selected", **args)
                    if not opts:
                        self.assertEqual(r["error"]["code"], "permission_denied")
                        continue
                    self.assertEqual("rows" in r, "--allow-details" in opts)
                    self.assertFalse(call("summary", resultRef="other")["ok"])
                    s = call("summary", resultRef=r["resultRef"])
                    self.assertEqual(s["summary"]["rh"]["valid"], 3)
                    e = call("evidence", resultRef=r["resultRef"], field="rh", line=3)
                    self.assertEqual(e["ok"], "--allow-evidence" in opts)
                    if e["ok"]:
                        self.assertEqual(e["field"]["page"], 2)
                        self.assertEqual(e["sample"]["quality"], "range")
                    d["map"]["fields"][0]["type"]="u16"
                    self.assertEqual(call("validate",descriptor=d)["error"]["code"],"revision_conflict")
                    d["revision"]=2
                    other=call("validate",descriptor=d)["protocolRef"]
                    self.assertEqual(call("compare",beforeRef=ref,afterRef=other,unit=1,
                                          framesRef="selected")["changedRows"],4)
                finally:
                    proc.stdin.close()
