//! Firmware OTA over the control protocol: status, signed upload and abort.
use super::*;

const CHUNK: usize = 256;

#[derive(Message, Serialize)]
struct OtaStatus {
    #[prost(string, tag = "1")]
    running_slot: String,
    #[prost(string, tag = "2")]
    boot_slot: String,
    #[prost(string, tag = "3")]
    next_slot: String,
    #[prost(string, tag = "4")]
    image_state: String,
    #[prost(string, tag = "5")]
    version: String,
    #[prost(string, tag = "6")]
    session: String,
    #[prost(uint32, tag = "7")]
    size: u32,
    #[prost(uint32, tag = "8")]
    received: u32,
    #[prost(uint32, tag = "9")]
    slot_size: u32,
    #[prost(bool, tag = "10")]
    pubkey_configured: bool,
    #[prost(bool, tag = "11")]
    rollback_enabled: bool,
    #[prost(string, tag = "12")]
    last_error: String,
}

fn put_varint(out: &mut Vec<u8>, mut v: u64) {
    while v > 127 {
        out.push((v as u8 & 127) | 128);
        v >>= 7;
    }
    out.push(v as u8);
}

fn put_bytes(out: &mut Vec<u8>, field: u64, b: &[u8]) {
    put_varint(out, (field << 3) | 2);
    put_varint(out, b.len() as u64);
    out.extend_from_slice(b);
}

