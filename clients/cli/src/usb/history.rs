use super::*;

#[derive(Message)]
pub(super) struct Query {
    #[prost(uint64, tag = "1")]
    pub cursor: u64,
    #[prost(uint32, tag = "2")]
    pub limit: u32,
}

#[derive(Message, Serialize)]
pub(super) struct Page {
    #[prost(message, repeated, tag = "1")]
    windows: Vec<SampleWindow>,
    #[prost(uint64, tag = "2")]
    #[serde(serialize_with = "boot_string")]
    next_cursor: u64,
}

pub(super) fn valid(w: &SampleWindow) -> bool {
    w.run_id != 0
        && w.seq != 0
        && w.revision != 0
        && w.slots != 0
        && w.observed <= w.slots
        && w.fields.len() == 2
        && w.fields[0].name == "temp"
        && w.fields[1].name == "rh"
        && w.fields.iter().all(|f| {
            f.valid <= w.observed
                && matches!(
                    f.quality.as_str(),
                    "good" | "partial" | "insufficient" | "interrupted" | "invalid" | "stale"
                )
                && f.mean.is_none_or(|m| m.is_finite() && f.valid > 0)
                && f.mean.is_some() == matches!(f.quality.as_str(), "good" | "partial")
        })
}

pub(super) fn parse(req: &Request, data: &[u8]) -> Result<Page> {
    let q = Query::decode(req.body.as_slice())?;
    let page = Page::decode(data)?;
    if page.windows.len() > q.limit as usize
        || page.windows.iter().any(|w| !valid(w))
        || (page.windows.is_empty() && (q.cursor != 0 || page.next_cursor != 0))
        || (q.cursor != 0 && page.next_cursor >= q.cursor)
    {
        return Err("设备历史页无效或游标未前进".into());
    }
    Ok(page)
}

pub(super) fn export(path: &str, file: &str, mut req: Request, limit: usize) -> Result<i32> {
    let mut port = open_port(path)?;
    let mut out = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(file)?;
    let result = (|| -> Result<usize> {
        writeln!(out,"task_id,revision,run_id,seq,end_uptime_us,slots,observed,temp_valid,temp_quality,temp_mean,rh_valid,rh_quality,rh_mean,boot_id,utc_ms,uncertainty_ms")?;
        let mut cursor = 0;
        let mut seen = std::collections::HashSet::new();
        req.op = "sample.page".into();
        loop {
            req.body = Query {
                cursor,
                limit: (limit - seen.len()).min(2) as u32,
            }
            .encode_to_vec();
            let reply = exchange(&mut port, &req)?;
            if reply.status == 13 {
                return Err("GAP 读取期间历史已被覆盖".into());
            }
            if reply.status != 0 {
                return Err(format!("历史查询失败，状态码 {}", reply.status).into());
            }
            let page = parse(&req, &reply.body)?;
            for w in page.windows {
                if !seen.insert((w.run_id, w.seq)) {
                    return Err("历史窗口重复".into());
                }
                write!(
                    out,
                    "{},{},{},{},{},{},{}",
                    w.task_id, w.revision, w.run_id, w.seq, w.end_uptime_us, w.slots, w.observed
                )?;
                for f in w.fields {
                    write!(
                        out,
                        ",{},{},{}",
                        f.valid,
                        f.quality,
                        f.mean.map(|m| m.to_string()).unwrap_or_default()
                    )?;
                }
                writeln!(
                    out,
                    ",{},{},{}",
                    w.boot_id,
                    w.utc_ms.map(|v| v.to_string()).unwrap_or_default(),
                    w.uncertainty_ms
                )?;
            }
            cursor = page.next_cursor;
            if cursor == 0 || seen.len() == limit {
                break;
            }
            req.rid += 1;
        }
        out.sync_all()?;
        Ok(seen.len())
    })();
    if result.is_err() {
        std::fs::remove_file(file)?;
    }
    let count = result?;
    println!(
        "{}",
        json!({"status":"OK","body":{"windows":count,"path":file}})
    );
    Ok(0)
}
