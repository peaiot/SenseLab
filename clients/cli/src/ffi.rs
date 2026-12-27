//! 安全 Rust 封装：直接调用静态链接的公共 C17 基础库。

use std::ffi::{CStr, CString};
use std::os::raw::c_char;

use serde::Serialize;

#[repr(C)]
struct RawCapOut {
    status: *const c_char,
    supported: i32,
    ready: i32,
    allowed: i32,
    max_slots: u32,
    reason: *const c_char,
}

#[repr(C)]
struct RawFieldIn {
    id: *const c_char,
    type_name: *const c_char,
    offset: u16,
    scale_num: i32,
    scale_den: i32,
    bias: f64,
    has_range: i32,
    range_min: f64,
    range_max: f64,
}

#[repr(C)]
struct RawRtuParseOut {
    result: *const c_char,
    exception_code: u8,
    nregs: u16,
    regs: [u16; 8],
}

#[repr(C)]
struct RawPkgInfo {
    status: *const c_char,
    package_id: [c_char; 32],
    model: [c_char; 32],
    revision: u32,
    codec_id: u32,
    baud: u32,
    unit: u8,
    fc: u8,
    address: u16,
    count: u16,
    nfields: u8,
    pkg_digest: [u8; 32],
}

extern "C" {
    fn sl_ffi_sku_check(
        sku_name: *const c_char,
        sim_present: i32,
        power_ok: i32,
        cell_link_up: i32,
        port_busy: i32,
        role_name: *const c_char,
        cap_name: *const c_char,
        requested_slots: u32,
        out: *mut RawCapOut,
    ) -> i32;

    fn sl_ffi_job_validate(
        sku_name: *const c_char,
        role_name: *const c_char,
        port_busy: i32,
        baud: u32,
        format: *const c_char,
        unit: u8,
        fc: u8,
        address: u16,
        count: u16,
        period_ms: u32,
        slots: u32,
        timeout_ms: u32,
        read_retries: u8,
        summary_tail: i32,
        tail_cap: u32,
        fields: *const RawFieldIn,
        nfields: u32,
    ) -> *const c_char;

    fn sl_ffi_prod_task_validate(
        sku_name: *const c_char,
        role_name: *const c_char,
        task_id: *const c_char,
        revision: u32,
        baud: u32,
        format: *const c_char,
        unit: u8,
        fc: u8,
        address: u16,
        count: u16,
        period_ms: u32,
        timeout_ms: u32,
        read_retries: u8,
        window_slots: u32,
        min_valid: u32,
        fields: *const RawFieldIn,
        nfields: u32,
    ) -> *const c_char;

    fn sl_ffi_rtu_parse_read(
        unit: u8,
        fc: u8,
        address: u16,
        count: u16,
        buf: *const u8,
        len: usize,
        out: *mut RawRtuParseOut,
    );

    fn sl_ffi_field_decode(
        regs: *const u16,
        nregs: usize,
        type_name: *const c_char,
        offset: u16,
        scale_num: i32,
        scale_den: i32,
        bias: f64,
        out_val: *mut f64,
        out_quality: *mut *const c_char,
    ) -> i32;

    #[cfg(test)]
    fn sl_ffi_crc16_modbus(data: *const u8, len: usize) -> u16;

    fn sl_ffi_pkg_validate(raw: *const u8, len: usize, out: *mut RawPkgInfo) -> i32;
}

fn ptr_to_string(p: *const c_char) -> String {
    if p.is_null() {
        return String::new();
    }
    unsafe { CStr::from_ptr(p) }.to_string_lossy().into_owned()
}

