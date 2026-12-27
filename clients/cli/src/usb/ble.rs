//! BLE peripheral management over the control protocol: status, timed pairing
//! window (local confirmation) and clearing bonds.
use super::*;

#[derive(Message, Serialize)]
struct BleStatus {
    #[prost(bool, tag = "1")]
    advertising: bool,
    #[prost(string, tag = "2")]
    address: String,
    #[prost(bool, tag = "3")]
    pairing_window_open: bool,
    #[prost(uint32, tag = "4")]
    pairing_remaining_s: u32,
    #[prost(uint32, tag = "5")]
    bonds: u32,
    #[prost(bool, tag = "6")]
    connected: bool,
    #[prost(bool, tag = "7")]
    encrypted: bool,
    #[prost(bool, tag = "8")]
    bonded: bool,
    #[prost(uint32, tag = "9")]
    mtu: u32,
    #[prost(uint32, tag = "10")]
    free_internal_bytes: u32,
    #[prost(string, tag = "11")]
    service_uuid: String,
    #[prost(uint32, tag = "12")]
    rejected_pairings: u32,
    #[prost(uint32, tag = "13")]
    default_window_s: u32,
    #[prost(string, tag = "14")]
    last_error: String,
    #[prost(uint32, tag = "15")]
    min_free_internal_bytes: u32,
    #[prost(uint32, tag = "16")]
    connections: u32,
    #[prost(uint32, tag = "17")]
    requests: u32,
    #[prost(uint32, tag = "18")]
    rejected_frames: u32,
    #[prost(bool, tag = "19")]
    notify_subscribed: bool,
}

pub(super) enum Plan {
    Status,
    Pair { seconds: Option<u32> },
    Clear,
}

pub(super) fn prepare(args: &[String]) -> Result<Plan> {
    const USAGE: &str = "ble status | ble pair [SECONDS 1-600] | ble clear";
    match args {
        [s] if s == "status" => Ok(Plan::Status),
        [s] if s == "pair" => Ok(Plan::Pair { seconds: None }),
        [s, n] if s == "pair" => {
            let seconds: u32 = n.parse().map_err(|_| USAGE)?;
            if !(1..=600).contains(&seconds) {
                return Err("配对窗口须为 1–600 秒".into());
            }
            Ok(Plan::Pair {
                seconds: Some(seconds),
            })
        }
        [s] if s == "clear" => Ok(Plan::Clear),
        _ => Err(USAGE.into()),
    }
}

fn report(op: &str, reply: &Response) -> Result<Value> {
    let status = status_name(reply.status)?;
    let mut output = json!({"v":reply.v, "rid":reply.rid, "status":status, "op":op});
    if reply.status == 0 {
        output["body"] = json!(BleStatus::decode(reply.body.as_slice())?);
    } else {
        output["error_scope"] = json!(reply.error_scope);
    }
    Ok(output)
}

fn mutation(port: &mut Port, rid: &mut u32) -> Result<tasks::Mutation> {
    let path = std::env::var_os("SL_DEPLOY_KEY_FILE").ok_or("请设置 SL_DEPLOY_KEY_FILE")?;
    let key = std::fs::read(path)?;
    if key.len() != 32 {
        return Err("部署凭据长度无效".into());
    }
    *rid = rid.checked_add(1).ok_or("请求号耗尽")?;
    let reply = exchange(
        port,
        &Request {
            v: 1,
            rid: *rid,
            op: "hello".into(),
            ..Default::default()
        },
    )?;
    if reply.status != 0 {
        return Err("无法读取设备启动号".into());
    }
    let hello = Hello::decode(reply.body.as_slice())?;
    Ok(tasks::Mutation {
        boot: hello.boot_id,
        seq: hello.op_seq_hwm.checked_add(1).ok_or("序号已耗尽")?,
        key,
    })
}

pub(super) fn run(url: &str, plan: Plan) -> Result<i32> {
    let mut port = open_port(url)?;
    let mut rid = std::process::id();
    let (op, body, write) = match plan {
        Plan::Status => ("ble.status", Vec::new(), false),
        Plan::Pair { seconds } => {
            let mut body = Vec::new();
            if let Some(s) = seconds {
                body.push(8);
                let mut v = s;
                while v > 127 {
                    body.push((v as u8 & 127) | 128);
                    v >>= 7;
                }
                body.push(v as u8);
            }
            ("ble.pair", body, true)
        }
        Plan::Clear => ("ble.clear", Vec::new(), true),
    };
    let mutation = if write { Some(mutation(&mut port, &mut rid)?) } else { None };
    rid = rid.checked_add(1).ok_or("请求号耗尽")?;
    let reply = exchange(
        &mut port,
        &Request {
            v: 1,
            rid,
            op: op.into(),
            mutation,
            body,
        },
    )?;
    let out = report(op, &reply)?;
    println!("{out}");
    Ok(i32::from(reply.status != 0))
}
