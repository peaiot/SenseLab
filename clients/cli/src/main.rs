#[cfg(unix)]
mod ble;
mod commands;
mod ffi;
mod mcp;
#[cfg(unix)]
mod meter;
mod skills;
mod library;
mod protocol;
mod replay;
#[cfg(unix)]
mod live;
#[cfg(unix)]
mod rpc;
#[cfg(unix)]
mod usb;

use std::env;
use std::path::Path;
use std::process;

use serde_json::json;

use crate::ffi::DeviceFlags;

fn print_usage() {
    eprintln!(
        "senselab {} (静态链接公共 C17 基础库)\n\
用法:\n\
  senselab --version | [--json] doctor\n\
  senselab skill list | skill show ID | skill run ID [参数] | skill install SKILLS_DIR\n\
  senselab <kb|memory> list | show ID | search QUERY | remove ID | export FILE | restore FILE\n\
  senselab kb import ID FILE|-    senselab memory put ID TEXT|-\n\
  senselab capabilities [--sku sl485-std|sl485-pro|sl485-lite] [--role observe|acquire|maintain|deploy|admin] [--sim 0|1] [--power 0|1] [--link 0|1] [--busy 0|1]\n\
  senselab describe <method>\n\
  senselab task validate <plan.json> [--sku ...] [--role ...] [--busy 0|1]\n\
  senselab replay --profile demo.th.v1 < responses.hex\n\
  senselab decode <hex> [--unit 1] [--fc 4] [--address 0] [--count 2] [--profile demo.th.v1]\n\
  senselab pkg inspect <file.slpkg>\n\
  senselab meter --manual FILE [--send-pdf] [--unit N] | --samples CSV --label UNIT | --private FILE --frames FILE\n\
  senselab commission --usb PORT --manual TABLE --task ID --unit N --period-ms MS [--approve HASH]\n\
  senselab protocol draft | validate FILE | header FILE | analyze FILE UNIT\n\
  senselab mcp --stdio [--meter OFFLINE_OPTIONS | --meter-plan PREVIEW_OPTIONS | --frames FILE [--allow-details] [--allow-evidence]]\n\
  senselab --target usb:///dev/<port> <hello|capabilities|status|describe METHOD|rtu read|trace read [BOOT_ID AFTER]|trace export FILE.json [BOOT_ID AFTER]|history [RUN SEQ | page [LIMIT [CURSOR]] | export FILE.csv [LIMIT]]>\n\
  senselab --target tcp://IP:7485 <hello|capabilities|status|describe METHOD|task|network status|history|trace|subnetra status|maintenance hold REV MS|mcp --stdio>\n\
  senselab --target usb:///dev/<port> subnetra <save FILE.json|status|off>\n\
  senselab --target usb:///dev/<port> network <status|gaps|set WIFI.json SERVER.json|save WIFI.json SERVER.json|off>\n\
  senselab --target <usb:///dev/PORT|tcp://IP:7485> ota <status|upload IMAGE SIGNATURE|abort>
  senselab --target usb:///dev/<port> ble <status|pair [SECONDS]|clear>
\
  senselab --target usb:///dev/<port> task <status|stage FILE.json|activate CURRENT DIGEST|deactivate CURRENT|rollback CURRENT>\n\
  senselab --target sim://greenhouse-live <hello|capabilities|describe|port|rtu|device|trace|discovery|job|result|task|mcp> ...\n\
  senselab --target sim://greenhouse-live rpc --stdio --transport <usb|ble|remote> [--role observe|acquire|deploy]\n\
  senselab --target sim+ble://greenhouse-live <hello|job get|result read> ...",
        env!("CARGO_PKG_VERSION")
    );
}

fn parse_bool_flag(v: &str) -> Result<bool, String> {
    match v {
        "1" | "true" | "yes" => Ok(true),
        "0" | "false" | "no" => Ok(false),
        _ => Err(format!("无效布尔参数: {v}")),
    }
}

