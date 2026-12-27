//! One local RPC process owns one management session until EOF or disconnect.
use serde_json::{json, Value};
use std::io::{self, BufRead, BufReader, Read, Write};
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::time::Duration;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
const MAX_REPLY: u64 = 128 * 1024;

enum Framing {
    Usb,
    Ble((u16, usize)),
    Remote,
}

impl Framing {
    fn call(&self, socket: &mut UnixStream, request: &Value) -> Result<Value> {
        let response: Value = match self {
            Self::Ble(limits) => crate::ble::transaction(socket, *limits, request)?,
            Self::Usb => {
                let payload = serde_json::to_vec(request)?;
                if payload.len() as u64 > MAX_REPLY {
                    return Err("LINK_LIMIT".into());
                }
                socket.write_all(&(payload.len() as u32).to_le_bytes())?;
                socket.write_all(&payload)?;
                let mut header = [0; 4];
                socket.read_exact(&mut header)?;
                let size = u32::from_le_bytes(header);
                if !(1..=MAX_REPLY).contains(&u64::from(size)) {
                    return Err("LINK_LIMIT".into());
                }
                let mut bytes = vec![0; size as usize];
                socket.read_exact(&mut bytes)?;
                serde_json::from_slice(&bytes)?
            }
            Self::Remote => {
                writeln!(socket, "{request}")?;
                let mut reply = String::new();
                BufReader::new(socket.take(MAX_REPLY)).read_line(&mut reply)?;
                if !reply.ends_with('\n') {
                    return Err("远程仿真响应不完整".into());
                }
                serde_json::from_str(&reply)?
            }
        };
        if response["rid"] != request["rid"] || response["v"] != 1 {
            return Err("管理响应信封无效".into());
        }
        Ok(response)
    }
}

pub fn run(endpoint: &Path, args: &[String]) -> Result<i32> {
    let mut role = "observe";
    let mut transport = "";
    let mut stdio = false;
    let mut args = args.iter().map(String::as_str);
    while let Some(flag) = args.next() {
        match flag {
            "--stdio" => stdio = true,
            "--role" => role = args.next().ok_or("缺少角色")?,
            "--transport" => transport = args.next().ok_or("缺少链路")?,
            _ => return Err("未知 rpc 参数".into()),
        }
    }
    if !stdio || !matches!(transport, "usb" | "ble" | "remote") {
        return Err("需要 --stdio --transport usb|ble|remote".into());
    }
    let data: Value = serde_json::from_slice(&std::fs::read(endpoint)?)?;
    let mut open = json!({"v":1, "rid":0, "op":"session.open", "body":{"role":role},
                          "expected_boot":data["boot_id"]});
    match role {
        "observe" => {}
        "acquire" => open["token"] = data["token"].clone(),
        "deploy" => open["token"] = data["deploy_token"].clone(),
        _ => return Err("无效角色".into()),
    }
    let path = data["channels"][transport].as_str().ok_or("缺少实验链路")?;
    let mut socket = UnixStream::connect(path)?;
    let timeout = Some(Duration::from_secs(10));
    socket.set_read_timeout(timeout)?;
    socket.set_write_timeout(timeout)?;
    let framing = match transport {
        "usb" => Framing::Usb,
        "ble" => Framing::Ble(crate::ble::read_preface(&mut socket)?),
        _ => Framing::Remote,
    };
    let reply = framing.call(&mut socket, &open)?;
    let mut out = io::stdout().lock();
    writeln!(out, "{reply}")?;
    out.flush()?;
    if reply["status"] != "OK" {
        return Ok(1);
    }
    let mut code = 0;
    for line in io::stdin().lock().lines() {
        let req: Value = serde_json::from_str(&line?)?;
        if !req["rid"].is_u64() || req.get("token").is_some() {
            return Err("请求需指定 rid，角色由会话确定".into());
        }
        let reply = framing.call(&mut socket, &req)?;
        writeln!(out, "{reply}")?;
        out.flush()?;
        if reply["status"] != "OK" {
            code = 1;
        } else if req["op"] == "session.close" {
            break;
        }
    }
    Ok(code)
}
