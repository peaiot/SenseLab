//! Ship the same host tools in the standalone binary and in the source tree.
use serde_json::{json, Value};
use std::process::{Command, Stdio};

fn command(mode: &str, args: &[&str]) -> Result<Command, &'static str> {
    let mut script = String::from(
        "import sys, types, json\n\
         def load(name, source):\n    mod=types.ModuleType(name)\n    sys.modules[name]=mod\n    mod.__file__='/embedded/tools/'+name+'.py'\n    exec(compile(source,mod.__file__,'exec'),mod.__dict__)\n",
    );
    for (name, source) in [
        ("mcp_lab", include_str!("../../../tools/mcp_lab.py")),
        ("manual_api", include_str!("../../../tools/manual_api.py")),
        ("meter", include_str!("../../../tools/meter.py")),
        (
            "private_meter",
            include_str!("../../../tools/private_meter.py"),
        ),
        ("commission", include_str!("../../../tools/commission.py")),
    ] {
        script.push_str(&format!("load('{name}',{})\n", json!(source)));
    }
    script.push_str(&format!(
        "import mcp_lab as lab\nlab.EMBEDDED_MANUAL={}\n",
        json!(include_str!("../../../fixtures/protocol/manual.json"))
    ));
    script.push_str(
        r#"try:
    mode=sys.argv.pop(1)
    sys.argv[0]='senselab '+mode
    sys.exit(sys.modules[mode].main())
except lab.Rejected as e:
    sys.exit(json.dumps({'error':str(e)}))
except Exception:
    sys.exit('{"error":"invalid_input_or_transport"}')
"#,
    );
    let mut cmd = Command::new("python3");
    cmd.env_clear();
    for key in [
        "PATH",
        "HOME",
        "LANG",
        "TMPDIR",
        "LC_ALL",
        "SL_DEPLOY_KEY_FILE",
        "SL_PDF_API_URL",
        "SL_PDF_API_KEY",
        "SL_PDF_MODEL",
        "ANTHROPIC_BASE_URL",
        "ANTHROPIC_API_KEY",
        "ANTHROPIC_AUTH_TOKEN",
    ] {
        if (key == "SL_DEPLOY_KEY_FILE" && mode != "commission")
            || (key.starts_with("ANTHROPIC_") && !args.contains(&"--model"))
            || (key.starts_with("SL_PDF_") && !args.contains(&"--send-pdf"))
        {
            continue;
        }
        if let Some(value) = std::env::var_os(key) {
            cmd.env(key, value);
        }
    }
    cmd.args(["-I", "-X", "utf8", "-c", &script, mode])
        .args(args)
        .arg("--cli")
        .arg(std::env::current_exe().map_err(|_| "cli_path")?);
    Ok(cmd)
}

pub fn run(mode: &str, args: &[&str]) -> i32 {
    use std::os::unix::process::CommandExt;
    if let Ok(mut cmd) = command(mode, args) {
        let _ = cmd.exec();
    }
    eprintln!("{}", json!({"error":"python3_required"}));
    2
}

