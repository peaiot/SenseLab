use std::collections::BTreeMap;
use std::path::Path;

use serde_json::{json, Value};

use crate::ffi::{self, DeviceFlags, FieldDef};

const ALL_CAPS: &[&str] = &[
    "job.sample",
    "task.persist",
    "net.wifi",
    "net.subnetra",
    "net.cellular",
    "transport.dtu",
    "maintenance.remote",
];

pub fn capabilities_json(sku: &str, role: &str, flags: DeviceFlags) -> Result<Value, String> {
    let layout = match sku {
        "sl485-std" => "s31-16",
        "sl485-pro" => "s31-32",
        "sl485-lite" => "sim-only",
        _ => return Err(format!("未知板型: {sku}（支持 sl485-std / sl485-pro / sl485-lite）")),
    };
    let mut caps = BTreeMap::new();
    for &cap in ALL_CAPS {
        let d = ffi::check_capability(sku, role, cap, flags, 0);
        if d.status == "INVALID_ARG" {
            return Err(format!("无效角色或能力参数: role={role}, cap={cap}"));
        }
        caps.insert(cap, d);
    }
    Ok(json!({
        "sku": sku,
        "role": role,
        "layout": layout,
        "capabilities": caps,
    }))
}

pub fn describe_method(method: &str) -> Result<Value, String> {
    let desc = match method {
        "hello" => json!({
            "method": "hello",
            "role": "observe",
            "effect": "none",
            "output": ["bridge_id", "boot_id", "sku", "mode", "op_seq_hwm", "active_revision", "monotonic_us"]
        }),
        "system.capabilities" => json!({
            "method": "system.capabilities",
            "role": "observe",
            "effect": "none",
            "output": ["sku", "layout", "capabilities"]
        }),
        "system.describe" => json!({
            "method": "system.describe",
            "role": "observe",
            "effect": "none",
            "input": {"method": "string"},
            "output": ["method", "role", "effect", "input", "output"]
        }),
        "rtu.read" => json!({
            "method": "rtu.read",
            "role": "acquire",
            "effect": "bus_tx",
            "requires": "port_lease",
            "input": {"unit": "1..247", "fc": [3, 4], "address": "u16", "count": "1..8"},
            "output": ["registers", "latency_ms", "quality"]
        }),
        "device.read" => json!({
            "method": "device.read",
            "role": "observe",
            "effect": "none_for_snapshot",
            "input": {"profile": "string", "fields": ["string"], "source": ["snapshot", "bus"]},
            "output": ["source", "age_ms", "fields"]
        }),
        "job.start" => json!({
            "method": "job.start",
            "role": "acquire",
            "effect": "bus_tx",
            "requires": "port_idle",
            "input": {"profile": "string", "period_ms": "u32", "slots": "1..max_slots", "retention": ["full_required", "summary_plus_tail"]},
            "output": ["job_id", "scheduled"]
        }),
        "task.validate" => json!({
            "method": "task.validate",
            "role": "deploy",
            "effect": "none",
            "input": {"task_id": "string", "revision": "u32", "steps": "array"},
            "output": ["status", "sku", "hint"]
        }),
        "task.stage" => json!({
            "method": "task.stage",
            "role": "deploy",
            "effect": "flash_candidate_write",
            "idempotent": true,
            "input": {"revision": "u32", "payload": "bytes"},
            "output": ["digest"]
        }),
        "task.activate" => json!({
            "method": "task.activate",
            "role": "deploy",
            "effect": "flash_commit",
            "idempotent": true,
            "input": {"expected_revision": "u32", "expected_digest": "sha256"},
            "output": ["active_revision", "mode"]
        }),
        "task.rollback" => json!({
            "method": "task.rollback",
            "role": "deploy",
            "effect": "flash_commit",
            "idempotent": true,
            "output": ["active_revision", "mode"]
        }),
        "maintenance.request" => json!({
            "method": "maintenance.request",
            "role": "maintain",
            "effect": "pause_run_lease",
            "idempotent": true,
            "input": {"expected_revision": "u32", "duration_ms": "u32"},
            "output": ["mode", "lease_deadline_us"]
        }),
        _ => return Err(format!("未知方法: {method}")),
    };
    Ok(desc)
}

