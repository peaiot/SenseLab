//! Development-board subset of protocol/proto/senselab_v1.proto.
mod history;
mod network;
mod ble;
mod ota;
mod remote;
mod subnetra;
mod tasks;
mod trace;
use nix::fcntl::{Flock, FlockArg, OFlag};
use nix::poll::{poll, PollFd, PollFlags, PollTimeout};
use nix::sys::termios::{self, BaudRate, ControlFlags, FlushArg, SetArg};
use prost::Message;
use serde::{Serialize, Serializer};
use serde_json::{json, Value};
use std::error::Error;
use std::fs::{File, OpenOptions};
use std::io::{Read, Write};
use std::os::fd::AsFd;
use std::os::unix::fs::OpenOptionsExt;
use std::time::{Duration, Instant};

type Result<T> = std::result::Result<T, Box<dyn Error>>;
const LIMIT: usize = 384;

// Match the laboratory CLI and preserve all 64 bits in JSON consumers.
fn boot_string<S: Serializer>(id: &u64, serializer: S) -> std::result::Result<S::Ok, S::Error> {
    serializer.collect_str(id)
}

#[derive(Message)]
struct Request {
    #[prost(uint32, tag = "1")]
    v: u32,
    #[prost(uint32, tag = "2")]
    rid: u32,
    #[prost(string, tag = "3")]
    op: String,
    #[prost(message, optional, tag = "4")]
    mutation: Option<tasks::Mutation>,
    #[prost(bytes, tag = "5")]
    body: Vec<u8>,
}

#[derive(Message)]
struct Response {
    #[prost(uint32, tag = "1")]
    v: u32,
    #[prost(uint32, tag = "2")]
    rid: u32,
    #[prost(uint32, tag = "3")]
    status: u32,
    #[prost(bool, tag = "4")]
    replayed: bool,
    #[prost(string, tag = "5")]
    error_scope: String,
    #[prost(bytes, tag = "7")]
    body: Vec<u8>,
}

#[derive(Message, Serialize)]
struct Hello {
    #[prost(bytes, tag = "15")]
    #[serde(skip)]
    challenge: Vec<u8>,
    #[prost(bytes, tag = "1")]
    bridge_id: Vec<u8>,
    #[prost(uint64, tag = "2")]
    #[serde(serialize_with = "boot_string")]
    boot_id: u64,
    #[prost(uint32, repeated, tag = "3")]
    supported_versions: Vec<u32>,
    #[prost(string, tag = "4")]
    sku: String,
    #[prost(string, tag = "5")]
    board_rev: String,
    #[prost(string, tag = "6")]
    layout: String,
    #[prost(string, tag = "7")]
    firmware_version: String,
    #[prost(int32, tag = "8")]
    mode: i32,
    #[prost(uint64, tag = "9")]
    op_seq_hwm: u64,
    #[prost(uint32, tag = "10")]
    active_revision: u32,
    #[prost(uint64, tag = "11")]
    rx_monotonic_us: u64,
    #[prost(uint64, tag = "12")]
    tx_monotonic_us: u64,
}

#[derive(Message, Serialize)]
struct Capability {
    #[prost(string, tag = "6")]
    #[serde(skip_serializing_if = "String::is_empty")]
    reason: String,
    #[prost(string, tag = "1")]
    name: String,
    #[prost(bool, tag = "2")]
    supported: bool,
    #[prost(bool, tag = "3")]
    ready: bool,
    #[prost(bool, tag = "4")]
    allowed: bool,
}

#[derive(Message, Serialize)]
struct Capabilities {
    #[prost(uint32, tag = "5")]
    #[serde(skip)]
    next_page: u32,
    #[prost(string, tag = "1")]
    sku: String,
    #[prost(string, tag = "2")]
    board_rev: String,
    #[prost(string, tag = "3")]
    layout: String,
    #[prost(message, repeated, tag = "4")]
    capabilities: Vec<Capability>,
}