pub struct Snapshot(Value);
impl Snapshot {
    // A startup-only preview. Never pass a deployment credential or approval.
    pub fn preview(args: &[&str]) -> Result<Self, &'static str> {
        if args.len() != 10
            || !args.chunks_exact(2).all(|p| {
                matches!(
                    p[0],
                    "--usb" | "--manual" | "--task" | "--unit" | "--period-ms"
                ) && !p[1].starts_with('-')
            })
        {
            return Err("invalid_preview_options");
        }
        let out = command("commission", args)?
            .env_remove("SL_DEPLOY_KEY_FILE")
            .stdin(Stdio::null())
            .output()
            .map_err(|_| "python3_required")?;
        let data: Value = serde_json::from_slice(&out.stdout).map_err(|_| "preview_failed")?;
        if !out.status.success() {
            return Err("preview_failed");
        }
        let periods = |v: &Value| {
            v.as_array()
                .into_iter()
                .flatten()
                .map(|t| t["period_ms"].clone())
                .collect::<Vec<_>>()
        };
        Ok(Self(
            json!({"preview":{"beforeMs":periods(&data["before"]),"trialMs":periods(&data["plan"]["tasks"]),"write":false}}),
        ))
    }

    // Only the local operator selects files, once, before accepting any RPC.
    pub fn open(args: &[&str]) -> Result<Self, &'static str> {
        if args.is_empty()
            || args.len() % 2 != 0
            || !args.chunks_exact(2).all(|p| {
                matches!(
                    p[0],
                    "--manual"
                        | "--register"
                        | "--samples"
                        | "--label"
                        | "--unit"
                        | "--private"
                        | "--frames"
                        | "--tolerance"
                ) && !p[1].starts_with('-')
            })
        {
            return Err("invalid_meter_options");
        }
        let out = command("meter", args)?
            .stdin(Stdio::null())
            .output()
            .map_err(|_| "python3_required")?;
        let data: Value = serde_json::from_slice(&out.stdout).map_err(|_| "meter_input_failed")?;
        if !out.status.success() && data["fit"]["decision"].is_null() {
            return Err("meter_analysis_failed");
        }
        Ok(Self(data))
    }

    pub fn handle(&self, msg: &Value) -> Option<Value> {
        let id = msg.get("id")?;
        let entries = if self.0.get("catalog").is_some() {
            vec![(
                "senselab_meter_catalog",
                "读取已选寄存器表中的字段与页码。",
            )]
        } else if self.0.get("preview").is_some() {
            vec![(
                "senselab_meter_preview",
                "查看本地已核准预览的周期差异。只读，无法部署。",
            )]
        } else {
            vec![
                (
                    "senselab_meter_diagnose",
                    "检查已选样本的候选、歧义与修正结果。",
                ),
                (
                    "senselab_meter_summary",
                    "读取已选样本的有效数、均值及异常行号。",
                ),
                (
                    "senselab_meter_descriptor",
                    "读取已选手册或样本生成的结构化协议，包含字段定义。",
                ),
            ]
        };
        if msg["method"] == "tools/list" {
            let mut reply = crate::mcp::handle_message(msg)?;
            for (name, desc) in entries {
                reply["result"]["tools"]
                    .as_array_mut()?
                    .push(json!({"name":name,"description":desc,
                    "inputSchema":{"type":"object","properties":{},"additionalProperties":false}}));
            }
            return Some(reply);
        }
        let name = msg["params"]["name"].as_str()?;
        if msg["method"] != "tools/call" || !name.starts_with("senselab_meter_") {
            return None;
        }
        let a = &msg["params"]["arguments"];
        let data = if !entries.iter().any(|(n, _)| *n == name)
            || (msg["params"].get("arguments").is_some() && a != &json!({}))
        {
            Value::Null
        } else {
            match name {
                "senselab_meter_diagnose" => {
                    let mut v = json!({});
                    for k in ["fit", "corrected"] {
                        if let Some(item) = self.0.get(k) {
                            v[k] = item.clone();
                        }
                    }
                    v
                }
                "senselab_meter_catalog" => self.0["catalog"].clone(),
                "senselab_meter_preview" => self.0["preview"].clone(),
                "senselab_meter_summary" => self.0["summary"].clone(),
                "senselab_meter_descriptor" => self.0["descriptor"].clone(),
                _ => Value::Null,
            }
        };
        let result = if data.is_null() {
            json!({"ok":false,"error":"unavailable_or_invalid_arguments"})
        } else {
            json!({"ok":true,"data":data})
        };
        Some(
            json!({"jsonrpc":"2.0","id":id,"result":{"structuredContent":result,"isError":data.is_null(),
            "content":[{"type":"text","text":result.to_string()}]}}),
        )
    }
}