#[derive(Debug, Clone, Serialize)]
pub struct CapDecision {
    pub status: String,
    pub supported: bool,
    pub ready: bool,
    pub allowed: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_slots: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

#[derive(Debug, Clone, Copy)]
pub struct DeviceFlags {
    pub sim_present: bool,
    pub power_ok: bool,
    pub cell_link_up: bool,
    pub port_busy: bool,
}

impl Default for DeviceFlags {
    fn default() -> Self {
        Self {
            sim_present: true,
            power_ok: true,
            cell_link_up: true,
            port_busy: false,
        }
    }
}

pub fn check_capability(
    sku: &str,
    role: &str,
    cap: &str,
    flags: DeviceFlags,
    requested_slots: u32,
) -> CapDecision {
    let c_sku = CString::new(sku).unwrap_or_default();
    let c_role = CString::new(role).unwrap_or_default();
    let c_cap = CString::new(cap).unwrap_or_default();
    let mut raw = RawCapOut {
        status: std::ptr::null(),
        supported: 0,
        ready: 0,
        allowed: 0,
        max_slots: 0,
        reason: std::ptr::null(),
    };
    unsafe {
        sl_ffi_sku_check(
            c_sku.as_ptr(),
            i32::from(flags.sim_present),
            i32::from(flags.power_ok),
            i32::from(flags.cell_link_up),
            i32::from(flags.port_busy),
            c_role.as_ptr(),
            c_cap.as_ptr(),
            requested_slots,
            &mut raw,
        );
    }
    CapDecision {
        status: ptr_to_string(raw.status),
        supported: raw.supported != 0,
        ready: raw.ready != 0,
        allowed: raw.allowed != 0,
        max_slots: (raw.max_slots > 0).then_some(raw.max_slots),
        reason: (!raw.reason.is_null()).then(|| ptr_to_string(raw.reason)),
    }
}

#[derive(Debug, Clone)]
pub struct FieldDef {
    pub id: String,
    pub type_name: String,
    pub offset: u16,
    pub scale_num: i32,
    pub scale_den: i32,
    pub bias: f64,
    pub range: Option<(f64, f64)>,
}

fn with_raw_fields<F, R>(fields: &[FieldDef], f: F) -> R
where
    F: FnOnce(&[RawFieldIn]) -> R,
{
    let owned: Vec<(CString, CString)> = fields
        .iter()
        .map(|fd| {
            (
                CString::new(fd.id.as_str()).unwrap_or_default(),
                CString::new(fd.type_name.as_str()).unwrap_or_default(),
            )
        })
        .collect();
    let raw: Vec<RawFieldIn> = fields
        .iter()
        .zip(owned.iter())
        .map(|(fd, (cid, ctype))| RawFieldIn {
            id: cid.as_ptr(),
            type_name: ctype.as_ptr(),
            offset: fd.offset,
            scale_num: fd.scale_num,
            scale_den: fd.scale_den,
            bias: fd.bias,
            has_range: i32::from(fd.range.is_some()),
            range_min: fd.range.map(|r| r.0).unwrap_or(0.0),
            range_max: fd.range.map(|r| r.1).unwrap_or(0.0),
        })
        .collect();
    f(&raw)
}

#[allow(clippy::too_many_arguments)]
pub fn validate_job_plan(
    sku: &str,
    role: &str,
    port_busy: bool,
    baud: u32,
    format: &str,
    unit: u8,
    fc: u8,
    address: u16,
    count: u16,
    period_ms: u32,
    slots: u32,
    timeout_ms: u32,
    read_retries: u8,
    summary_tail: bool,
    tail_cap: u32,
    fields: &[FieldDef],
) -> String {
    let c_sku = CString::new(sku).unwrap_or_default();
    let c_role = CString::new(role).unwrap_or_default();
    let c_fmt = CString::new(format).unwrap_or_default();
    with_raw_fields(fields, |raw| {
        let p = unsafe {
            sl_ffi_job_validate(
                c_sku.as_ptr(),
                c_role.as_ptr(),
                i32::from(port_busy),
                baud,
                c_fmt.as_ptr(),
                unit,
                fc,
                address,
                count,
                period_ms,
                slots,
                timeout_ms,
                read_retries,
                i32::from(summary_tail),
                tail_cap,
                raw.as_ptr(),
                raw.len() as u32,
            )
        };
        ptr_to_string(p)
    })
}

#[allow(clippy::too_many_arguments)]
pub fn validate_prod_task(
    sku: &str,
    role: &str,
    task_id: &str,
    revision: u32,
    baud: u32,
    format: &str,
    unit: u8,
    fc: u8,
    address: u16,
    count: u16,
    period_ms: u32,
    timeout_ms: u32,
    read_retries: u8,
    window_slots: u32,
    min_valid: u32,
    fields: &[FieldDef],
) -> String {
    let c_sku = CString::new(sku).unwrap_or_default();
    let c_role = CString::new(role).unwrap_or_default();
    let c_tid = CString::new(task_id).unwrap_or_default();
    let c_fmt = CString::new(format).unwrap_or_default();
    with_raw_fields(fields, |raw| {
        let p = unsafe {
            sl_ffi_prod_task_validate(
                c_sku.as_ptr(),
                c_role.as_ptr(),
                c_tid.as_ptr(),
                revision,
                baud,
                c_fmt.as_ptr(),
                unit,
                fc,
                address,
                count,
                period_ms,
                timeout_ms,
                read_retries,
                window_slots,
                min_valid,
                raw.as_ptr(),
                raw.len() as u32,
            )
        };
        ptr_to_string(p)
    })
}

#[derive(Debug, Clone, Serialize)]
pub struct RtuParseResult {
    pub result: String,
    pub exception_code: u8,
    pub registers: Vec<u16>,
}

pub fn parse_rtu_read_response(unit: u8, fc: u8, address: u16, count: u16, bytes: &[u8]) -> RtuParseResult {
    let mut raw = RawRtuParseOut {
        result: std::ptr::null(),
        exception_code: 0,
        nregs: 0,
        regs: [0; 8],
    };
    unsafe {
        sl_ffi_rtu_parse_read(unit, fc, address, count, bytes.as_ptr(), bytes.len(), &mut raw);
    }
    let n = usize::from(raw.nregs).min(8);
    RtuParseResult {
        result: ptr_to_string(raw.result),
        exception_code: raw.exception_code,
        registers: raw.regs[..n].to_vec(),
    }
}

pub fn decode_field(
    regs: &[u16],
    type_name: &str,
    offset: u16,
    scale_num: i32,
    scale_den: i32,
    bias: f64,
) -> Option<(f64, String)> {
    let c_type = CString::new(type_name).ok()?;
    let mut val = 0.0_f64;
    let mut q_ptr: *const c_char = std::ptr::null();
    let rc = unsafe {
        sl_ffi_field_decode(
            regs.as_ptr(),
            regs.len(),
            c_type.as_ptr(),
            offset,
            scale_num,
            scale_den,
            bias,
            &mut val,
            &mut q_ptr,
        )
    };
    if rc == 0 {
        Some((val, ptr_to_string(q_ptr)))
    } else {
        None
    }
}

#[cfg(test)]
pub fn crc16_modbus(data: &[u8]) -> u16 {
    unsafe { sl_ffi_crc16_modbus(data.as_ptr(), data.len()) }
}

#[derive(Debug, Clone, Serialize)]
pub struct PkgInfo {
    pub status: String,
    pub package_id: String,
    pub model: String,
    pub revision: u32,
    pub codec_id: u32,
    pub baud: u32,
    pub unit: u8,
    pub fc: u8,
    pub address: u16,
    pub count: u16,
    pub nfields: u8,
    pub pkg_digest: String,
}

pub fn validate_slpkg(raw: &[u8]) -> PkgInfo {
    let mut info = RawPkgInfo {
        status: std::ptr::null(),
        package_id: [0; 32],
        model: [0; 32],
        revision: 0,
        codec_id: 0,
        baud: 0,
        unit: 0,
        fc: 0,
        address: 0,
        count: 0,
        nfields: 0,
        pkg_digest: [0; 32],
    };
    unsafe {
        sl_ffi_pkg_validate(raw.as_ptr(), raw.len(), &mut info);
    }
    let hex_digest: String = info
        .pkg_digest
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    PkgInfo {
        status: ptr_to_string(info.status),
        package_id: ptr_to_string(info.package_id.as_ptr()),
        model: ptr_to_string(info.model.as_ptr()),
        revision: info.revision,
        codec_id: info.codec_id,
        baud: info.baud,
        unit: info.unit,
        fc: info.fc,
        address: info.address,
        count: info.count,
        nfields: info.nfields,
        pkg_digest: format!("sha256:{hex_digest}"),
    }
}
