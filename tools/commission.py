"""Preview or run a bounded sampling trial on the fixed temperature/humidity firmware."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import struct
import subprocess
import sys
import tempfile
import time

if __package__:
    from . import meter
else:
    import meter

lab = meter.lab
require = lab.require
FIELDS = "task_id unit fc address period_ms timeout_ms window_slots min_valid".split()


def params(status):
    return [{k: row[k] for k in FIELDS} for row in status["tasks"]]


def digest(plan):
    payload = b"TH1" + b"".join(struct.pack("<BBBHHHBB", *(t[k] for k in FIELDS)) for t in plan["tasks"])
    return hashlib.sha256(struct.pack("<II", plan["revision"], len(payload)) + payload).hexdigest()


def session(h):
    return f'{h["bridge_id"]}:{h["boot_id"]}:{h["active_revision"]}:{h["op_seq_hwm"]}'


class Device:
    def __init__(self, args):
        require(args.usb.startswith("/dev/"), "usb_required")
        self.cmd = [args.cli, "--target", "usb://" + args.usb]

    def call(self, *args, guard=None):
        env = lab.child_env()
        if guard:
            require(
                args[:2] == ("task", "checked") and os.getenv("SL_DEPLOY_KEY_FILE"), "missing_authorization"
            )
            env.update(SL_EXPECT_SESSION=session(guard), SL_DEPLOY_KEY_FILE=os.environ["SL_DEPLOY_KEY_FILE"])
        else:
            require(args in (("hello",), ("task", "status")), "unguarded_write")
        r = subprocess.run(
            [*self.cmd, *args], env=env, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, timeout=12
        )
        require(r.returncode == 0, "device_failed_" + args[-1 if not guard else 2])
        reply = json.loads(r.stdout)
        require(reply["status"] == "OK", "device_rejected")
        return reply["body"]

    def snapshot(self):
        h = self.call("hello")
        s = self.call("task", "status")
        require(
            session(h) == session(self.call("hello")) and h["active_revision"] == s["active_revision"],
            "unstable_session",
        )
        return h, s


def preview(args, h, s):
    require(not s["fault"] and not s["deactivated"] and s["active_revision"] > 0, "inactive")
    require(not s["candidate_revision"] and not s["candidate_digest"], "existing_candidate")
    manual = meter.parse_manual(meter.read_text(args.manual), "demo.th")
    for field in manual["fields"]:
        field.pop("page", None)
    require(lab.same(manual, lab.reviewed_manual()), "unsupported_firmware_map")
    tasks = params(s)
    require(1 <= len(tasks) <= 2 and len({t["task_id"] for t in tasks}) == len(tasks), "task_group")
    selected = next((t for t in tasks if t["task_id"] == args.task), None)
    require(
        selected
        and (selected["unit"], selected["fc"], selected["address"])
        == (args.unit, manual["function"], manual["address"]),
        "wrong_task",
    )
    require(250 <= args.period_ms <= 60000 and args.period_ms != selected["period_ms"], "invalid_period")
    selected["period_ms"] = args.period_ms
    require(
        sum(2 * t["timeout_ms"] + 20 for t in tasks) * 5 <= min(t["period_ms"] for t in tasks) * 4, "budget"
    )
    plan = dict(revision=max(s["active_revision"], s["rollback_revision"]) + 1, tasks=tasks)
    report = dict(
        mode="trial_and_restore",
        before=params(s),
        active=s["active_revision"],
        rollback=s["rollback_revision"],
        plan=plan,
        digest=digest(plan),
    )
    binding = [session(h), h["firmware_version"], manual, report]
    report["approval"] = hashlib.sha256(lab.encode(binding).encode()).hexdigest()
    return report


def check(dev, guard, tasks):
    # Retry read failures only. A changed session must stop immediately.
    for attempt in range(3):
        try:
            h, s = dev.snapshot()
            break
        except (lab.Rejected, OSError, subprocess.TimeoutExpired) as error:
            if attempt == 2 or str(error) == "unstable_session":
                raise
            time.sleep(0.25)
    require(session(h) == session(guard) and params(s) == tasks, "unexpected_device_state")
    return s


def observe(dev, guard, tasks):
    deadline = time.monotonic() + 5 + 3 * max(t["period_ms"] for t in tasks) / 1000
    first = check(dev, guard, tasks)
    while time.monotonic() < deadline:
        time.sleep(1)
        s = check(dev, guard, tasks)
        require(not s["fault"] and not s["deactivated"], "sampling_fault")
        if all(
            a["run_id"] == b["run_id"] and b["valid_replies"] > a["valid_replies"]
            for a, b in zip(first["tasks"], s["tasks"])
        ):
            return [b["valid_replies"] - a["valid_replies"] for a, b in zip(first["tasks"], s["tasks"])]
    raise lab.Rejected("no_fresh_replies")


def trial(dev, h, report, approval):
    require(approval == report["approval"], "stale_approval")
    plan = report["plan"]
    rev = plan["revision"]
    seq = h["op_seq_hwm"]
    staged = dict(h, op_seq_hwm=seq + 1)
    active = dict(h, op_seq_hwm=seq + 2, active_revision=rev)
    restored = dict(h, op_seq_hwm=seq + 3)
    with tempfile.TemporaryDirectory() as directory:
        path = Path(directory) / "plan.json"
        path.write_text(lab.encode(plan))
        result = dev.call("task", "checked", "stage", str(path), guard=h)
    s = check(dev, staged, report["before"])
    require(
        result["candidate_digest"] == s["candidate_digest"] == report["digest"]
        and s["candidate_revision"] == rev,
        "candidate_mismatch",
    )
    try:
        dev.call("task", "checked", "activate", str(report["active"]), report["digest"], guard=staged)
        report["trial_valid"] = observe(dev, active, plan["tasks"])
    finally:
        # Never roll back an intervening operator's change, even after a timeout.
        s = check(dev, active, plan["tasks"])
        require(s["rollback_revision"] == report["active"], "rollback_target_changed")
        dev.call("task", "checked", "rollback", str(rev), guard=active)
        report["restored_valid"] = observe(dev, restored, report["before"])
        report["restored_revision"] = report["active"]
        print("original_tasks_verified", file=sys.stderr)
    return report


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--cli", default="senselab")
    p.add_argument("--usb", required=True)
    p.add_argument("--manual", required=True)
    p.add_argument("--unit", type=int, required=True)
    p.add_argument("--task", type=int, required=True)
    p.add_argument("--period-ms", type=int, required=True)
    p.add_argument("--approve")
    args = p.parse_args()
    dev = Device(args)
    h, s = dev.snapshot()
    report = preview(args, h, s)
    if args.approve is not None:
        trial(dev, h, report, args.approve)
    print(lab.encode(report))


if __name__ == "__main__":
    try:
        main()
    except lab.Rejected as e:
        sys.exit(str(e))
    except (OSError, ValueError, KeyError, TypeError, struct.error, subprocess.SubprocessError):
        sys.exit("invalid_input_or_transport_check_device_state")