#[derive(Message, Serialize)]
struct Status {
    #[prost(uint64, tag = "1")]
    #[serde(serialize_with = "boot_string")]
    boot_id: u64,
    #[prost(uint64, tag = "2")]
    uptime_us: u64,
    #[prost(uint32, tag = "3")]
    flash_bytes: u32,
    #[prost(uint32, tag = "4")]
    psram_bytes: u32,
    #[prost(uint32, tag = "5")]
    active_revision: u32,
    #[prost(uint32, tag = "6")]
    sample_count: u32,
    #[prost(uint32, tag = "7")]
    heartbeat: u32,
    #[prost(uint32, tag = "8")]
    free_internal_bytes: u32,
    #[prost(uint32, tag = "9")]
    reset_reason: u32,
    #[prost(string, tag = "10")]
    transport: String,
    #[prost(uint32, tag = "11")]
    requests: u32,
    #[prost(string, tag = "12")]
    identity: String,
    #[prost(bool, tag = "13")]
    sampling: bool,
    #[prost(uint32, tag = "14")]
    run_id: u32,
    #[prost(uint32, tag = "15")]
    slots: u32,
    #[prost(uint32, tag = "16")]
    transactions: u32,
    #[prost(uint32, tag = "17")]
    valid_replies: u32,
    #[prost(uint32, tag = "18")]
    last_seq: u32,
    #[prost(uint32, tag = "19")]
    storage_errors: u32,
    #[prost(string, tag = "20")]
    last_slot: String,
    #[prost(uint32, tag = "21")]
    period_ms: u32,
    #[prost(uint32, tag = "22")]
    window_slots: u32,
}

#[derive(Message)]
struct SampleQuery {
    #[prost(uint32, tag = "1")]
    run_id: u32,
    #[prost(uint32, tag = "2")]
    seq: u32,
}

#[derive(Message, Serialize)]
struct WindowField {
    #[prost(string, tag = "1")]
    name: String,
    #[prost(uint32, tag = "2")]
    valid: u32,
    #[prost(string, tag = "3")]
    quality: String,
    #[prost(double, optional, tag = "4")]
    mean: Option<f64>,
}

#[derive(Message, Serialize)]
struct SampleWindow {
    #[prost(uint32, tag = "1")]
    run_id: u32,
    #[prost(uint32, tag = "2")]
    seq: u32,
    #[prost(uint32, tag = "3")]
    revision: u32,
    #[prost(uint32, tag = "4")]
    slots: u32,
    #[prost(uint32, tag = "5")]
    observed: u32,
    #[prost(uint64, tag = "6")]
    end_uptime_us: u64,
    #[prost(message, repeated, tag = "7")]
    fields: Vec<WindowField>,
    #[prost(uint32, tag = "8")]
    task_id: u32,
    #[prost(uint64, tag = "9")]
    #[serde(serialize_with = "boot_string")]
    boot_id: u64,
    #[prost(uint64, optional, tag = "10")]
    utc_ms: Option<u64>,
    #[prost(uint32, tag = "11")]
    uncertainty_ms: u32,
}

#[derive(Message, Serialize)]
struct SampleSlot {
    #[prost(uint32, tag = "1")]
    run_id: u32,
    #[prost(uint32, tag = "2")]
    slot: u32,
    #[prost(string, tag = "3")]
    status: String,
    #[prost(uint32, repeated, tag = "4")]
    registers: Vec<u32>,
    #[prost(uint32, tag = "5")]
    exception_code: u32,
    #[prost(uint64, tag = "6")]
    end_uptime_us: u64,
}

#[derive(Message)]
struct DescribeRequest {
    #[prost(string, tag = "1")]
    method: String,
}

#[derive(Message, Serialize)]
struct Description {
    #[prost(string, tag = "1")]
    method: String,
    #[prost(bool, tag = "2")]
    read_only: bool,
    #[prost(string, tag = "3")]
    response_type: String,
}

