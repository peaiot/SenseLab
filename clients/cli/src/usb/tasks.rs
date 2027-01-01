use super::*;
use serde::Deserialize;

#[derive(Message)]
pub(super) struct Mutation {
    #[prost(uint64, tag = "1")]
    pub(super) boot: u64,
    #[prost(uint64, tag = "2")]
    pub(super) seq: u64,
    #[prost(bytes, tag = "3")]
    pub(super) key: Vec<u8>,
}

#[derive(Message)]
struct Change {
    #[prost(uint32, tag = "1")]
    revision: u32,
    #[prost(bytes, tag = "2")]
    payload: Vec<u8>,
}

#[derive(Message)]
struct Staged {
    #[prost(bytes, tag = "1")]
    digest: Vec<u8>,
}

#[derive(Message)]
struct WindowProgress {
    #[prost(uint32, tag = "1")]
    seq: u32,
    #[prost(uint32, tag = "2")]
    observed: u32,
    #[prost(uint32, tag = "3")]
    valid_replies: u32,
    #[prost(uint32, tag = "4")]
    temp_valid: u32,
    #[prost(uint32, tag = "5")]
    rh_valid: u32,
}

impl WindowProgress {
    fn report(&self, task: &Diagnostics) -> Result<Value> {
        let width = task.window_slots;
        if !(1..=120).contains(&width)
            || !(1..=width).contains(&task.min_valid)
            || task.run_id == 0
            || (task.slots / width).checked_add(1) != Some(self.seq)
            || self.observed != task.slots % width
            || self.valid_replies > self.observed
            || self.valid_replies > task.valid_replies
            || task.valid_replies - self.valid_replies > task.slots - self.observed
            || self.temp_valid > self.valid_replies
            || self.rh_valid > self.valid_replies
        {
            return Err("设备当前窗口与任务计数不一致".into());
        }
        let remaining = width - self.observed;
        let field = |name: &str, valid: u32| {
            let needed = task.min_valid.saturating_sub(valid);
            json!({"name":name, "valid":valid, "rejected":self.valid_replies - valid,
                   "needed":needed, "can_reach_min":needed <= remaining})
        };
        Ok(json!({
            "seq": self.seq, "observed": self.observed, "remaining": remaining,
            "valid_replies": self.valid_replies, "missed": self.observed - self.valid_replies,
            "fields": [field("temp", self.temp_valid), field("rh", self.rh_valid)]
        }))
    }
}

#[derive(Message, Serialize)]
struct Diagnostics {
    #[prost(uint32, tag = "1")]
    task_id: u32,
    #[prost(uint32, tag = "2")]
    unit: u32,
    #[prost(uint32, tag = "3")]
    fc: u32,
    #[prost(uint32, tag = "4")]
    address: u32,
    #[prost(uint32, tag = "5")]
    period_ms: u32,
    #[prost(uint32, tag = "6")]
    timeout_ms: u32,
    #[prost(uint32, tag = "7")]
    window_slots: u32,
    #[prost(uint32, tag = "8")]
    min_valid: u32,
    #[prost(uint32, tag = "9")]
    run_id: u32,
    #[prost(uint32, tag = "10")]
    slots: u32,
    #[prost(uint32, tag = "11")]
    transactions: u32,
    #[prost(uint32, tag = "12")]
    valid_replies: u32,
    #[prost(uint32, tag = "13")]
    last_seq: u32,
    #[prost(uint32, tag = "14")]
    timeouts: u32,
    #[prost(uint32, tag = "15")]
    crc_errors: u32,
    #[prost(uint32, tag = "16")]
    exceptions: u32,
    #[prost(uint32, tag = "17")]
    exception_code: u32,
    #[prost(uint32, tag = "18")]
    invalid_responses: u32,
    #[prost(uint32, tag = "19")]
    skipped: u32,
    #[prost(uint32, tag = "20")]
    storage_errors: u32,
    #[prost(uint32, tag = "21")]
    max_lateness_ms: u32,
    #[prost(uint32, tag = "22")]
    bad_frames: u32,
    #[prost(string, tag = "23")]
    last_slot: String,
    #[prost(message, optional, tag = "24")]
    #[serde(skip)]
    window: Option<WindowProgress>,
}

