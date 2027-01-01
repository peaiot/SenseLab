"""Extract typed register rows from text PDFs. Never execute document code."""
import csv
import io
import json
from pathlib import Path
import re
import subprocess
import sys

if __package__:
    from . import mcp_lab as lab
else:
    import mcp_lab as lab

# Isolate parsing, cap input, CPU, decompressed page count and returned text.
EXTRACT = """
import sys, io, json, resource, logging
resource.setrlimit(resource.RLIMIT_CPU,(12,13))
logging.disable(logging.CRITICAL)
try:
    from pypdf import PdfReader
except ImportError:
    sys.exit(3)
r=PdfReader(io.BytesIO(sys.stdin.buffer.read()))
if r.is_encrypted or not 1<=len(r.pages)<=120: sys.exit(4)
budget=2_000_000
for page in r.pages:
    text=page.extract_text(extraction_mode="layout")
    budget-=len(text)
    if budget<0: sys.exit(4)
    print(json.dumps(text))
"""
UNITS = {"Volts": "V", "Amps": "A", "Watts": "W", "Hz": "Hz", "kWh": "kWh", "None": "无"}


def pages(path):
    with Path(path).open("rb") as f:
        data = f.read(16 * 1024 * 1024 + 1)
    lab.require(data.startswith(b"%PDF-") and len(data) <= 16 * 1024 * 1024, "invalid_pdf_size_or_header")
    result = subprocess.run(
        [sys.executable, "-I", "-c", EXTRACT],
        input=data,
        stdout=subprocess.PIPE,
        stderr=subprocess.DEVNULL,
        env=lab.child_env(),
        timeout=20,
    )
    lab.require(result.returncode != 3, "install_pypdf_in_python_environment")
    lab.require(result.returncode == 0, "pdf_unreadable_or_limit")
    return [json.loads(line) for line in result.stdout.splitlines()]


def extract(path, register=None, inventory=False):
    texts = pages(path)
    lab.require(any(t.strip() for t in texts), "pdf_needs_ocr")
    sdm = "SDM120-Modbus RTU Protocol" in texts[0] and "V2.4" in texts[0]
    tables = []
    rows = []
    for page, text in enumerate(texts, 1):
        lines = [s.strip() for s in text.splitlines() if s.strip()]
        if sdm:
            for line in lines:
                match = re.fullmatch(r"(3\d{4})\s+([A-Za-z ]+?)\s+4\s+(\w+)\s+Float\s+(\w\w)\s+(\w\w)", line)
                if not match:
                    continue
                reg, name, unit, hi, lo = match.groups()
                if unit not in UNITS or register is not None and int(reg) != register:
                    continue
                lab.require(int(reg) - 30001 == int(hi + lo, 16), "pdf_address_conflict")
                rows.append(["_".join(name.lower().split()), reg, "f32", "ABCD", 1, 0, UNITS[unit], page])
            continue
        # A table must carry explicit types, order and scale. No guessing from prose.
        header = None
        for line in lines:
            cols = re.split(r"\s*\|\s*|\s*,\s*|\s+", line.strip("|"))
            if cols[0].lower() in ("id", "field", "字段", "标识") and any(
                x.lower() in ("scale", "multiplier", "倍率") for x in cols
            ):
                header = cols
                tables.append([header + ["page"]])
            elif header and len(cols) == len(header) and not cols[0].startswith("-"):
                tables[-1].append(cols + [page])
            else:
                header = None
    if sdm:
        lab.require(rows, "register_not_found")
        lab.require(len(rows) <= 125 and len({r[1] for r in rows}) == len(rows), "pdf_duplicate_or_limit")
        if inventory:
            return {"catalog": [dict(id=r[0], register=int(r[1]), unit=r[6], page=r[7]) for r in rows]}
        lab.require(len(rows) == 1, "select_pdf_register")
        tables = [[["id", "register", "type", "order", "scale", "bias", "unit", "page"], *rows]]
    else:
        lab.require(register is None, "register_selector_requires_sdm120")
    lab.require(len(tables) == 1 and len(tables[0]) > 1, "pdf_table_missing_or_multiple")
    output = io.StringIO()
    csv.writer(output).writerows(tables[0])
    return output.getvalue()
