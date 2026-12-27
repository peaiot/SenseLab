//! Local-only transport for the POSIX realtime laboratory.
use serde_json::{json, Value};
use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::time::Duration;

pub enum Target {
    Local(PathBuf),
    Ble,
}

impl Target {
    pub fn open(url: &str) -> Result<Self, String> {
        if url == "sim+ble://greenhouse-live" {
            return Ok(Self::Ble);
        }
        if url != "sim://greenhouse-live" {
            return Err(format!("未知仿真目标 {url}"));
        }
        let base = std::env::var_os("SENSELAB_LAB_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("lab-runs/live"));
        Ok(Self::Local(base.join("greenhouse-live/endpoint.json")))
    }

    pub fn query(&self, method: &str, body: Value) -> Result<Value, String> {
        self.request(json!({"op": method, "body": body}), "observe")
    }

    fn request(&self, mut req: Value, role: &str) -> Result<Value, String> {
        req["v"] = json!(1);
        req["rid"] = json!(1);
        let response = match self {
            Self::Local(endpoint) => Self::local(endpoint, req, role)?,
            Self::Ble => {
                if role != "observe" {
                    return Err("BLE 仿真 CLI 仅支持只读查询".into());
                }
                crate::ble::exchange(&req).map_err(|e| e.to_string())?
            }
        };
        if response["rid"] != 1 || response["v"] != 1 {
            return Err("仿真响应信封无效".into());
        }
        Ok(response)
    }

    fn local(endpoint: &std::path::Path, mut req: Value, role: &str) -> Result<Value, String> {
        let data: Value = serde_json::from_slice(
            &fs::read(endpoint).map_err(|e| format!("仿真端点不可用: {e}"))?,
        )
        .map_err(|e| e.to_string())?;
        let path = data["socket"].as_str().ok_or("缺少本地 socket")?;
        if role != "observe" {
            let key = if role == "deploy" {
                "deploy_token"
            } else {
                "token"
            };
            req["token"] = data[key].clone();
        }
        let mut socket = UnixStream::connect(path).map_err(|e| e.to_string())?;
        let deadline = Some(Duration::from_secs(10));
        socket
            .set_read_timeout(deadline)
            .map_err(|e| e.to_string())?;
        socket
            .set_write_timeout(deadline)
            .map_err(|e| e.to_string())?;
        writeln!(socket, "{req}").map_err(|e| e.to_string())?;
        let mut line = String::new();
        BufReader::new(socket.take(1024 * 1024))
            .read_line(&mut line)
            .map_err(|e| e.to_string())?;
        serde_json::from_str(&line).map_err(|e| e.to_string())
    }

    fn execute(&self, args: &[String]) -> Result<i32, String> {
        let mut it = args.iter().map(String::as_str);
        let command = it.next().ok_or("缺少命令")?;
        if command == "rpc" {
            let Self::Local(endpoint) = self else {
                return Err("rpc 请使用 sim://greenhouse-live 并指定 --transport".into());
            };
            return crate::rpc::run(endpoint, &args[1..]).map_err(|err| err.to_string());
        }
        let mut body = json!({});
        let method = match command {
            "hello" => "hello".into(),
            "capabilities" => "system.capabilities".into(),
            "describe" => {
                body["method"] = json!(it.next().ok_or("缺少方法名")?);
                "system.describe".into()
            }
            "discovery" => {
                let action = it.next().ok_or("缺少调查操作")?;
                match action {
                    "inspect" | "start" | "cancel" => {
                        let path = it.next().ok_or("缺少样本、调查计划或启动回执文件")?;
                        let input: Value =
                            serde_json::from_slice(&fs::read(path).map_err(|e| e.to_string())?)
                                .map_err(|e| e.to_string())?;
                        match action {
                            "inspect" => body["sample"] = input,
                            "start" => body["plan"] = input,
                            _ => {
                                body["discovery_id"] = input["body"]["discovery_id"].clone();
                                body["cancel_token"] = input["body"]["cancel_token"].clone();
                            }
                        }
                    }
                    "get" | "revoke" => {
                        body["discovery_id"] = json!(it.next().ok_or("缺少 discovery_id")?);
                    }
                    _ => return Err("未知调查操作".into()),
                }
                format!("discovery.{action}")
            }
            "task" | "job" | "result" | "trace" | "device" | "rtu" | "port" => {
                let action = it.next().ok_or("缺少操作")?;
                match (command, action) {
                    ("job", "start") | ("task", "validate" | "stage") => {
                        let path = it.next().ok_or("缺少计划文件")?;
                        body["plan"] =
                            serde_json::from_slice(&fs::read(path).map_err(|e| e.to_string())?)
                                .map_err(|e| e.to_string())?;
                    }
                    ("job", "get" | "cancel") | ("result", "ack" | "release" | "read") => {
                        body["job_id"] = json!(it.next().ok_or("缺少 job_id")?);
                    }
                    (
                        "task",
                        "activate" | "status" | "record" | "delivery" | "gaps" | "rollback"
                        | "deactivate",
                    ) => {
                        body["task_id"] = json!(it.next().ok_or("缺少 task_id")?);
                    }
                    ("rtu", "read") | ("port", "close") => {
                        body["lease"] = json!(it.next().ok_or("缺少租约")?);
                    }
                    ("device" | "trace", "read") | ("port", "open") => {}
                    _ => return Err("未知仿真操作".into()),
                }
                format!("{command}.{action}")
            }
            "mcp" if it.next() == Some("--stdio") && it.next().is_none() => {
                return Ok(crate::mcp::run_live_stdio(self));
            }
            _ => return Err("未知仿真命令".into()),
        };
        let mut req = json!({"op": method});
        let mut role = "observe";
        while let Some(flag) = it.next() {
            let v = it.next().ok_or("参数缺少值")?;
            match flag {
                "--role" if matches!(v, "acquire" | "observe" | "deploy") => role = v,
                "--run" | "--seq" => {
                    let key = if flag == "--run" { "run_id" } else { "seq" };
                    body[key] = json!(v.parse::<u32>().map_err(|e| e.to_string())?);
                }
                "--digest" => body["digest"] = json!(v),
                "--revision" | "--expect" => {
                    let key = if flag == "--expect" {
                        "expected_revision"
                    } else {
                        "revision"
                    };
                    body[key] = json!(v.parse::<u32>().map_err(|e| e.to_string())?);
                }
                "--boot" => req["expected_boot"] = json!(v),
                "--op-seq" => req["op_seq"] = json!(v.parse::<u64>().map_err(|e| e.to_string())?),
                "--after" | "--limit" | "--ack" => {
                    let k = match flag {
                        "--after" => "after_seq",
                        "--limit" => "limit",
                        _ => "seq",
                    };
                    body[k] = json!(v.parse::<u64>().map_err(|e| e.to_string())?);
                }
                "--client" => body["client"] = json!(v),
                _ => return Err(format!("未知选项 {flag}")),
            }
        }
        req["body"] = body;
        let reply = self.request(req, role)?;
        println!("{reply}");
        Ok(if reply["status"] == "OK" { 0 } else { 1 })
    }
}

pub fn run(args: &[String]) -> i32 {
    let result = args
        .split_first()
        .ok_or_else(|| "缺少目标地址".to_string())
        .and_then(|(url, args)| Target::open(url)?.execute(args));
    result.unwrap_or_else(|err| {
        eprintln!("{err}");
        2
    })
}
