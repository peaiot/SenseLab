use super::*;

#[derive(Message)]
struct Query {
    #[prost(uint64, tag = "1")]
    boot_id: u64,
    #[prost(uint64, tag = "2")]
    after: u64,
}

#[derive(Message)]
struct Page {
    #[prost(uint64, tag = "1")]
    boot_id: u64,
    #[prost(uint64, tag = "2")]
    oldest: u64,
    #[prost(uint64, tag = "3")]
    newest: u64,
    #[prost(uint64, tag = "4")]
    next_after: u64,
    #[prost(message, repeated, tag = "5")]
    records: Vec<Record>,
}

#[derive(Message)]
struct Record {
    #[prost(uint32, tag = "1")]
    task_id: u32,
    #[prost(uint32, tag = "2")]
    run_id: u32,
    #[prost(uint32, tag = "3")]
    slot: u32,
    #[prost(uint64, tag = "4")]
    end_us: u64,
    #[prost(string, tag = "5")]
    status: String,
    #[prost(bytes, tag = "6")]
    tx: Vec<u8>,
    #[prost(bytes, tag = "7")]
    rx: Vec<u8>,
    #[prost(uint32, tag = "8")]
    rx_len: u32,
    #[prost(uint32, repeated, packed = "false", tag = "9")]
    registers: Vec<u32>,
    #[prost(uint32, tag = "10")]
    exception_code: u32,
}

pub(super) fn prepare(args: &[String]) -> Result<Vec<u8>> {
    match args {
        [] => Ok(Vec::new()),
        [boot, after] if boot.parse::<u64>()? != 0 => Ok(Query {
            boot_id: boot.parse()?,
            after: after.parse()?,
        }
        .encode_to_vec()),
        _ => Err(
            "用法 trace read 或 trace export FILE.json，可追加 BOOT_ID AFTER，启动号必须非零"
                .into(),
        ),
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

impl Record {
    fn valid(&self) -> bool {
        if !(1..=255).contains(&self.task_id)
            || self.run_id == 0
            || self.slot == 0
            || self.rx_len > 256
            || self.rx.len() != self.rx_len.min(32) as usize
            || !matches!(self.tx.len(), 0 | 8)
            || (self.status != "ok" && !self.registers.is_empty())
            || (self.status != "exception" && self.exception_code != 0)
        {
            return false;
        }
        match self.status.as_str() {
            "ok" => {
                self.tx.len() == 8
                    && self.rx.len() == 9
                    && self.rx[..2] == self.tx[..2]
                    && self.rx[2] == 4
                    && self.registers
                        == [
                            u32::from(u16::from_be_bytes([self.rx[3], self.rx[4]])),
                            u32::from(u16::from_be_bytes([self.rx[5], self.rx[6]])),
                        ]
            }
            "exception" => {
                self.tx.len() == 8
                    && self.rx.len() == 5
                    && self.rx[0] == self.tx[0]
                    && self.rx[1] == (self.tx[1] | 0x80)
                    && self.exception_code == u32::from(self.rx[2])
            }
            "skipped" => self.tx.is_empty() && self.rx.is_empty(),
            "timeout" => !self.tx.is_empty() || self.rx.is_empty(),
            "crc_error" | "invalid_response" => self.tx.len() == 8,
            _ => false,
        }
    }
}

fn decode_page(req: &Request, bytes: &[u8]) -> Result<(Page, Vec<Value>)> {
    let query = Query::decode(req.body.as_slice())?;
    let p = Page::decode(bytes)?;
    let lost = p.newest.saturating_sub(64);
    let after = if query.boot_id == 0 {
        lost
    } else {
        query.after
    };
    if p.boot_id == 0
        || (query.boot_id != 0 && query.boot_id != p.boot_id)
        || p.oldest != if p.newest == 0 { 0 } else { lost + 1 }
        || !(lost..=p.newest).contains(&after)
        || p.next_after != p.newest.min(after.saturating_add(2))
        || p.records.len() as u64 != p.next_after - after
    {
        return Err("设备轨迹游标或记录数不匹配".into());
    }
    let mut records = Vec::new();
    for (i, r) in p.records.iter().enumerate() {
        if !r.valid() {
            return Err("设备轨迹帧与解析结果不符".into());
        }
        records.push(json!({
            "position": (after + i as u64 + 1).to_string(), "task_id": r.task_id,
            "run_id": r.run_id, "slot": r.slot, "end_us": r.end_us,
            "status": r.status, "tx": hex(&r.tx), "rx": hex(&r.rx),
            "rx_len": r.rx_len, "truncated": r.rx_len > 32, "registers": r.registers,
            "exception_code": (r.status == "exception").then_some(r.exception_code),
        }));
    }
    Ok((p, records))
}

pub(super) fn parse(req: &Request, bytes: &[u8]) -> Result<Value> {
    let (p, records) = decode_page(req, bytes)?;
    Ok(
        json!({"boot_id": p.boot_id.to_string(), "oldest": p.oldest.to_string(),
        "newest": p.newest.to_string(), "next_after": p.next_after.to_string(),
        "records": records}),
    )
}

pub(super) fn export(path: &str, file: &str, mut req: Request) -> Result<i32> {
    req.op = "trace.read".into();
    let mut port = open_port(path)?;
    let mut read = |request: &Request| -> Result<(Page, Vec<Value>)> {
        let reply = exchange(&mut port, request)?;
        if reply.status != 0 {
            return Err(format!("轨迹导出失败，{}", status_name(reply.status)?).into());
        }
        decode_page(request, &reply.body)
    };
    // Freeze the first page's end. A later page can straddle this boundary.
    let (first, mut records) = read(&req)?;
    let start = first.next_after - records.len() as u64;
    let mut after = first.next_after;
    let mut latest = first.newest;
    while after < first.newest {
        req.rid += 1;
        req.body = Query {
            boot_id: first.boot_id,
            after,
        }
        .encode_to_vec();
        let (page, rows) = read(&req)?;
        if page.newest < latest {
            return Err("设备轨迹位置倒退".into());
        }
        latest = page.newest;
        records.extend(rows.into_iter().take((first.newest - after) as usize));
        after = page.next_after;
    }
    drop(port);
    let summary = json!({"boot_id":first.boot_id.to_string(), "after":start.to_string(),
        "next_after":first.newest.to_string(), "count":records.len()});
    let mut snapshot = summary.clone();
    snapshot["records"] = Value::Array(records);
    let data = serde_json::to_vec_pretty(&snapshot)?;
    let mut out = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(file)?;
    if let Err(err) = out.write_all(&data).and_then(|_| out.sync_all()) {
        std::fs::remove_file(file)?;
        return Err(err.into());
    }
    let mut body = summary;
    body["path"] = json!(file);
    println!("{}", json!({"status":"OK","body":body}));
    Ok(0)
}