fn demo_th_fields() -> Vec<FieldDef> {
    vec![
        FieldDef {
            id: "temp".into(),
            type_name: "i16be".into(),
            offset: 0,
            scale_num: 1,
            scale_den: 10,
            bias: 0.0,
            range: None,
        },
        FieldDef {
            id: "rh".into(),
            type_name: "u16be".into(),
            offset: 1,
            scale_num: 1,
            scale_den: 10,
            bias: 0.0,
            range: None,
        },
    ]
}

fn parse_fields(v: &Value) -> Result<Vec<FieldDef>, String> {
    let arr = v
        .as_array()
        .ok_or_else(|| "fields 须为数组".to_string())?;
    let mut out = Vec::with_capacity(arr.len());
    for item in arr {
        let id = item
            .get("id")
            .and_then(Value::as_str)
            .ok_or("field 缺少 id")?
            .to_string();
        let type_name = item
            .get("type")
            .and_then(Value::as_str)
            .ok_or("field 缺少 type")?
            .to_string();
        let offset = item
            .get("offset")
            .and_then(Value::as_u64)
            .ok_or("field 缺少 offset")? as u16;
        let (scale_num, scale_den) = match item.get("scale").and_then(Value::as_array) {
            Some(s) if s.len() == 2 => (
                s[0].as_i64().unwrap_or(1) as i32,
                s[1].as_i64().unwrap_or(1) as i32,
            ),
            _ => (1, 1),
        };
        let bias = item.get("bias").and_then(Value::as_f64).unwrap_or(0.0);
        let range = item
            .get("range")
            .and_then(Value::as_array)
            .and_then(|r| {
                if r.len() == 2 {
                    Some((r[0].as_f64()?, r[1].as_f64()?))
                } else {
                    None
                }
            });
        out.push(FieldDef {
            id,
            type_name,
            offset,
            scale_num,
            scale_den,
            bias,
            range,
        });
    }
    Ok(out)
}

fn status_hint(sku: &str, kind: &str, status: &str) -> &'static str {
    match status {
        "OK" => "校验通过",
        "UNSUPPORTED" if sku == "sl485-lite" && kind == "production" => {
            "sl485-lite 不支持持久化生产任务；可改用有限采样 JOB（上限 600 槽），禁止自动替换"
        }
        "UNSUPPORTED" => "当前硬件板型不支持该能力",
        "AUTH" => "当前主体权限不足，默认角色为 observe，请申请 acquire 或 deploy 权限",
        "LIMIT" => "超出该板型槽位或资源上限",
        "PORT_BUSY" => "总线当前被生产任务占用，请先读取快照或申请限时维护",
        _ => "参数不合法，请核对串口、读块、字段与窗口配置",
    }
}

