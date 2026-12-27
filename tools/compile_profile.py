#!/usr/bin/env python3
"""编译知识库源（knowledge/sources/*.yaml）为只读 .slkb 索引与紧凑二进制设备包（.slpkg）。

仅使用 Python 标准库 + simulator.yaml_loader；输出 SLPK v1 格式与 common/src/pkg_format.c 逐字节对齐。
编译前执行模式检查与正反例测试向量回归，任何一项失败返回非零。
"""
from __future__ import annotations

import argparse
import hashlib
import json
import struct
import sys
from pathlib import Path
from typing import Any

ROOT = Path(__file__).resolve().parent.parent
if str(ROOT) not in sys.path:
    sys.path.insert(0, str(ROOT))

from simulator.modbus_slave import check_crc  # noqa: E402
from simulator.yaml_loader import load_yaml_file  # noqa: E402

SLPK_MAGIC = b"SLPK"
SLPK_SCHEMA_V1 = 1
SLPK_MIN_RUNTIME_MAJOR = 1
CODEC_IDS = {"modbus_rtu_v1": 1}

TYPE_MAP = {
    "i16": (0, 1),
    "u16": (1, 1),
    "i32": (2, 2),
    "u32": (3, 2),
    "f32": (4, 2),
}


def _fixed_bytes(text: str, size: int) -> bytes:
    raw = text.encode("utf-8")
    if len(raw) >= size:
        raise ValueError(f"字段超长（上限 {size - 1} 字节）: {text!r}")
    return raw + b"\x00" * (size - len(raw))


def _parse_type(type_name: str) -> tuple[int, int, int, int]:
    """返回 (type_id, byte_order, word_order, reg_width)。"""
    if len(type_name) < 5 or type_name[:3] not in TYPE_MAP:
        raise ValueError(f"不支持的字段类型: {type_name!r}")
    tid, width = TYPE_MAP[type_name[:3]]
    rest = type_name[3:]
    if rest.startswith("be"):
        bo = 0
    elif rest.startswith("le"):
        bo = 1
    else:
        raise ValueError(f"缺少字节序声明: {type_name!r}")
    rest = rest[2:]
    if rest == "":
        wo = 0
    elif rest == "_ws":
        if width < 2:
            raise ValueError(f"单寄存器类型不得带 _ws: {type_name!r}")
        wo = 1
    else:
        raise ValueError(f"非法类型后缀: {type_name!r}")
    return tid, bo, wo, width


def _decode_regs(regs: list[int], field: dict[str, Any]) -> float:
    tid, bo, wo, width = _parse_type(str(field["type"]))
    off = int(field["offset"])
    if off + width > len(regs):
        raise ValueError(f"字段 {field['id']} offset 越界")

    def r_at(idx: int) -> int:
        r = regs[idx] & 0xFFFF
        return ((r & 0xFF) << 8) | (r >> 8) if bo == 1 else r

    if width == 1:
        r = r_at(off)
        raw_val = float(r - 0x10000 if (tid == 0 and r >= 0x8000) else r)
    else:
        a, b = r_at(off), r_at(off + 1)
        u32 = ((a << 16) | b) if wo == 0 else ((b << 16) | a)
        if tid == 2:
            raw_val = float(u32 - 0x100000000 if u32 >= 0x80000000 else u32)
        elif tid == 3:
            raw_val = float(u32)
        else:
            raw_val = float(struct.unpack(">f", struct.pack(">I", u32))[0])
    snum, sden = field.get("scale", [1, 1])
    if int(sden) == 0:
        raise ValueError(f"字段 {field['id']} scale 分母不能为 0")
    return raw_val * float(snum) / float(sden) + float(field.get("bias", 0.0))


def verify_source_vectors(doc: dict[str, Any]) -> None:
    """用独立解析回归校验知识库源条目的全部正反例向量（§8.1 / §8.3）。"""
    read = doc["read"]
    unit, fc, count = int(read["unit"]), int(read["fc"]), int(read["count"])
    fields_by_id = {f["id"]: f for f in doc["fields"]}

    for vec in doc.get("vectors", []):
        raw = bytes.fromhex(vec["hex"])
        direction = vec["dir"]
        if direction == "request":
            if not check_crc(raw) or len(raw) != 8 or raw[0] != unit or raw[1] != fc:
                raise ValueError(f"{doc['profile']}:{vec['id']} 请求向量校验失败")
            continue

        expect = vec.get("expect", {})
        want_res = expect.get("result", "ok")
        crc_ok = check_crc(raw)
        if want_res == "crc_error":
            if crc_ok:
                raise ValueError(f"{doc['profile']}:{vec['id']} 预期 CRC 错，实际通过")
            continue
        if not crc_ok:
            raise ValueError(f"{doc['profile']}:{vec['id']} 预期合法帧，但 CRC 失败")
        if raw[0] != unit or raw[1] != fc or raw[2] != count * 2:
            raise ValueError(f"{doc['profile']}:{vec['id']} 应答头与读块不匹配")
        regs = [(raw[3 + 2 * i] << 8) | raw[4 + 2 * i] for i in range(count)]
        for fid, want_val in expect.items():
            if fid == "result":
                continue
            got = _decode_regs(regs, fields_by_id[fid])
            if abs(got - float(want_val)) > 1e-6:
                raise ValueError(f"{doc['profile']}:{vec['id']}.{fid}: 期望 {want_val}，实际 {got}")


