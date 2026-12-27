use super::*;
use std::net::{SocketAddrV4, TcpStream};
use std::os::fd::OwnedFd;

pub(super) enum Port {
    Serial(Flock<File>),
    Tcp {
        file: File,
        key: Option<[u8; 32]>,
        challenge: Vec<u8>,
        seq: u64,
    },
}

pub(super) fn open_port(url: &str) -> Result<Port> {
    if let Some(path) = url
        .strip_prefix("usb://")
        .filter(|s| s.starts_with("/dev/"))
    {
        return Ok(Port::Serial(serial(path)?));
    }
    let addr: SocketAddrV4 = url.strip_prefix("tcp://").ok_or("无效目标")?.parse()?;
    if !addr.ip().is_private() || addr.port() == 0 {
        return Err("请指定私网 IPv4 和端口".into());
    }
    let io = TcpStream::connect_timeout(&addr.into(), Duration::from_secs(4))?;
    io.set_write_timeout(Some(Duration::from_secs(2)))?;
    io.set_nodelay(true)?;
    let key = std::env::var_os("SL_REMOTE_KEY_FILE")
        .map(|path| -> Result<[u8; 32]> {
            std::fs::read(path)?
                .try_into()
                .map_err(|_| "配对凭据需为 32 字节".into())
        })
        .transpose()?;
    let mut port = Port::Tcp {
        file: File::from(OwnedFd::from(io)),
        key,
        challenge: vec![],
        seq: 0,
    };
    if key.is_some() {
        let request = Request {
            v: 1,
            rid: 1,
            op: "hello".into(),
            ..Default::default()
        };
        let response = exchange(&mut port, &request)?;
        if response.status != 0 {
            return Err("无法获取配对挑战".into());
        }
        decode(&request, &response.body)?;
        let hello = Hello::decode(response.body.as_slice())?;
        if hello.challenge.len() != 24 {
            return Err("设备不支持远程配对".into());
        }
        if let Port::Tcp { challenge, .. } = &mut port {
            *challenge = hello.challenge;
        }
    }
    Ok(port)
}

impl Port {
    pub(super) fn file(&mut self) -> &mut File {
        match self {
            Self::Serial(f) => f,
            Self::Tcp { file, .. } => file,
        }
    }
    pub(super) fn encode(&mut self, req: &Request) -> Result<Vec<u8>> {
        let mut data = req.encode_to_vec();
        if let Self::Tcp {
            key,
            challenge,
            seq,
            ..
        } = self
        {
            if req.op.ends_with(".set")
                || req.op == "sample.next"
                || req.mutation.as_ref().is_some_and(|m| !m.key.is_empty())
            {
                return Err("此操作仅支持 USB".into());
            }
            if !matches!(
                req.op.as_str(),
                "hello" | "system.status" | "system.describe" | "system.capabilities"
            ) {
                let key = key.as_ref().ok_or("请设置 SL_REMOTE_KEY_FILE")?;
                *seq = seq.checked_add(1).ok_or("请重新连接")?;
                let mut msg = challenge.clone();
                msg.extend(seq.to_le_bytes());
                msg.extend(&data);
                let mut mac = [0u8; 32];
                extern "C" {
                    fn crypto_blake2b_keyed(
                        out: *mut u8,
                        len: usize,
                        key: *const u8,
                        klen: usize,
                        msg: *const u8,
                        n: usize,
                    );
                }
                // SAFETY: exact lengths of disjoint buffers, synchronous call.
                unsafe {
                    crypto_blake2b_keyed(
                        mac.as_mut_ptr(),
                        32,
                        key.as_ptr(),
                        32,
                        msg.as_ptr(),
                        msg.len(),
                    )
                };
                data.extend([50, 32]);
                data.extend(mac);
            }
        }
        Ok(data)
    }
}

const READS: &[(&str, &str)] = &[
    ("hello", "hello"),
    ("status", "system.status"),
    ("capabilities", "system.capabilities"),
    ("tasks", "task.get"),
    ("network", "network.status"),
    ("subnetra", "net.subnetra.status"),
    ("history", "sample.page"),
    ("trace", "trace.read"),
];