pub fn validate_plan_value(
    plan: &Value,
    sku: &str,
    role: &str,
    port_busy: bool,
) -> Result<(bool, Value), String> {
    let is_prod = plan.get("mode").and_then(Value::as_str) == Some("production")
        || plan.get("task_id").is_some();

    if is_prod {
        let task_id = plan
            .get("task_id")
            .and_then(Value::as_str)
            .ok_or("生产任务缺少 task_id")?;
        let revision = plan
            .get("revision")
            .and_then(Value::as_u64)
            .ok_or("生产任务缺少 revision")? as u32;
        let period_ms = plan
            .get("period_ms")
            .and_then(Value::as_u64)
            .ok_or("生产任务缺少 period_ms")? as u32;
        let timeout_ms = plan
            .get("timeout_ms")
            .and_then(Value::as_u64)
            .unwrap_or(150) as u32;
        let read_retries = plan
            .get("read_retries")
            .and_then(Value::as_u64)
            .unwrap_or(0) as u8;

        // 解析内置演示描述 demo.th.v1 或显式字段
        let mut fields = match plan.get("fields") {
            Some(f) => parse_fields(f)?,
            None if plan.get("profile").and_then(Value::as_str) == Some("demo.th.v1") => {
                demo_th_fields()
            }
            None => return Err("缺少 fields 或未知 profile".into()),
        };

        let mut window_slots = 12u32;
        let mut min_valid = 10u32;
        if let Some(steps) = plan.get("steps").and_then(Value::as_array) {
            for st in steps {
                match st.get("op").and_then(Value::as_str) {
                    Some("filter.range") => {
                        if let (Some(fid), Some(mn), Some(mx)) = (
                            st.get("field").and_then(Value::as_str),
                            st.get("min").and_then(Value::as_f64),
                            st.get("max").and_then(Value::as_f64),
                        ) {
                            for f in &mut fields {
                                if f.id == fid {
                                    f.range = Some((mn, mx));
                                }
                            }
                        }
                    }
                    Some("stats.mean") => {
                        if let Some(s) = st.get("slots").and_then(Value::as_u64) {
                            window_slots = s as u32;
                        }
                        if let Some(m) = st.get("min_valid").and_then(Value::as_u64) {
                            min_valid = m as u32;
                        }
                    }
                    _ => {}
                }
            }
        }

        let baud = plan
            .get("serial")
            .and_then(|s| s.get("baud"))
            .and_then(Value::as_u64)
            .unwrap_or(9600) as u32;
        let format = plan
            .get("serial")
            .and_then(|s| s.get("format"))
            .and_then(Value::as_str)
            .unwrap_or("8E1");
        let unit = plan
            .get("read")
            .and_then(|r| r.get("unit"))
            .and_then(Value::as_u64)
            .unwrap_or(1) as u8;
        let fc = plan
            .get("read")
            .and_then(|r| r.get("fc"))
            .and_then(Value::as_u64)
            .unwrap_or(4) as u8;
        let address = plan
            .get("read")
            .and_then(|r| r.get("address"))
            .and_then(Value::as_u64)
            .unwrap_or(0) as u16;
        let count = plan
            .get("read")
            .and_then(|r| r.get("count"))
            .and_then(Value::as_u64)
            .unwrap_or(2) as u16;

        let status = ffi::validate_prod_task(
            sku,
            role,
            task_id,
            revision,
            baud,
            format,
            unit,
            fc,
            address,
            count,
            period_ms,
            timeout_ms,
            read_retries,
            window_slots,
            min_valid,
            &fields,
        );
        let ok = status == "OK";
        return Ok((
            ok,
            json!({
                "status": status,
                "kind": "production",
                "task_id": task_id,
                "revision": revision,
                "sku": sku,
                "role": role,
                "window_slots": window_slots,
                "min_valid": min_valid,
                "hint": status_hint(sku, "production", &status),
            }),
        ));
    }

    // 有限采样 JOB
    let serial = plan.get("serial").ok_or("采样计划缺少 serial")?;
    let read = plan.get("read").ok_or("采样计划缺少 read")?;
    let baud = serial.get("baud").and_then(Value::as_u64).ok_or("缺少 baud")? as u32;
    let format = serial
        .get("format")
        .and_then(Value::as_str)
        .ok_or("缺少 format")?;
    let unit = read.get("unit").and_then(Value::as_u64).ok_or("缺少 unit")? as u8;
    let fc = read.get("fc").and_then(Value::as_u64).ok_or("缺少 fc")? as u8;
    let address = read
        .get("address")
        .and_then(Value::as_u64)
        .ok_or("缺少 address")? as u16;
    let count = read
        .get("count")
        .and_then(Value::as_u64)
        .ok_or("缺少 count")? as u16;
    let period_ms = plan
        .get("period_ms")
        .and_then(Value::as_u64)
        .ok_or("缺少 period_ms")? as u32;
    let slots = plan
        .get("slots")
        .and_then(Value::as_u64)
        .ok_or("缺少 slots")? as u32;
    let timeout_ms = plan
        .get("timeout_ms")
        .and_then(Value::as_u64)
        .unwrap_or(150) as u32;
    let read_retries = plan
        .get("read_retries")
        .and_then(Value::as_u64)
        .unwrap_or(0) as u8;
    let summary_tail = plan.get("retention").and_then(Value::as_str) == Some("summary_plus_tail");
    let tail_cap = plan
        .get("tail_cap")
        .and_then(Value::as_u64)
        .unwrap_or(256) as u32;
    let fields = parse_fields(plan.get("fields").ok_or("缺少 fields")?)?;

    let status = ffi::validate_job_plan(
        sku,
        role,
        port_busy,
        baud,
        format,
        unit,
        fc,
        address,
        count,
        period_ms,
        slots,
        timeout_ms,
        read_retries,
        summary_tail,
        tail_cap,
        &fields,
    );
    let ok = status == "OK";
    Ok((
        ok,
        json!({
            "status": status,
            "kind": "job",
            "sku": sku,
            "role": role,
            "slots": slots,
            "hint": status_hint(sku, "job", &status),
        }),
    ))
}