def compile_slpkg(doc: dict[str, Any], kb_digest_bytes: bytes) -> bytes:
    """将已核验设备描述编码为 SLPK v1 紧凑二进制包（与 common/src/pkg_format.c 严格对齐）。"""
    codec_name = str(doc.get("codec", "modbus_rtu_v1"))
    if codec_name not in CODEC_IDS:
        raise ValueError(f"不支持的编解码器依赖: {codec_name!r}")
    codec_id = CODEC_IDS[codec_name]

    serial = doc["serial"]
    fmt = str(serial["format"])
    if len(fmt) != 3:
        raise ValueError(f"非法串口格式: {fmt!r}")
    data_bits, parity, stop_bits = int(fmt[0]), ord(fmt[1]), int(fmt[2])

    read = doc["read"]
    fields = doc["fields"]
    if not (1 <= len(fields) <= 4):
        raise ValueError("字段数须在 1..4 之间")

    payload = bytearray(
        struct.pack(
            "<IBBBBBBHHBB",
            int(serial["baud"]),
            data_bits,
            parity,
            stop_bits,
            0,
            int(read["unit"]),
            int(read["fc"]),
            int(read["address"]),
            int(read["count"]),
            len(fields),
            0,
        )
    )

    for f in fields:
        tid, bo, wo, width = _parse_type(str(f["type"]))
        off = int(f["offset"])
        if off + width > int(read["count"]):
            raise ValueError(f"字段 {f['id']} 超出读块范围")
        snum, sden = f.get("scale", [1, 1])
        if int(sden) == 0:
            raise ValueError(f"字段 {f['id']} scale 分母不能为 0")
        rng = f.get("range")
        has_rng = 1 if rng is not None else 0
        rmin = float(rng[0]) if rng is not None else 0.0
        rmax = float(rng[1]) if rng is not None else 0.0
        payload.extend(_fixed_bytes(str(f["id"]), 32))
        payload.extend(_fixed_bytes(str(f.get("unit", "")), 16))
        payload.extend(
            struct.pack(
                "<BBBBHHii3d",
                tid,
                bo,
                wo,
                has_rng,
                off,
                0,
                int(snum),
                int(sden),
                float(f.get("bias", 0.0)),
                rmin,
                rmax,
            )
        )

    payload_sha = hashlib.sha256(payload).digest()
    header = bytearray()
    header.extend(SLPK_MAGIC)
    header.extend(
        struct.pack(
            "<HHII",
            SLPK_SCHEMA_V1,
            SLPK_MIN_RUNTIME_MAJOR,
            int(doc.get("revision", 1)),
            codec_id,
        )
    )
    header.extend(_fixed_bytes(str(doc["profile"]), 32))
    header.extend(_fixed_bytes(str(doc.get("model", "")), 32))
    header.extend(kb_digest_bytes)
    header.extend(payload_sha)
    header.extend(struct.pack("<I", len(payload)))
    assert len(header) == 148
    return bytes(header) + bytes(payload)


def compile_all(sources_dir: Path, out_dir: Path) -> dict[str, Any]:
    out_dir.mkdir(parents=True, exist_ok=True)
    source_paths = sorted(sources_dir.glob("*.yaml"))
    if not source_paths:
        raise ValueError(f"未找到知识库源条目: {sources_dir}")

    entries = []
    canonical_for_kb = []
    for p in source_paths:
        doc = load_yaml_file(p)
        if doc.get("schema") != "senselab.kb.source.v1":
            raise ValueError(f"{p.name}: 未知 schema {doc.get('schema')!r}")
        verify_source_vectors(doc)
        entries.append(doc)
        canonical_for_kb.append(doc)

    canonical_bytes = json.dumps(canonical_for_kb, sort_keys=True, ensure_ascii=False).encode("utf-8")
    kb_digest_bytes = hashlib.sha256(canonical_bytes).digest()
    kb_digest_hex = kb_digest_bytes.hex()

    slkb = {
        "schema": "senselab.slkb.v1",
        "kb_id": entries[0].get("kb_id", "senselab.base"),
        "content_version": entries[0].get("content_version", "0.7.0-dev"),
        "content_digest": f"sha256:{kb_digest_hex}",
        "packages": [],
    }

    for doc in entries:
        blob = compile_slpkg(doc, kb_digest_bytes)
        pkg_hash = hashlib.sha256(blob).hexdigest()
        pkg_path = out_dir / f"{doc['profile']}.slpkg"
        pkg_path.write_bytes(blob)

        manifest = {
            "package_id": doc["profile"],
            "model": doc["model"],
            "revision": int(doc.get("revision", 1)),
            "schema_version": SLPK_SCHEMA_V1,
            "min_runtime_major": SLPK_MIN_RUNTIME_MAJOR,
            "codec": doc.get("codec", "modbus_rtu_v1"),
            "kb_digest": f"sha256:{kb_digest_hex}",
            "bytes": len(blob),
            "pkg_digest": f"sha256:{pkg_hash}",
            "verification": doc.get("verification", "fixture"),
        }
        (out_dir / f"{doc['profile']}.manifest.json").write_text(
            json.dumps(manifest, indent=2, ensure_ascii=False) + "\n", encoding="utf-8"
        )
        slkb["packages"].append(manifest)

    (out_dir / "senselab.base.slkb.json").write_text(
        json.dumps(slkb, indent=2, ensure_ascii=False) + "\n", encoding="utf-8"
    )
    return slkb


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description="编译 SenseLab 知识库与 .slpkg 设备协议包")
    parser.add_argument(
        "--sources",
        default=str(ROOT / "knowledge/sources"),
        help="知识库源 YAML 目录",
    )
    parser.add_argument(
        "--out",
        default=str(ROOT / "build/packages"),
        help="输出目录（默认 build/packages）",
    )
    args = parser.parse_args(argv)
    slkb = compile_all(Path(args.sources), Path(args.out))
    print(
        f"compiled {len(slkb['packages'])} package(s), kb_digest={slkb['content_digest'][:23]}..."
    )
    return 0


if __name__ == "__main__":
    sys.exit(main())