use remote::{open_port, Port};
fn serial(path: &str) -> Result<Flock<File>> {
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .custom_flags((OFlag::O_NOCTTY | OFlag::O_NONBLOCK).bits())
        .open(path)?;
    let port = Flock::lock(file, FlockArg::LockExclusiveNonblock).map_err(|(_, e)| e)?;
    let mut config = termios::tcgetattr(&*port)?;
    termios::cfmakeraw(&mut config);
    config
        .control_flags
        .remove(ControlFlags::CRTSCTS | ControlFlags::CSTOPB);
    config
        .control_flags
        .insert(ControlFlags::CREAD | ControlFlags::CLOCAL);
    termios::cfsetspeed(&mut config, BaudRate::B115200)?;
    termios::tcsetattr(&*port, SetArg::TCSANOW, &config)?;
    termios::tcflush(&*port, FlushArg::TCIFLUSH)?;
    Ok(port)
}

fn read_until(port: &mut File, mut buf: &mut [u8], end: Instant) -> Result<()> {
    while !buf.is_empty() {
        let timeout = PollTimeout::try_from(end.saturating_duration_since(Instant::now()))?;
        let mut fds = [PollFd::new(port.as_fd(), PollFlags::POLLIN)];
        if poll(&mut fds, timeout)? == 0 {
            return Err("设备响应超时".into());
        }
        let n = port.read(buf)?;
        if n == 0 {
            return Err("设备已断开".into());
        }
        buf = &mut buf[n..];
    }
    Ok(())
}

fn exchange(port: &mut Port, req: &Request) -> Result<Response> {
    let mut reply = exchange_frame(port, req)?;
    if req.op == "system.capabilities" && reply.status == 0 {
        let mut caps = Capabilities::decode(reply.body.as_slice())?;
        if caps.next_page != 0 {
            if caps.next_page != 1 {
                return Err("能力表游标无效".into());
            }
            let next = Request {
                v: 1,
                rid: req.rid.checked_add(1).ok_or("请求号耗尽")?,
                op: req.op.clone(),
                body: vec![8, 1],
                ..Default::default()
            };
            let page = exchange_frame(port, &next)?;
            if page.status != 0 {
                return Err("能力表分页失败".into());
            }
            let extra = Capabilities::decode(page.body.as_slice())?;
            if extra.next_page != 0
                || extra.sku != caps.sku
                || extra.layout != caps.layout
                || extra.board_rev != caps.board_rev
            {
                return Err("能力表分页不一致".into());
            }
            caps.capabilities.extend(extra.capabilities);
            caps.next_page = 0;
            reply.body = caps.encode_to_vec();
        }
    }
    Ok(reply)
}

fn exchange_frame(port: &mut Port, req: &Request) -> Result<Response> {
    let data = port.encode(req)?;
    let port = port.file();
    if data.len() > LIMIT {
        return Err("设备请求超过 384 B".into());
    }
    let timeout = Duration::from_secs(2);
    let mut frame = (data.len() as u32).to_le_bytes().to_vec();
    frame.extend(data);
    port.write_all(&frame)?;
    let deadline = Instant::now() + timeout;
    let mut prefix = [0; 4];
    read_until(port, &mut prefix, deadline)?;
    let n = u32::from_le_bytes(prefix) as usize;
    if !(1..=LIMIT).contains(&n) {
        return Err("设备响应长度无效".into());
    }
    let mut payload = [0; LIMIT];
    read_until(port, &mut payload[..n], deadline)?;
    let reply = Response::decode(&payload[..n])?;
    if reply.v != req.v || reply.rid != req.rid {
        return Err("设备响应版本或请求号不匹配".into());
    }
    Ok(reply)
}

