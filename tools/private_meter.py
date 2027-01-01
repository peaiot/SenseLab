"""Offline, declarative fixed-frame adapter. No executable expressions."""
import json
import math
import re
import struct
from functools import reduce
from operator import xor

if __package__:
    from . import meter as m
else:
    import meter as m

lab = m.lab
require = lab.require


def unique(pairs):
    require(len(dict(pairs)) == len(pairs), "duplicate_key")
    return dict(pairs)


def validate(d):
    require(
        set(d) == {"schema", "length", "prefix", "checksum", "fields"} and d["schema"] == "senselab.fixed/1",
        "adapter_schema",
    )
    n = d["length"]
    require(type(n) is int and 4 <= n <= 256, "frame_length")
    prefix = bytes.fromhex(d["prefix"])
    checksum = d["checksum"]
    require(prefix and checksum in ("sum8", "xor8", "modbus-crc16-le"), "frame_format")
    reserved = set(range(len(prefix)))
    require(isinstance(d["fields"], list) and 1 <= len(d["fields"]) <= 16, "field_count")
    names = set()
    for f in d["fields"]:
        require(set(f) == {"id", "offset", "type", "order", "scale", "bias", "unit"}, "field_keys")
        require(re.fullmatch("[a-z][a-z0-9_]{0,30}", f["id"]) and f["id"] not in names, "field_id")
        names.add(f["id"])
        require(re.fullmatch(r"[\w%°³/.-]{1,16}", f["unit"]), "field_unit")
        require(
            f["type"] in m.TYPES
            and all(type(f[k]) in (int, float) and math.isfinite(f[k]) for k in ("scale", "bias"))
            and f["scale"] != 0,
            "field_type",
        )
        size = struct.calcsize(">" + m.TYPES[f["type"]])
        start = f["offset"]
        require(
            type(start) is int
            and start >= 0
            and start + size <= n - (2 if checksum == "modbus-crc16-le" else 1)
            and f["order"] in m.ORDERS[size // 2],
            "field_bounds",
        )
        span = set(range(start, start + size))
        require(not reserved.intersection(span), "overlap")
        reserved.update(span)


def quality(d, data):
    if len(data) != d["length"]:
        return "length"
    if not data.startswith(bytes.fromhex(d["prefix"])):
        return "prefix"
    check = d["checksum"]
    if check == "modbus-crc16-le":
        return "good" if lab.crc_ok(data) else "crc"
    expected = sum(data[:-1]) % 256 if check == "sum8" else reduce(xor, data[:-1])
    return "good" if data[-1] == expected else "checksum"


def decode(field, data, q):
    if q != "good":
        return dict(value=None, quality=q)
    raw = bytes(data[field["offset"] + ord(c) - 65] for c in field["order"])
    value = struct.unpack(">" + m.TYPES[field["type"]], raw)[0] * field["scale"] + field["bias"]
    if not math.isfinite(value):
        return dict(value=None, quality="nonfinite")
    return dict(value=value, quality="good")


def infer(d, source, tolerance):
    require(len(d["fields"]) == 1 and math.isfinite(tolerance) and tolerance >= 0, "single_field_required")
    f = d["fields"][0]
    rows = m.table(source)
    require(2 <= len(rows) <= 64 and f["bias"] == 0, "reference_count_or_bias")
    samples = []
    for row in rows:
        require(set(row) == {"rx", "value"}, "private_sample_columns")
        frame = bytes.fromhex(row["rx"])
        require(quality(d, frame) == "good", "bad_reference_frame")
        start = f["offset"]
        samples.append((frame[start : start + len(f["order"])], m.number(row["value"])))
    require(all(len(set(col)) >= 2 for col in zip(*samples)), "need_distinct_samples")
    fit = m.fit_values(samples, len(f["order"]) // 2, tolerance)
    fit["original"] = {k: f[k] for k in ("type", "order", "scale")}
    return fit, [r["rx"] for r in rows]


def review(args, report):
    require(args.share_rules_and_summary, "model_permission")
    flags = ["--meter", "--private", args.private]
    if args.samples:
        flags.extend(["--samples", args.samples, "--tolerance", str(args.tolerance)])
    else:
        flags.extend(["--frames", args.frames])
    model = lab.Model(args.model)
    with lab.session(args.cli, *flags) as client:
        for key in ("diagnose", "summary"):
            expected = (
                report["summary"]
                if key == "summary"
                else {k: report[k] for k in ("fit", "corrected") if k in report}
            )
            got = model.invoke(
                client,
                "senselab_meter_" + key,
                "调用一次工具，参数为 {}。只核对统计和候选，不要猜测。",
                lab.exact({}),
                lambda x: x["data"],
            )
            require(lab.same(got, expected), "changed_report")
        action = "inspect" if any(s["invalidLines"] for s in report["summary"].values()) else "accept"
        expected = dict(action=action, changed=report["corrected"])
        prompt = "仅返回 JSON，键 action 在有无效行时为 inspect，否则为 accept；键 changed 为 corrected 的布尔值。"
        if args.samples:
            prompt += "加上 patch 对象，仅包含 original 与唯一候选之间需要修改的键和对应的新值。"
            fit = report["fit"]
            expected["patch"] = {k: v for k, v in fit["candidates"][0].items() if fit["original"][k] != v}
        answer = model.ask(prompt)
        require(lab.same(answer, expected), "diagnosis_mismatch")
        return dict(calls=model.calls, **answer)


def run(args):
    require(
        not any([args.manual, args.port, args.confirm_read, args.framing, args.label])
        and args.register is None
        and args.unit is None
        and args.baud is None,
        "private_offline_only",
    )
    d = json.loads(m.read_text(args.private), object_pairs_hook=unique)
    validate(d)
    report = dict(corrected=False)
    if args.samples:
        fit, lines = infer(d, m.read_text(args.samples), args.tolerance)
        report["fit"] = fit
        if fit["decision"] != "unique":
            return report
        f = d["fields"][0]
        change = fit["candidates"][0]
        report["corrected"] = any(f[k] != v for k, v in change.items())
        f.update(change)
        validate(d)
    else:
        require(args.frames, "private_frames_required")
        lines = m.read_text(args.frames).splitlines()
    require(1 <= len(lines) <= 256, "frame_count")
    rows = []
    for i, line in enumerate(lines, 1):
        try:
            data = bytes.fromhex(line)
            q = quality(d, data)
        except ValueError:
            data, q = b"", "hex"
        rows.append(dict(line=i, fields={f["id"]: decode(f, data, q) for f in d["fields"]}))
    summary = {}
    for f in d["fields"]:
        name = f["id"]
        values = [r["fields"][name]["value"] for r in rows]
        good = [v for v in values if v is not None]
        summary[name] = dict(
            valid=len(good),
            unit=f["unit"],
            mean=math.fsum(v / len(good) for v in good) if good else None,
            invalidLines=[i for i, v in enumerate(values, 1) if v is None],
        )
    report.update(descriptor=d, rows=rows, summary=summary)
    if args.model:
        report["ai"] = review(args, report)
    return report
