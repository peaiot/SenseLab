//! Offline demo.th.v1 replay. The C SDK owns decoding and statistics.
use serde_json::{json, Value};
use std::ffi::{c_char, CStr};
use std::io::{self, Read};
use std::mem::MaybeUninit;

#[repr(C)]
struct Row {
    result: *const c_char,
    temp: f64,
    rh: f64,
    line: u32,
    exception_code: u8,
}

#[repr(C)]
struct Report {
    rows: [Row; 64],
    temp_mean: f64,
    rh_mean: f64,
    count: u32,
    valid: u32,
    temp_valid: u32,
    rh_valid: u32,
}

extern "C" {
    fn sl_th_replay(text: *const u8, len: usize, out: *mut Report) -> i32;
    fn sl_status_name(status: i32) -> *const c_char;
}

pub fn replay(text: &[u8]) -> Result<Value, String> {
    let mut raw = MaybeUninit::<Report>::uninit();
    // sl_th_replay initializes the whole report on success, retains no input
    // pointer, and returns static NUL-terminated status and result names.
    let status = unsafe { sl_th_replay(text.as_ptr(), text.len(), raw.as_mut_ptr()) };
    if status != 0 {
        return Err(unsafe { CStr::from_ptr(sl_status_name(status)) }
            .to_string_lossy()
            .into_owned());
    }
    let report = unsafe { raw.assume_init() };
    let mut rows = Vec::new();
    for row in &report.rows[..report.count as usize] {
        let result = unsafe { CStr::from_ptr(row.result) }.to_string_lossy();
        let fields = (result == "ok").then(|| {
            json!({
                "temp": {"value":row.temp, "unit":"°C", "quality":"good"},
                "rh": {"value":row.rh.is_finite().then_some(row.rh), "unit":"%RH",
                       "quality": if row.rh.is_finite() { "good" } else { "invalid" }},
            })
        });
        rows.push(json!({
            "line": row.line, "result": result, "fields": fields,
            "quality": if fields.is_none() { "invalid" } else if row.rh.is_finite() { "good" } else { "partial" },
            "exception_code": (result == "exception").then_some(row.exception_code),
        }));
    }
    // Suppress floating-point display noise while retaining ten decimal places.
    let mean = |v: f64| v.is_finite().then(|| (v * 1e10).round() / 1e10);
    Ok(json!({
        "profile":"demo.th.v1", "rows":rows,
        "summary": {"count":report.count, "valid":report.valid,
            "temp_valid":report.temp_valid, "rh_valid":report.rh_valid,
            "temp_mean": mean(report.temp_mean),
            "rh_mean": mean(report.rh_mean)}
    }))
}

pub fn run() -> i32 {
    let mut input = Vec::new();
    if let Err(err) = io::stdin().take(65537).read_to_end(&mut input) {
        eprintln!("{err}");
        return 2;
    }
    match replay(&input) {
        Ok(report) => {
            println!("{report}");
            i32::from(report["summary"]["valid"] != report["summary"]["count"])
        }
        Err(err) => {
            eprintln!("{err}");
            2
        }
    }
}