fn decode(req: &Request, bytes: &[u8]) -> Result<Value> {
    match req.op.as_str() {
        "hello" => {
            let hello = Hello::decode(bytes)?;
            if hello.bridge_id.len() != 16
                || hello.boot_id == 0
                || !hello.supported_versions.contains(&1)
                || hello.sku.is_empty()
                || hello.layout.is_empty()
                || hello.firmware_version.is_empty()
                || hello.tx_monotonic_us < hello.rx_monotonic_us
            {
                return Err("设备身份无效".into());
            }
            let mut value = json!(hello);
            let id: String = hello.bridge_id.iter().map(|b| format!("{b:02x}")).collect();
            value["bridge_id"] = json!(id);
            Ok(value)
        }
        "system.capabilities" => {
            let caps = Capabilities::decode(bytes)?;
            if caps.sku.is_empty() || caps.capabilities.is_empty() {
                return Err("设备能力表为空".into());
            }
            Ok(json!(caps))
        }
        "system.status" => {
            let status = Status::decode(bytes)?;
            if status.boot_id == 0 || status.transport.is_empty() || status.identity.is_empty() {
                return Err("设备状态无效".into());
            }
            Ok(json!(status))
        }
        "sample.next" => {
            let slot = SampleSlot::decode(bytes)?;
            if slot.run_id == 0
                || slot.slot == 0
                || slot.status.is_empty()
                || (slot.status == "ok" && slot.registers.len() != 2)
                || (slot.status != "ok" && !slot.registers.is_empty())
                || slot.registers.iter().any(|r| *r > 65535)
            {
                return Err("RTU 采样响应无效".into());
            }
            Ok(json!(slot))
        }
        "sample.read" => {
            let q = SampleQuery::decode(req.body.as_slice())?;
            let window = SampleWindow::decode(bytes)?;
            if !history::valid(&window)
                || (q.run_id != 0 && (q.run_id != window.run_id || q.seq != window.seq))
            {
                return Err("采样窗口无效或与查询不匹配".into());
            }
            Ok(json!(window))
        }
        "trace.read" => trace::parse(req, bytes),
        "sample.page" => Ok(json!(history::parse(req, bytes)?)),
        "net.subnetra.status" => subnetra::decode(bytes),
        "net.subnetra.set" => Ok(json!(network::Accepted::decode(bytes)?)),
        "network.status" => Ok(json!(network::Network::decode(bytes)?)),
        "network.set" => Ok(json!(network::Accepted::decode(bytes)?)),
        op if op.starts_with("task.") => tasks::decode(op, bytes),
        "system.describe" => {
            let desc = Description::decode(bytes)?;
            if desc.method != DescribeRequest::decode(req.body.as_slice())?.method
                || desc.response_type.is_empty()
            {
                return Err("设备方法说明无效".into());
            }
            Ok(json!(desc))
        }
        _ => Err("未知设备方法".into()),
    }
}

