"""YAML 加载器：优先使用 PyYAML；无第三方依赖环境退回严格子集解析器。"""
from __future__ import annotations

import json
import re
from pathlib import Path
from typing import Any


def _strip_comment(line: str) -> str:
    in_sq = False
    in_dq = False
    for i, ch in enumerate(line):
        if ch == "'" and not in_dq:
            in_sq = not in_sq
        elif ch == '"' and not in_sq:
            in_dq = not in_dq
        elif ch == "#" and not in_sq and not in_dq and (i == 0 or line[i - 1].isspace()):
            return line[:i].rstrip()
    return line.rstrip()


def _split_top_level(text: str, sep: str = ",") -> list[str]:
    parts: list[str] = []
    cur: list[str] = []
    depth = 0
    in_sq = False
    in_dq = False
    for ch in text:
        if ch == "'" and not in_dq:
            in_sq = not in_sq
        elif ch == '"' and not in_sq:
            in_dq = not in_dq
        elif not in_sq and not in_dq:
            if ch in "[{":
                depth += 1
            elif ch in "]}":
                depth -= 1
            elif ch == sep and depth == 0:
                parts.append("".join(cur).strip())
                cur = []
                continue
        cur.append(ch)
    tail = "".join(cur).strip()
    if tail:
        parts.append(tail)
    return parts


def _parse_scalar(raw: str) -> Any:
    s = raw.strip()
    if s == "" or s in ("null", "~"):
        return None
    if s == "true":
        return True
    if s == "false":
        return False
    if (s.startswith('"') and s.endswith('"')) or (s.startswith("'") and s.endswith("'")):
        if s.startswith('"'):
            return json.loads(s)
        return s[1:-1]
    if s.startswith("[") and s.endswith("]"):
        inner = s[1:-1].strip()
        return [] if not inner else [_parse_scalar(x) for x in _split_top_level(inner)]
    if s.startswith("{") and s.endswith("}"):
        inner = s[1:-1].strip()
        out: dict[Any, Any] = {}
        if not inner:
            return out
        for item in _split_top_level(inner):
            k, v = _split_kv(item)
            out[_parse_scalar(k)] = _parse_scalar(v)
        return out
    if re.fullmatch(r"-?[0-9]+", s):
        return int(s)
    if re.fullmatch(r"-?[0-9]+\.[0-9]+([eE][+-]?[0-9]+)?", s):
        return float(s)
    return s


def _split_kv(text: str) -> tuple[str, str]:
    in_sq = False
    in_dq = False
    depth = 0
    for i, ch in enumerate(text):
        if ch == "'" and not in_dq:
            in_sq = not in_sq
        elif ch == '"' and not in_sq:
            in_dq = not in_dq
        elif not in_sq and not in_dq:
            if ch in "[{":
                depth += 1
            elif ch in "]}":
                depth -= 1
            elif ch == ":" and depth == 0 and (i + 1 == len(text) or text[i + 1].isspace()):
                return text[:i].strip(), text[i + 1 :].strip()
    raise ValueError(f"无法解析 YAML 键值: {text!r}")


def _parse_block(lines: list[tuple[int, str]], idx: int, base_indent: int) -> tuple[Any, int]:
    if idx >= len(lines):
        return None, idx
    indent, first = lines[idx]
    if indent < base_indent:
        return None, idx
    if first.startswith("- ") or first == "-":
        arr: list[Any] = []
        while idx < len(lines) and lines[idx][0] == indent and (
            lines[idx][1].startswith("- ") or lines[idx][1] == "-"
        ):
            item_text = lines[idx][1][1:].strip()
            idx += 1
            if not item_text:
                if idx < len(lines) and lines[idx][0] > indent:
                    val, idx = _parse_block(lines, idx, lines[idx][0])
                else:
                    val = None
                arr.append(val)
            elif ":" in item_text and not item_text.startswith(("{", "[", '"', "'")):
                k, v = _split_kv(item_text)
                obj: dict[Any, Any] = {}
                if v == "":
                    if idx < len(lines) and lines[idx][0] > indent:
                        val, idx = _parse_block(lines, idx, lines[idx][0])
                    else:
                        val = None
                    obj[_parse_scalar(k)] = val
                else:
                    obj[_parse_scalar(k)] = _parse_scalar(v)
                if idx < len(lines) and lines[idx][0] > indent:
                    extra, idx = _parse_block(lines, idx, lines[idx][0])
                    if not isinstance(extra, dict):
                        raise ValueError("列表项后续块应为映射")
                    obj.update(extra)
                arr.append(obj)
            else:
                arr.append(_parse_scalar(item_text))
        return arr, idx

    mapping: dict[Any, Any] = {}
    while idx < len(lines) and lines[idx][0] == indent:
        text = lines[idx][1]
        if text.startswith("- ") or text == "-":
            break
        k, v = _split_kv(text)
        idx += 1
        if v == "":
            if idx < len(lines) and lines[idx][0] > indent:
                val, idx = _parse_block(lines, idx, lines[idx][0])
            else:
                val = None
            mapping[_parse_scalar(k)] = val
        else:
            mapping[_parse_scalar(k)] = _parse_scalar(v)
    return mapping, idx


def load_yaml_text(text: str) -> Any:
    try:
        import yaml  # type: ignore

        return yaml.safe_load(text)
    except ImportError:
        pass
    cleaned: list[tuple[int, str]] = []
    for raw in text.splitlines():
        stripped = _strip_comment(raw)
        if not stripped.strip():
            continue
        indent = len(stripped) - len(stripped.lstrip(" "))
        cleaned.append((indent, stripped.lstrip(" ")))
    if not cleaned:
        return None
    obj, end_idx = _parse_block(cleaned, 0, cleaned[0][0])
    if end_idx != len(cleaned):
        raise ValueError(f"YAML 解析未消费完，停在项 {end_idx}")
    return obj


def load_yaml_file(path: Path) -> Any:
    return load_yaml_text(path.read_text(encoding="utf-8"))
