"""Offline checks: no external service, API credentials, serial port or live device required."""
import copy
import json
import os
import unittest
from unittest.mock import patch

from tools import mcp_lab as lab

CLI = "clients/cli/target/release/senselab"


def record(position, task, slot):
    return dict(
        position=str(position),
        task_id=task,
        run_id=1,
        slot=slot,
        status="ok",
        truncated=False,
        tx="01040000000271cb",
        rx_len=9,
        rx="010404ff9c0229cb00",
        registers=[65436, 553],
    )


class TraceTests(unittest.TestCase):
    def setUp(self):
        self.page = dict(
            boot_id="9",
            after="2",
            next_after="6",
            records=[record(3, 1, 8), record(4, 1, 9), record(5, 2, 5), record(6, 1, 10)],
        )

    def read(self):
        return lab.extract(self.page, "9", 3, 1, 2)

    def test_only_fresh_and_selected(self):
        self.page["records"][0]["rx"] = "stale"
        self.page["records"][2]["tx"] = "other"
        self.assertEqual(self.read(), ["010404ff9c0229cb00"] * 2)

    def test_missing_preserves_position(self):
        self.page["records"][-1].update(status="timeout", rx="", registers=[], rx_len=0)
        result, quality = lab.reference(self.read())
        self.assertEqual(quality, ["good", "missing"])
        self.assertEqual(result["temp"], dict(valid=1, mean=-10, invalidLines=[2]))

    def test_reject_untrustworthy_capture(self):
        for update in (
            dict(position="8"),
            dict(run_id=2),
            dict(slot=12),
            dict(truncated=True),
            dict(tx="0104000100020000"),
            dict(registers=[0, 0]),
            dict(rx_len=8),
            dict(rx="010404ff9c0229cb01"),
            dict(status="timeout"),
        ):
            with self.subTest(change=update):
                old = copy.deepcopy(self.page)
                self.page["records"][-1].update(update)
                with self.assertRaises(lab.Rejected):
                    self.read()
                self.page = old
        for boot, after in (("8", 3), ("9", 1), ("9", 8)):
            with self.assertRaises(lab.Rejected):
                lab.extract(self.page, boot, after, 1, 2)

    def test_independent_vectors(self):
        stats, q = lab.reference((lab.FIXTURES / "cold.hex").read_text().splitlines())
        self.assertEqual(q, ["good", "good", "range", "good", "crc"])
        self.assertEqual(stats["temp"], dict(valid=4, mean=-9.3, invalidLines=[5]))
        self.assertEqual(stats["rh"], dict(valid=3, mean=55.9, invalidLines=[3, 5]))
        self.assertEqual(lab.reference(["-", "018402C2C1"])[0]["rh"]["mean"], None)
        with self.assertRaises(lab.Rejected):
            lab.verify_stats({"temp": {"mean": 0}}, {"temp": {"mean": None}})


class HostTests(unittest.TestCase):
    def test_argument_guard(self):
        guard = lab.exact({"unit": 1, "framesRef": "selected"})
        for args in (
            {"unit": True, "framesRef": "selected"},
            {"unit": 1, "framesRef": "/private"},
            {"unit": 1, "framesRef": "selected", "path": "other"},
        ):
            with self.assertRaises(lab.Rejected):
                guard(args)

    def test_no_credential_forwarding(self):
        with patch.dict(os.environ, ANTHROPIC_AUTH_TOKEN="unused"):
            self.assertNotIn("ANTHROPIC_AUTH_TOKEN", lab.child_env())
        with patch.dict(os.environ, ANTHROPIC_BASE_URL="http://example.invalid"):
            with self.assertRaises(lab.Rejected):
                lab.Model("unused")
        with self.assertRaises(lab.Rejected):
            lab.NoRedirect().redirect_request()

    def test_real_mcp_with_scripted_inputs(self):
        # A deterministic test of host orchestration, not proof of a model call.
        model = lab.Model.__new__(lab.Model)
        model.messages = []
        model.calls = []

        def answer(prompt, tool=None):
            if tool is None:
                return dict(
                    temp=dict(valid=4, mean=-9.3),
                    rh=dict(valid=3, mean=55.9),
                    changedRows=4,
                    signedness="negative_as_unsigned",
                    rhIssue="range",
                    action="inspect",
                    conclusion="unequal",
                )
            outputs = [json.loads(m["content"][0]["content"]) for m in model.messages]
            args = {"query": "read:"}
            if len(outputs) == 1:
                args = {"query": "scale:"}
            elif len(outputs) == 2:
                args = {"manual": lab.reviewed_manual()}
            elif len(outputs) in (3, 7):
                d = outputs[2]
                if len(outputs) == 7:
                    d["revision"] = 2
                    d["map"]["fields"][0]["type"] = "u16"
                args = {"descriptor": d}
            elif len(outputs) == 4:
                args = dict(unit=1, framesRef="selected", **outputs[3])
            elif len(outputs) == 5:
                args = outputs[4]
            elif len(outputs) == 6:
                args = dict(line=3, field="rh", **outputs[4])
            elif len(outputs) == 8:
                args = dict(
                    beforeRef=outputs[3]["protocolRef"],
                    afterRef=outputs[7]["protocolRef"],
                    unit=1,
                    framesRef="selected",
                )
            return {"id": str(len(outputs)), "input": args}

        model.ask = answer
        with lab.session(CLI) as client:
            desc = lab.manual_stage(client, model)
        batch = lab.FIXTURES / "cold.hex"
        with lab.session(CLI, "--frames", str(batch), "--allow-evidence") as client:
            report = lab.analyze(client, model, desc, batch.read_text().splitlines(), True)
        self.assertEqual(len(model.calls), 9)
        self.assertEqual(report["findings"]["changedRows"], 4)
        result = lab.encode(model.messages)
        for marker in ("invalidLines", "FF 9C", "rx_len", str(batch), "boot_id", "task_id"):
            self.assertNotIn(marker, result)

    def test_tool_cannot_switch_to_device(self):
        model = lab.Model.__new__(lab.Model)
        model.messages = []
        model.name = "unused"
        model.headers = {}
        model.url = "https://example.invalid"
        with lab.session(CLI) as client, patch("urllib.request.build_opener") as opener:
            opener.return_value.open.return_value.__enter__.return_value.read.return_value = lab.encode(
                dict(stop_reason="tool_use", content=[dict(type="tool_use", name="senselab_trace_read")])
            )
            with self.assertRaisesRegex(lab.Rejected, "expected_one_tool"):
                model.ask("test", client.tools[lab.KB])