fn execute(url: &str, args: &[String]) -> Result<i32> {
    let path = url;
    if let [cmd, action, rev, ms] = args {
        if cmd == "maintenance" && action == "hold" && url.starts_with("tcp://") {
            return remote::hold(url, rev.parse()?, ms.parse()?);
        }
    }
    if args == ["mcp", "--stdio"] {
        return Ok(remote::mcp(url));
    }
    let mut req = Request {
        v: 1,
        rid: std::process::id(),
        ..Default::default()
    };
    let mut ota_plan = None;
    let mut ble_plan = None;
    req.op = match args {
        [cmd, rest @ ..] if cmd == "ble" => {
            ble_plan = Some(ble::prepare(rest)?);
            "ble.status"
        }
        [cmd, rest @ ..] if cmd == "ota" => {
            ota_plan = Some(ota::prepare(rest)?);
            "ota.status"
        }
        [cmd, rest @ ..] if cmd == "subnetra" => subnetra::prepare(rest, &mut req)?,
        [cmd, rest @ ..] if cmd == "network" => network::prepare(rest, &mut req)?,
        [cmd] if cmd == "hello" => "hello",
        [cmd] if cmd == "capabilities" => "system.capabilities",
        [cmd] if cmd == "status" => "system.status",
        [cmd, sub] if cmd == "rtu" && sub == "read" => "sample.next",
        [cmd, action, file, rest @ ..] if cmd == "trace" && action == "export" => {
            req.body = trace::prepare(rest)?;
            return trace::export(path, file, req);
        }
        [cmd, action, rest @ ..] if cmd == "trace" && action == "read" => {
            req.body = trace::prepare(rest)?;
            "trace.read"
        }
        [cmd, rest @ ..] if cmd == "task" => tasks::prepare(rest, &mut req)?,
        [cmd, action, file, rest @ ..] if cmd == "history" && matches!(action.as_str(), "export" | "csv") && rest.len()<=1 => {
            let limit = rest.first().map(|n| n.parse::<usize>()).transpose()?.unwrap_or(usize::MAX);
            if limit==0 { return Err("窗口数必须大于零".into()); }
            return history::export(path, file, req, limit)
        }
        [cmd, action, rest @ ..] if cmd == "history" && action == "page" && rest.len() <= 2 => {
            let limit = rest.first().map(|v| v.parse()).transpose()?.unwrap_or(2);
            let cursor = rest.get(1).map(|v| v.parse()).transpose()?.unwrap_or(0);
            if !(1..=2).contains(&limit) {
                return Err("每页可查询 1–2 个窗口".into());
            }
            req.body = history::Query { cursor, limit }.encode_to_vec();
            "sample.page"
        }
        [cmd] if cmd == "history" => "sample.read",
        [cmd, run, seq] if cmd == "history" => {
            let q = SampleQuery {
                run_id: run.parse()?,
                seq: seq.parse()?,
            };
            if q.run_id == 0 || q.seq == 0 {
                return Err("运行号与窗口序号必须为正整数".into());
            }
            req.body = q.encode_to_vec();
            "sample.read"
        }
        [cmd, name] if cmd == "describe" && !name.is_empty() => {
            req.body = DescribeRequest {
                method: name.clone(),
            }
            .encode_to_vec();
            "system.describe"
        }
        _ => {
            const USAGE: &str = concat!(
                "设备支持 hello、capabilities、status、describe <method>、rtu read、trace read [BOOT_ID AFTER]、trace export FILE.json [BOOT_ID AFTER]、task、network、subnetra、ota、ble、",
                "history [RUN SEQ | page [LIMIT [CURSOR]] | export FILE.csv [LIMIT]]"
            );
            return Err(USAGE.into());
        }
    }
    .into();
    if let Some(plan) = ble_plan {
        return ble::run(path, plan);
    }
    if let Some(plan) = ota_plan {
        return ota::run(path, plan);
    }
    let mut port = open_port(path)?;
    let reply = if req.op.ends_with(".set") || (req.op.starts_with("task.") && req.op != "task.get")
    {
        tasks::change(&mut port, &mut req)?
    } else {
        exchange(&mut port, &req)?
    };
    let status = status_name(reply.status)?;
    let mut output = json!({"v":reply.v,"rid":reply.rid,"status":status});
    if reply.replayed {
        output["replayed"] = json!(true);
    }
    if status == "OK" {
        output["body"] = decode(&req, &reply.body)?;
    } else {
        output["error_scope"] = json!(reply.error_scope);
    }
    println!("{output}");
    Ok(i32::from(
        reply.status != 0 || (req.op == "sample.next" && output["body"]["status"] != "ok"),
    ))
}

pub fn run(url: &str, args: &[String]) -> i32 {
    execute(url, args).unwrap_or_else(|err| {
        let transport = if url.starts_with("tcp://") {
            "TCP"
        } else {
            "USB"
        };
        eprintln!("{transport} 连接或协议错误 {err}");
        2
    })
}

fn status_name(code: u32) -> Result<&'static str> {
    Ok(match code {
        0 => "OK",
        1 => "VERSION",
        2 => "AUTH",
        3 => "INVALID_ARG",
        4 => "UNSUPPORTED",
        5 => "NOT_READY",
        6 => "SESSION_BUSY",
        7 => "PORT_BUSY",
        8 => "LIMIT",
        10 => "STALE_BOOT",
        11 => "STALE_OP",
        12 => "CONFLICT",
        13 => "GAP",
        14 => "NO_DATA",
        15 => "UNKNOWN_OUTCOME",
        _ => return Err(format!("设备错误码 {}", code).into()),
    })
}