#[derive(Message, Serialize)]
struct Group {
    #[prost(uint32, tag = "1")]
    active_revision: u32,
    #[prost(uint32, tag = "2")]
    candidate_revision: u32,
    #[prost(bytes, tag = "3")]
    candidate_digest: Vec<u8>,
    #[prost(uint32, tag = "4")]
    rollback_revision: u32,
    #[prost(bool, tag = "5")]
    deactivated: bool,
    #[prost(message, repeated, tag = "6")]
    tasks: Vec<Diagnostics>,
    #[prost(string, tag = "7")]
    fault: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Plan {
    revision: u32,
    tasks: Vec<Task>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Task {
    task_id: u8,
    unit: u8,
    fc: u8,
    address: u16,
    period_ms: u16,
    timeout_ms: u16,
    window_slots: u8,
    min_valid: u8,
}

fn hex(data: &[u8]) -> String {
    data.iter().map(|b| format!("{b:02x}")).collect()
}

pub(super) fn prepare(args: &[String], req: &mut Request) -> Result<&'static str> {
    let mut change = Change::default();
    // An explicit prefix prevents old clients from silently skipping this guard.
    let args = match args {
        [prefix, op, ..] if prefix == "checked" => {
            if !matches!(op.as_str(), "stage" | "activate" | "rollback")
                || std::env::var("SL_EXPECT_SESSION").is_err()
            {
                return Err("checked 需要绑定设备会话的任务变更".into());
            }
            &args[1..]
        }
        _ => args,
    };
    let op = match args {
        [cmd] if matches!(cmd.as_str(), "status" | "get" | "diag") => return Ok("task.get"),
        [cmd, file] if cmd == "stage" => {
            let plan: Plan = serde_json::from_reader(File::open(file)?)?;
            if !(1..=2).contains(&plan.tasks.len()) || plan.revision == 0 {
                return Err("任务组需要正修订号和 1–2 个任务".into());
            }
            change.revision = plan.revision;
            change.payload.extend(b"TH1");
            for t in plan.tasks {
                change.payload.extend([t.task_id,t.unit,t.fc]);
                for v in [t.address, t.period_ms, t.timeout_ms] {
                    change.payload.extend(v.to_le_bytes());
                }
                change.payload.extend([t.window_slots,t.min_valid]);
            }
            "task.stage"
        }
        [cmd,rev,digest] if cmd == "activate" => {
            change.revision = rev.parse()?;
            change.payload = crate::commands::parse_hex_bytes(digest)?;
            if change.payload.len() != 32 { return Err("需要 32 字节候选摘要".into()); }
            "task.activate"
        }
        [cmd,rev] if cmd=="deactivate" || cmd=="rollback" => {
            change.revision = rev.parse()?;
            if cmd=="deactivate" { "task.deactivate" } else { "task.rollback" }
        }
        _ => return Err("task status | stage FILE.json | activate CURRENT DIGEST | deactivate CURRENT | rollback CURRENT".into())
    };
    req.body = change.encode_to_vec();
    Ok(op)
}

pub(super) fn change(port: &mut Port, req: &mut Request) -> Result<Response> {
    let tcp = matches!(port, Port::Tcp { .. });
    if tcp && req.op.ends_with(".set") {
        return Err("网络设置仅允许本地 USB".into());
    }
    let var = if tcp {
        "SL_REMOTE_KEY_FILE"
    } else {
        "SL_DEPLOY_KEY_FILE"
    };
    let key_path =
        std::path::PathBuf::from(std::env::var_os(var).ok_or_else(|| format!("请设置 {var}"))?);
    let key = if tcp {
        Vec::new()
    } else {
        let key = std::fs::read(&key_path)?;
        if key.len() != 32 {
            return Err("部署凭据长度无效".into());
        }
        key
    };
    let query = Request {
        v: 1,
        rid: req.rid,
        op: "hello".into(),
        ..Default::default()
    };
    let response = exchange(port, &query)?;
    if response.status != 0 {
        return Err("无法读取设备启动号".into());
    }
    super::decode(&query, &response.body)?;
    let hello = Hello::decode(response.body.as_slice())?;
    if let Some(expected) = std::env::var_os("SL_EXPECT_SESSION") {
        let current = format!("{}:{}:{}:{}", hex(&hello.bridge_id), hello.boot_id,
                              hello.active_revision, hello.op_seq_hwm);
        if tcp || expected.to_str() != Some(current.as_str()) {
            return Err("设备、启动号、修订或操作序号已改变，拒绝写入".into());
        }
    }
    req.rid += 1;
    // Persist intent without the credential. Lost acknowledgements must reuse the
    // same boot, sequence and business payload, even after a CLI restart.
    let pending = key_path.with_extension(format!("{}.pending", hex(&hello.bridge_id)));
    let payload = if req.op.ends_with(".set") {
        hex(&network::fingerprint(&req.body))
    } else {
        hex(&req.body)
    };
    let intent = json!([hello.boot_id, req.op, payload]);
    let seq = match OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&pending)
    {
        Ok(mut f) => {
            let seq = hello.op_seq_hwm.checked_add(1).ok_or("序号已耗尽")?;
            serde_json::to_writer(&mut f, &json!([intent, seq]))?;
            f.sync_all()?;
            seq
        }
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
            let (previous, seq): (Value, u64) = serde_json::from_reader(File::open(&pending)?)?;
            if previous != intent {
                return Err(format!(
                    "存在未确认的变更，请先用 task status 核对并处理 {}",
                    pending.display()
                )
                .into());
            }
            seq
        }
        Err(e) => return Err(e.into()),
    };
    req.mutation = Some(Mutation {
        boot: hello.boot_id,
        seq,
        key,
    });
    let reply = exchange(port, req)?;
    if reply.status != 15 {
        std::fs::remove_file(pending)?;
    }
    Ok(reply)
}

pub(super) fn decode(op: &str, bytes: &[u8]) -> Result<Value> {
    match op {
        "task.get" => {
            let group = Group::decode(bytes)?;
            if group.tasks.len() > 2
                || (group.candidate_revision != 0 && group.candidate_digest.len() != 32)
            {
                return Err("设备任务组无效".into());
            }
            let mut value = json!(group);
            for (i, task) in group.tasks.iter().enumerate() {
                if let Some(progress) = &task.window {
                    value["tasks"][i]["window"] = progress.report(task)?;
                }
            }
            value["candidate_digest"] = json!(hex(&group.candidate_digest));
            Ok(value)
        }
        "task.stage" => {
            let digest = Staged::decode(bytes)?.digest;
            if digest.len() != 32 {
                return Err("候选摘要无效".into());
            }
            Ok(json!({"candidate_digest":hex(&digest)}))
        }
        _ => Ok(json!({"active_revision":Change::decode(bytes)?.revision})),
    }
}