fn sha256(data: &[u8]) -> [u8; 32] {
    let mut out = [0u8; 32];
    extern "C" {
        fn sl_sha256(data: *const u8, len: usize, out: *mut u8);
    }
    // SAFETY: out holds 32 bytes; data is valid for len bytes.
    unsafe { sl_sha256(data.as_ptr(), data.len(), out.as_mut_ptr()) };
    out
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// What an `ota` command does, decided before the port is opened.
pub(super) enum Plan {
    Status,
    Abort,
    Upload { image: Vec<u8>, signature: Vec<u8> },
}

pub(super) fn prepare(args: &[String]) -> Result<Plan> {
    const USAGE: &str = "ota status | ota upload IMAGE SIGNATURE | ota abort";
    match args {
        [s] if s == "status" => Ok(Plan::Status),
        [s] if s == "abort" => Ok(Plan::Abort),
        [s, image, signature] if s == "upload" => {
            let image = std::fs::read(image)?;
            let signature = std::fs::read(signature)?;
            if image.len() < 24 || image[0] != 0xe9 {
                return Err("不是 ESP 应用镜像".into());
            }
            if signature.len() != 64 {
                return Err("签名必须是 64 字节原始 Ed25519 签名".into());
            }
            Ok(Plan::Upload { image, signature })
        }
        _ => Err(USAGE.into()),
    }
}

fn hello(port: &mut Port, rid: &mut u32) -> Result<(u64, u64)> {
    *rid = rid.checked_add(1).ok_or("请求号耗尽")?;
    let query = Request {
        v: 1,
        rid: *rid,
        op: "hello".into(),
        ..Default::default()
    };
    let response = exchange(port, &query)?;
    if response.status != 0 {
        return Err("无法读取设备启动号".into());
    }
    let hello = Hello::decode(response.body.as_slice())?;
    Ok((hello.boot_id, hello.op_seq_hwm))
}

fn report(op: &str, reply: &Response) -> Result<Value> {
    let status = status_name(reply.status)?;
    let mut output = json!({"v":reply.v, "rid":reply.rid, "status":status, "op":op});
    if reply.status == 0 {
        output["body"] = json!(OtaStatus::decode(reply.body.as_slice())?);
    } else {
        output["error_scope"] = json!(reply.error_scope);
    }
    Ok(output)
}

fn call(
    port: &mut Port,
    rid: &mut u32,
    op: &str,
    body: Vec<u8>,
    mutation: Option<tasks::Mutation>,
) -> Result<Response> {
    *rid = rid.checked_add(1).ok_or("请求号耗尽")?;
    exchange(
        port,
        &Request {
            v: 1,
            rid: *rid,
            op: op.into(),
            mutation,
            body,
        },
    )
}

pub(super) fn run(url: &str, plan: Plan) -> Result<i32> {
    let mut port = open_port(url)?;
    let mut rid = std::process::id();
    let tcp = matches!(port, Port::Tcp { .. });
    match plan {
        Plan::Status => {
            let reply = call(&mut port, &mut rid, "ota.status", Vec::new(), None)?;
            let out = report("ota.status", &reply)?;
            println!("{out}");
            Ok(i32::from(reply.status != 0))
        }
        Plan::Abort => {
            let m = mutation(&mut port, &mut rid, tcp)?;
            let reply = call(&mut port, &mut rid, "ota.abort", Vec::new(), Some(m))?;
            let out = report("ota.abort", &reply)?;
            println!("{out}");
            Ok(i32::from(reply.status != 0))
        }
        Plan::Upload { image, signature } => upload(&mut port, &mut rid, tcp, &image, &signature),
    }
}

fn mutation(port: &mut Port, rid: &mut u32, tcp: bool) -> Result<tasks::Mutation> {
    let var = if tcp {
        "SL_REMOTE_KEY_FILE"
    } else {
        "SL_DEPLOY_KEY_FILE"
    };
    let path = std::env::var_os(var).ok_or_else(|| format!("请设置 {var}"))?;
    let key = if tcp {
        Vec::new()
    } else {
        let key = std::fs::read(path)?;
        if key.len() != 32 {
            return Err("部署凭据长度无效".into());
        }
        key
    };
    let (boot, hwm) = hello(port, rid)?;
    Ok(tasks::Mutation {
        boot,
        seq: hwm.checked_add(1).ok_or("序号已耗尽")?,
        key,
    })
}

fn fail(port: &mut Port, rid: &mut u32, tcp: bool, step: &str, reply: &Response) -> Result<i32> {
    let mut out = report(step, reply)?;
    if let Ok(m) = mutation(port, rid, tcp) {
        if let Ok(r) = call(port, rid, "ota.abort", Vec::new(), Some(m)) {
            out["aborted"] = json!(r.status == 0);
        }
    }
    println!("{out}");
    Ok(if reply.status != 0 { 1 } else { 2 })
}

fn upload(
    port: &mut Port,
    rid: &mut u32,
    tcp: bool,
    image: &[u8],
    signature: &[u8],
) -> Result<i32> {
    let digest = sha256(image);
    let mut body = Vec::new();
    put_varint(&mut body, 8);
    put_varint(&mut body, image.len() as u64);
    put_bytes(&mut body, 2, &digest);
    put_bytes(&mut body, 3, signature);
    let m = mutation(port, rid, tcp)?;
    let reply = call(port, rid, "ota.begin", body, Some(m))?;
    if reply.status != 0 {
        let out = report("ota.begin", &reply)?;
        println!("{out}");
        return Ok(1);
    }
    let mut offset = 0usize;
    while offset < image.len() {
        let end = (offset + CHUNK).min(image.len());
        let mut body = Vec::new();
        put_varint(&mut body, 8);
        put_varint(&mut body, offset as u64);
        put_bytes(&mut body, 2, &image[offset..end]);
        let mut attempt = 0;
        loop {
            let m = mutation(port, rid, tcp)?;
            match call(port, rid, "ota.chunk", body.clone(), Some(m)) {
                Ok(reply) if reply.status == 0 => break,
                Ok(reply) => return fail(port, rid, tcp, "ota.chunk", &reply),
                Err(e) if attempt == 0 => {
                    // A lost acknowledgement is retried once; the device accepts an
                    // exact retransmission of the last chunk.
                    attempt += 1;
                    let _ = e;
                }
                Err(e) => return Err(e),
            }
        }
        offset = end;
    }
    let m = mutation(port, rid, tcp)?;
    let reply = call(port, rid, "ota.commit", Vec::new(), Some(m))?;
    if reply.status != 0 {
        return fail(port, rid, tcp, "ota.commit", &reply);
    }
    let mut out = report("ota.commit", &reply)?;
    out["sha256"] = json!(hex(&digest));
    out["bytes"] = json!(image.len());
    out["note"] = json!("设备将在约 1 秒后重启进入新槽位；重启后用 ota status 核对确认状态");
    println!("{out}");
    Ok(0)
}