fn run(args: &[String]) -> i32 {
    if args.is_empty() || matches!(args[0].as_str(), "-h" | "--help" | "help") {
        print_usage();
        return if args.is_empty() { 2 } else { 0 };
    }

    let words: Vec<_> = args.iter().map(String::as_str).collect();
    let local = match words.as_slice() {
        ["--version"] | ["-V"] => Ok(json!({"version":env!("CARGO_PKG_VERSION")})),
        ["doctor"] | ["--json", "doctor"] => library::doctor(),
        [kind @ ("kb" | "memory"), rest @ ..] => library::execute(kind, rest),
        #[cfg(unix)]
        [mode @ ("meter" | "commission"), rest @ ..] => return meter::run(mode, rest),
        ["protocol", rest @ ..] => protocol::run(rest).map_err(Into::into),
        ["skill", rest @ ..] => match skills::dispatch(rest) {
            Ok(code) => return code,
            Err(err) => Err(err.into()),
        },
        _ => return run_command(args),
    };
    match local {
        Ok(value) => { println!("{value}"); 0 }
        Err(err) => { eprintln!("{}", json!({"error":err.to_string()})); 2 }
    }
}

fn run_command(args: &[String]) -> i32 {
    match args[0].as_str() {
        #[cfg(unix)]
        "--target"
            if args
                .get(1)
                .is_some_and(|s| s.starts_with("usb://") || s.starts_with("tcp://")) =>
        {
            usb::run(&args[1], &args[2..])
        }
        #[cfg(unix)]
        "--target" => live::run(&args[1..]),
        "capabilities" => {
            let mut sku = "sl485-std".to_string();
            let mut role = "observe".to_string();
            let mut flags = DeviceFlags::default();
            let mut i = 1;
            while i < args.len() {
                let Some(val) = args.get(i + 1) else {
                    eprintln!("参数缺少值: {}", args[i]);
                    return 2;
                };
                match args[i].as_str() {
                    "--sku" => sku = val.clone(),
                    "--role" => role = val.clone(),
                    "--sim" => match parse_bool_flag(val) {
                        Ok(b) => flags.sim_present = b,
                        Err(e) => { eprintln!("{e}"); return 2; }
                    },
                    "--power" => match parse_bool_flag(val) {
                        Ok(b) => flags.power_ok = b,
                        Err(e) => { eprintln!("{e}"); return 2; }
                    },
                    "--link" => match parse_bool_flag(val) {
                        Ok(b) => flags.cell_link_up = b,
                        Err(e) => { eprintln!("{e}"); return 2; }
                    },
                    "--busy" => match parse_bool_flag(val) {
                        Ok(b) => flags.port_busy = b,
                        Err(e) => { eprintln!("{e}"); return 2; }
                    },
                    other => {
                        eprintln!("未知选项: {other}");
                        return 2;
                    }
                }
                i += 2;
            }
            match commands::capabilities_json(&sku, &role, flags) {
                Ok(v) => {
                    println!("{}", serde_json::to_string_pretty(&v).unwrap());
                    0
                }
                Err(e) => {
                    eprintln!("{e}");
                    2
                }
            }
        }
        "describe" => {
            let Some(method) = args.get(1) else {
                eprintln!("用法: senselab describe <method>");
                return 2;
            };
            match commands::describe_method(method) {
                Ok(v) => {
                    println!("{}", serde_json::to_string_pretty(&v).unwrap());
                    0
                }
                Err(e) => {
                    println!("{}", json!({"status": "INVALID_ARG", "error": e}));
                    1
                }
            }
        }
        "task" => {
            if args.get(1).map(String::as_str) != Some("validate") {
                eprintln!("用法: senselab task validate <plan.json> [--sku ...] [--role ...]");
                return 2;
            }
            let Some(file) = args.get(2) else {
                eprintln!("缺少计划文件路径");
                return 2;
            };
            let mut sku = "sl485-std".to_string();
            let mut role = "observe".to_string();
            let mut busy = false;
            let mut i = 3;
            while i < args.len() {
                let Some(val) = args.get(i + 1) else {
                    eprintln!("参数缺少值: {}", args[i]);
                    return 2;
                };
                match args[i].as_str() {
                    "--sku" => sku = val.clone(),
                    "--role" => role = val.clone(),
                    "--busy" => match parse_bool_flag(val) {
                        Ok(b) => busy = b,
                        Err(e) => { eprintln!("{e}"); return 2; }
                    },
                    other => {
                        eprintln!("未知选项: {other}");
                        return 2;
                    }
                }
                i += 2;
            }
            match commands::validate_plan_file(Path::new(file), &sku, &role, busy) {
                Ok((ok, body)) => {
                    println!("{}", serde_json::to_string_pretty(&body).unwrap());
                    if ok { 0 } else { 1 }
                }
                Err(e) => {
                    eprintln!("{e}");
                    2
                }
            }
        }
        "replay" => {
            if args[1..] != ["--profile", "demo.th.v1"] {
                eprintln!("用法: senselab replay --profile demo.th.v1 < responses.hex");
                return 2;
            }
            replay::run()
        }
        "decode" => {
            let Some(hex) = args.get(1) else {
                eprintln!("用法: senselab decode <hex> [--unit 1] [--fc 4] [--address 0] [--count 2] [--profile demo.th.v1]");
                return 2;
            };
            let mut unit = 1u8;
            let mut fc = 4u8;
            let mut address = 0u16;
            let mut count = 2u16;
            let mut profile: Option<String> = None;
            let mut i = 2;
            while i < args.len() {
                let Some(val) = args.get(i + 1) else {
                    eprintln!("参数缺少值: {}", args[i]);
                    return 2;
                };
                let parsed = match args[i].as_str() {
                    "--unit" => val.parse().map(|v| unit = v),
                    "--fc" => val.parse().map(|v| fc = v),
                    "--address" => val.parse().map(|v| address = v),
                    "--count" => val.parse().map(|v| count = v),
                    "--profile" => {
                        profile = Some(val.clone());
                        Ok(())
                    }
                    other => {
                        eprintln!("未知选项: {other}");
                        return 2;
                    }
                };
                if parsed.is_err() {
                    eprintln!("无效参数: {} {val}", args[i]);
                    return 2;
                }
                i += 2;
            }
            match commands::decode_rtu_hex(hex, unit, fc, address, count, profile.as_deref()) {
                Ok(v) => {
                    let ok = v["result"] == "ok" && v["fields"]["rh"]["quality"] != "invalid";
                    println!("{}", serde_json::to_string_pretty(&v).unwrap());
                    if ok { 0 } else { 1 }
                }
                Err(e) => {
                    eprintln!("{e}");
                    2
                }
            }
        }
        "pkg" => {
            if args.get(1).map(String::as_str) != Some("inspect") {
                eprintln!("用法: senselab pkg inspect <file.slpkg>");
                return 2;
            }
            let Some(file) = args.get(2) else {
                eprintln!("缺少 .slpkg 文件路径");
                return 2;
            };
            match commands::inspect_slpkg_file(Path::new(file)) {
                Ok((ok, body)) => {
                    println!("{}", serde_json::to_string_pretty(&body).unwrap());
                    if ok { 0 } else { 1 }
                }
                Err(e) => {
                    eprintln!("{e}");
                    2
                }
            }
        }
        "mcp" => {
            if args.get(1).map(String::as_str) != Some("--stdio") {
                eprintln!("用法: senselab mcp --stdio");
                return 2;
            }
            mcp::run_stdio(&args[2..].iter().map(String::as_str).collect::<Vec<_>>())
        }
        other => {
            eprintln!("未知子命令: {other}");
            print_usage();
            2
        }
    }
}

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    process::exit(run(&args));
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a06_sku_capabilities_and_pro_no_sim() {
        let pro_no_sim = commands::capabilities_json(
            "sl485-pro",
            "maintain",
            DeviceFlags {
                sim_present: false,
                power_ok: true,
                cell_link_up: false,
                port_busy: false,
            },
        )
        .unwrap();
        assert_eq!(pro_no_sim["layout"], "s31-32");
        assert_eq!(pro_no_sim["capabilities"]["job.sample"]["max_slots"], 3600);
        assert_eq!(pro_no_sim["capabilities"]["net.cellular"]["supported"], true);
        assert_eq!(pro_no_sim["capabilities"]["net.cellular"]["ready"], false);
        assert_eq!(pro_no_sim["capabilities"]["net.cellular"]["reason"], "SIM_ABSENT");

        let std = commands::capabilities_json("sl485-std", "deploy", DeviceFlags::default()).unwrap();
        assert_eq!(std["layout"], "s31-16");
        assert_eq!(std["capabilities"]["net.cellular"]["supported"], false);
        assert_eq!(std["capabilities"]["transport.dtu"]["supported"], false);

        let lite = commands::capabilities_json("sl485-lite", "deploy", DeviceFlags::default()).unwrap();
        assert_eq!(lite["capabilities"]["job.sample"]["max_slots"], 600);
        assert_eq!(lite["capabilities"]["task.persist"]["supported"], false);
        assert_eq!(lite["capabilities"]["net.subnetra"]["supported"], false);
        for device in [&std, &pro_no_sim] {
            let tunnel = &device["capabilities"]["net.subnetra"];
            assert_eq!(tunnel["supported"], true);
            assert_eq!(tunnel["ready"], false);
            assert_eq!(tunnel["reason"], "UNCONFIGURED");
        }
    }

    #[test]
    fn a06_validate_real_fixture_plans() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap().parent().unwrap();
        let job60 = root.join("fixtures/plans/job-60.json");
        let house07 = root.join("fixtures/plans/house-07.r3.json");

        // observe 默认拒绝发帧任务
        let (ok, body) = commands::validate_plan_file(&job60, "sl485-std", "observe", false).unwrap();
        assert!(!ok);
        assert_eq!(body["status"], "AUTH");

        // acquire 可运行 60 槽（三款均通过）
        for sku in ["sl485-std", "sl485-pro", "sl485-lite"] {
            let (ok, body) = commands::validate_plan_file(&job60, sku, "acquire", false).unwrap();
            assert!(ok, "{sku} 应允许 60 槽 JOB: {body}");
        }

        // Lite 必须拒绝持久化生产任务 house-07
        let (ok, body) = commands::validate_plan_file(&house07, "sl485-lite", "deploy", false).unwrap();
        assert!(!ok);
        assert_eq!(body["status"], "UNSUPPORTED");

        // 标准版与 Pro 在 deploy 权限下通过 house-07
        for sku in ["sl485-std", "sl485-pro"] {
            let (ok, body) = commands::validate_plan_file(&house07, sku, "deploy", false).unwrap();
            assert!(ok, "{sku} 应允许 house-07: {body}");
        }
    }

    #[test]
    fn appendix_a_vectors_via_c17_ffi() {
        assert_eq!(ffi::crc16_modbus(&[0x01, 0x04, 0x00, 0x00, 0x00, 0x02]), 0xCB71);

        let normal = commands::decode_rtu_hex(
            "01 04 04 00 EA 02 29 1A CE",
            1,
            4,
            0,
            2,
            Some("demo.th.v1"),
        )
        .unwrap();
        assert_eq!(normal["result"], "ok");
        assert!((normal["fields"]["temp"]["value"].as_f64().unwrap() - 23.4).abs() < 1e-6);
        assert!((normal["fields"]["rh"]["value"].as_f64().unwrap() - 55.3).abs() < 1e-6);

        let neg = commands::decode_rtu_hex(
            "01 04 04 FF 9C 02 29 CB 00",
            1,
            4,
            0,
            2,
            Some("demo.th.v1"),
        )
        .unwrap();
        assert_eq!(neg["result"], "ok");
        assert!((neg["fields"]["temp"]["value"].as_f64().unwrap() - (-10.0)).abs() < 1e-6);

        let bad = commands::decode_rtu_hex(
            "01 04 04 00 EA 02 29 1A CF",
            1,
            4,
            0,
            2,
            Some("demo.th.v1"),
        )
        .unwrap();
        assert_eq!(bad["result"], "crc_error");
        assert!(bad["fields"].is_null());
    }

    #[test]
    fn mcp_jsonrpc_handshake_and_tools() {
        let init = mcp::handle_message(&json!({"jsonrpc": "2.0", "id": 1, "method": "initialize"})).unwrap();
        assert_eq!(init["result"]["serverInfo"]["name"], "senselab");

        let list = mcp::handle_message(&json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list"})).unwrap();
        assert_eq!(list["result"]["tools"].as_array().unwrap().len(), 13);

        let call = mcp::handle_message(&json!({
            "jsonrpc": "2.0",
            "id": 3,
            "method": "tools/call",
            "params": {
                "name": "senselab_rtu_decode",
                "arguments": {"hex": "01 04 04 FF 9C 02 29 CB 00", "profile": "demo.th.v1"}
            }
        }))
        .unwrap();
        assert_eq!(call["result"]["isError"], false);
        assert!((call["result"]["structuredContent"]["fields"]["temp"]["value"].as_f64().unwrap() - (-10.0)).abs() < 1e-6);
    }
}
