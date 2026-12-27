//! Only static, read-only routes. Imported material never participates in dispatch.
use serde::Serialize;
use serde_json::{json, Value};

#[derive(Serialize)]
struct Skill {
    id: &'static str,
    title: &'static str,
    usage: &'static str,
    guidance: &'static str,
    #[serde(skip)]
    route: Route,
}
enum Route {
    Offline(&'static [&'static str], usize, &'static [&'static str]),
    Device(&'static [&'static str]),
}
use Route::*;

const SKILLS: &[Skill] = &[
    Skill {
        id: "decode",
        title: "TH-100 应答解码",
        usage: "'<HEX>'",
        guidance: "仅适用 demo.th.v1 从站 1、FC04、地址 0 起两个寄存器。先核对 CRC 与字段质量。",
        route: Offline(&["decode"], 1, &["--profile", "demo.th.v1"]),
    },
    Skill {
        id: "replay",
        title: "离线批量复核",
        usage: "< responses.hex",
        guidance: "每行一帧，最多 64 帧。均值分别核对温湿度有效数。",
        route: Offline(&["replay", "--profile", "demo.th.v1"], 0, &[]),
    },
    Skill {
        id: "validate",
        title: "离线计划校验",
        usage: "PLAN.json",
        guidance:
            "按标准版 deploy 角色做本地校验，不授权也不暂存。其他板型用 task validate --sku。",
        route: Offline(&["task", "validate"], 1, &["--role", "deploy"]),
    },
    Skill {
        id: "inspect",
        title: "协议包检查",
        usage: "FILE.slpkg",
        guidance: "检查 SLPK 包结构，安装前另核对来源、手册与独立向量。",
        route: Offline(&["pkg", "inspect"], 1, &[]),
    },
    Skill {
        id: "identity",
        title: "设备身份",
        usage: "--target URI",
        guidance: "核对设备 ID、板型和启动号，防止跨设备比较。",
        route: Device(&["hello"]),
    },
    Skill {
        id: "sampling",
        title: "采样与串口诊断",
        usage: "--target URI",
        guidance: "按任务和运行号核对超时、CRC 错误、跳槽与最近窗口，累计计数不能代表当前故障。",
        route: Device(&["task", "diag"]),
    },
    Skill {
        id: "history",
        title: "历史窗口",
        usage: "--target URI",
        guidance: "读取最近一页，按运行号和序号区分窗口。翻页使用 history page LIMIT CURSOR。",
        route: Device(&["history", "page"]),
    },
    Skill {
        id: "trace",
        title: "串口轨迹",
        usage: "--target URI",
        guidance: "只读已有轨迹，不补发总线请求。区分请求、应答与异常码。",
        route: Device(&["trace", "read"]),
    },
    Skill {
        id: "mqtt",
        title: "MQTT 状态",
        usage: "--target URI",
        guidance: "核对联网、时间同步、发布和确认进度。服务器接收须另查服务端。",
        route: Device(&["network", "status"]),
    },
    Skill {
        id: "gaps",
        title: "补传缺口",
        usage: "--target URI",
        guidance: "区分等待补传和已丢失窗口。保留运行号与起止序号，不确认或清除缺口。",
        route: Device(&["network", "gaps"]),
    },
];

pub fn catalog() -> Value {
    json!({"skills":SKILLS})
}

pub const GUIDE: &str = include_str!("../skills/senselab/SKILL.md");

pub fn install(dir: &std::path::Path) -> std::io::Result<Value> {
    use std::{fs, io::Write};
    let folder = dir.join("senselab");
    fs::create_dir_all(&folder)?;
    let path = folder.join("SKILL.md");
    match fs::File::create_new(&path) {
        Ok(mut file) => {
            if let Err(e) = file
                .write_all(GUIDE.as_bytes())
                .and_then(|_| file.sync_all())
            {
                let _ = fs::remove_file(&path);
                return Err(e);
            }
        }
        Err(e)
            if e.kind() == std::io::ErrorKind::AlreadyExists
                && fs::read_to_string(&path)? == GUIDE => {}
        Err(e) => return Err(e),
    }
    Ok(json!({"skill":"senselab","path":path}))
}

pub fn dispatch(args: &[&str]) -> Result<i32, String> {
    if let ["install", dir] = args {
        let value = install(std::path::Path::new(dir))
            .map_err(|e| format!("安装失败，已有不同内容的文件不会被覆盖: {e}"))?;
        println!("{value}");
        return Ok(0);
    }
    if args == ["list"] {
        println!("{}", catalog());
        return Ok(0);
    }
    let [action, id, rest @ ..] = args else {
        return Err("用法: skill list | show ID | run ID ...".into());
    };
    let s = SKILLS
        .iter()
        .find(|s| s.id == *id)
        .ok_or("未知技能，请用 skill list 查询")?;
    if *action == "show" && rest.is_empty() {
        println!("{}", json!(s));
        return Ok(0);
    }
    let usage = || format!("用法: senselab skill run {} {}", id, s.usage);
    if *action != "run" {
        return Err(usage());
    }
    let mut cmd = vec![];
    match s.route {
        Offline(prefix, n, suffix) if rest.len() == n => {
            cmd.extend_from_slice(prefix);
            cmd.extend_from_slice(rest);
            cmd.extend_from_slice(suffix);
        }
        Device(route) => {
            let ["--target", uri] = rest else {
                return Err(usage());
            };
            if !uri.starts_with("usb://") && !uri.starts_with("tcp://") {
                return Err("须指定 usb:// 或 tcp:// 实机目标".into());
            }
            cmd.extend(["--target", *uri]);
            cmd.extend_from_slice(route);
        }
        _ => return Err(usage()),
    }
    Ok(crate::run_command(
        &cmd.into_iter().map(String::from).collect::<Vec<_>>(),
    ))
}