pub fn validate_plan_file(
    path: &Path,
    sku: &str,
    role: &str,
    port_busy: bool,
) -> Result<(bool, Value), String> {
    let text = std::fs::read_to_string(path)
        .map_err(|e| format!("读取计划文件失败 {}: {e}", path.display()))?;
    let val: Value = serde_json::from_str(&text)
        .map_err(|e| format!("解析 JSON 失败 {}: {e}", path.display()))?;
    validate_plan_value(&val, sku, role, port_busy)
}

pub fn parse_hex_bytes(s: &str) -> Result<Vec<u8>, String> {
    let clean: String = s.chars().filter(|c| !c.is_whitespace()).collect();
    if clean.is_empty()
        || !clean.bytes().all(|b| b.is_ascii_hexdigit())
        || !clean.len().is_multiple_of(2)
    {
        return Err(format!("无效十六进制字节串: {s}"));
    }
    let mut out = Vec::with_capacity(clean.len() / 2);
    for i in (0..clean.len()).step_by(2) {
        let b = u8::from_str_radix(&clean[i..i + 2], 16)
            .map_err(|_| format!("无效十六进制字节: {}", &clean[i..i + 2]))?;
        out.push(b);
    }
    Ok(out)
}

pub fn decode_rtu_hex(
    hex: &str,
    unit: u8,
    fc: u8,
    address: u16,
    count: u16,
    profile: Option<&str>,
) -> Result<Value, String> {
    if let Some(name) = profile {
        if name != "demo.th.v1" || (unit, fc, address, count) != (1, 4, 0, 2) {
            return Err("描述与读参数不匹配".into());
        }
    }
    let bytes = parse_hex_bytes(hex)?;
    let parsed = ffi::parse_rtu_read_response(unit, fc, address, count, &bytes);
    if parsed.result != "ok" {
        return Ok(json!({
            "result": parsed.result,
            "exception_code": (parsed.result == "exception").then_some(parsed.exception_code),
            "registers": [],
            "fields": null,
        }));
    }
    let fields_json = if profile == Some("demo.th.v1") && parsed.registers.len() >= 2 {
        let temp = ffi::decode_field(&parsed.registers, "i16be", 0, 1, 10, 0.0);
        let rh = ffi::decode_field(&parsed.registers, "u16be", 1, 1, 10, 0.0);
        json!({
            "temp": temp.map(|(v, q)| json!({"value": v, "unit": "°C", "quality": q})),
            "rh": rh.map(|(v, q)| if (0.0..=100.0).contains(&v) {
                json!({"value": v, "unit": "%RH", "quality": q})
            } else {
                json!({"value": null, "unit": "%RH", "quality": "invalid"})
            }),
        })
    } else {
        Value::Null
    };
    Ok(json!({
        "result": parsed.result,
        "registers": parsed.registers,
        "fields": fields_json,
    }))
}

pub fn inspect_slpkg_file(path: &Path) -> Result<(bool, Value), String> {
    let bytes = std::fs::read(path)
        .map_err(|e| format!("读取设备包失败 {}: {e}", path.display()))?;
    let info = ffi::validate_slpkg(&bytes);
    let ok = info.status == "OK";
    Ok((ok, serde_json::to_value(info).unwrap()))
}