fn read(url: &str, name: &str, args: &Value) -> Result<Value> {
    let op = READS
        .iter()
        .find(|(n, _)| name == format!("senselab_{n}"))
        .ok_or("不支持的只读工具")?
        .1;
    if !args.is_null() && !args.as_object().is_some_and(|o| o.is_empty()) {
        return Err("本工具不接受参数".into());
    }
    let mut port = open_port(url)?;
    let mut req = Request {
        v: 1,
        rid: 2,
        op: op.into(),
        ..Default::default()
    };
    if op == "sample.page" {
        req.body = history::Query {
            cursor: 0,
            limit: 2,
        }
        .encode_to_vec();
    }
    if op == "trace.read" {
        req.body = trace::prepare(&[])?;
    }
    let reply = exchange(&mut port, &req)?;
    if reply.status != 0 {
        return Err(status_name(reply.status)?.into());
    }
    decode(&req, &reply.body)
}

pub(super) fn mcp(url: &str) -> i32 {
    crate::mcp::serve(|msg| {
        let id = msg.get("id")?;
        let result = match msg["method"].as_str()? {
            "tools/list" => json!({"tools":READS.iter().map(|(name,op)|json!({
                "name":format!("senselab_{name}"),"description":format!("只读查询 {op}"),
                "inputSchema":{"type":"object","additionalProperties":false}
            })).collect::<Vec<_>>()}),
            "tools/call" => {
                let params = &msg["params"];
                match read(
                    url,
                    params["name"].as_str().unwrap_or(""),
                    &params["arguments"],
                ) {
                    Ok(data) => {
                        json!({"structuredContent":data,"content":[{"type":"text","text":data.to_string()}],"isError":false})
                    }
                    Err(e) => {
                        json!({"content":[{"type":"text","text":e.to_string()}],"isError":true})
                    }
                }
            }
            _ => return crate::mcp::handle_message(msg),
        };
        Some(json!({"jsonrpc":"2.0","id":id,"result":result}))
    })
}

#[derive(Message)]
struct Lease {
    #[prost(string, tag = "1")]
    port: String,
    #[prost(string, tag = "2")]
    reason: String,
    #[prost(uint32, tag = "3")]
    revision: u32,
    #[prost(uint32, tag = "4")]
    duration_ms: u32,
}

// The lease is bound to this stream. It cannot be transferred between invocations.
pub(super) fn hold(url: &str, revision: u32, duration_ms: u32) -> Result<i32> {
    if !(1..=1_800_000).contains(&duration_ms) {
        return Err("租期超出范围".into());
    }
    let mut port = open_port(url)?;
    let lease = Lease {
        port: "uart1".into(),
        reason: "scheduled service".into(),
        revision,
        duration_ms,
    };
    let mut req = Request {
        v: 1,
        rid: 2,
        op: "maintenance.request".into(),
        body: lease.encode_to_vec(),
        ..Default::default()
    };
    let reply = tasks::change(&mut port, &mut req)?;
    if reply.status != 0
        || reply.replayed
        || !network::Accepted::decode(reply.body.as_slice())?.accepted
    {
        return Err(format!("无法确认当前连接持有租约 {}", status_name(reply.status)?).into());
    }
    let end = Instant::now() + Duration::from_millis(duration_ms.into());
    while Instant::now() < end {
        std::thread::sleep(
            end.saturating_duration_since(Instant::now())
                .min(Duration::from_secs(1)),
        );
        if Instant::now() >= end {
            break;
        }
        req.rid += 1;
        let query = Request {
            v: 1,
            rid: req.rid,
            op: "hello".into(),
            ..Default::default()
        };
        let reply = exchange(&mut port, &query)?;
        if reply.status != 0 || Hello::decode(reply.body.as_slice())?.mode != 2 {
            return Err("维护租约已结束".into());
        }
    }
    drop(port);
    println!(
        "{}",
        json!({"status":"OK","body":{"duration_ms":duration_ms,"revision":revision}})
    );
    Ok(0)
}
