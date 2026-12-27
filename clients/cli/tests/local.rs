use serde_json::{json, Value};
use std::{
    fs,
    io::Write,
    path::PathBuf,
    process::{Command, Stdio},
};

struct Sandbox(PathBuf);
impl Sandbox {
    fn new(label: &str) -> Self {
        let path = std::env::temp_dir().join(format!("sl-{}-{}", std::process::id(), label));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
    fn command(&self, args: &[&str]) -> Command {
        let mut c = Command::new(env!("CARGO_BIN_EXE_senselab"));
        c.current_dir(&self.0)
            .env("SENSELAB_HOME", self.0.join("data"))
            .args(args);
        c
    }
    fn run(&self, args: &[&str], input: &str, ok: bool) -> Value {
        let mut p = self
            .command(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        p.stdin.take().unwrap().write_all(input.as_bytes()).unwrap();
        let out = p.wait_with_output().unwrap();
        assert_eq!(out.status.success(), ok, "{args:?}: {out:?}");
        if !ok {
            assert!(out.stdout.is_empty());
            return Value::Null;
        }
        serde_json::from_slice(&out.stdout).unwrap()
    }
    fn cli(&self, args: &[&str]) -> Value {
        self.run(args, "", true)
    }
    fn reject(&self, args: &[&str]) {
        self.run(args, "", false);
    }
}
impl Drop for Sandbox {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn skill_routes_and_install() {
    let s = Sandbox::new("skills");
    assert_eq!(s.cli(&["--json", "doctor"])["skills"], 10);
    assert!(!s.0.join("data").exists());
    let list = s.cli(&["skill", "list"]);
    for skill in list["skills"].as_array().unwrap() {
        assert_eq!(
            &s.cli(&["skill", "show", skill["id"].as_str().unwrap()]),
            skill
        );
    }
    let frame = "01 04 04 FF 9C 02 29 CB 00";
    assert_eq!(
        s.cli(&["skill", "run", "decode", frame])["fields"]["temp"]["value"],
        -10.0
    );
    assert_eq!(
        s.run(&["skill", "run", "replay"], frame, true),
        s.run(&["replay", "--profile", "demo.th.v1"], frame, true)
    );
    s.reject(&[
        "skill",
        "run",
        "sampling",
        "--target",
        "sim://greenhouse-live",
    ]);
    s.reject(&[
        "skill",
        "run",
        "sampling",
        "--target",
        "usb:///dev/null",
        "activate",
    ]);
    s.reject(&["skill", "run", "deploy"]);
    let install = ["skill", "install", "agent skills"];
    s.cli(&install);
    s.cli(&install);
    let path = s.0.join("agent skills/senselab/SKILL.md");
    fs::write(&path, "custom").unwrap();
    s.reject(&install);
    assert_eq!(fs::read_to_string(path).unwrap(), "custom");
}
#[test]
fn library_boundaries() {
    let s = Sandbox::new("kb");
    s.run(
        &["kb", "import", "notes.v1", "-"],
        "型号\n北区中文 FIELD_ONLY_1",
        true,
    );
    s.run(&["kb", "import", "demo.th.v1", "-"], "x", false);
    s.run(&["kb", "import", "notes.v1", "-"], "different", false);
    s.reject(&["kb", "remove", "demo.th.v1"]);
    assert_eq!(
        s.cli(&["kb", "search", "field_only_1"])["hits"][0]["line"],
        2
    );
    assert_eq!(
        s.cli(&["kb", "search", "TH100"])["hits"][0]["source"],
        "builtin"
    );
    s.cli(&["memory", "put", "s31.A", "FIELD_ONLY_2"]);
    for (name, q, count) in [
        ("senselab_kb_search", "FIELD_ONLY", 0),
        ("senselab_kb_search", "TH-100", 1),
    ] {
        let msg = json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":name,"arguments":{"query":q}}});
        let r = s.run(&["mcp", "--stdio"], &msg.to_string(), true);
        let hits = r["result"]["structuredContent"]["hits"].as_array().unwrap();
        assert_eq!(usize::from(!hits.is_empty()), count);
    }
    s.cli(&["kb", "export", "notes.json"]);
    s.reject(&["kb", "export", "notes.json"]);
    s.reject(&["memory", "restore", "notes.json"]);
    s.cli(&["kb", "remove", "notes.v1"]);
    assert_eq!(s.cli(&["kb", "restore", "notes.json"])["added"], 1);
    assert_eq!(s.cli(&["kb", "restore", "notes.json"])["added"], 0);
}
#[test]
fn memory_conflict_and_corruption() {
    let s = Sandbox::new("restore");
    s.run(&["memory", "put", "a", "-"], "原值", true);
    s.cli(&["memory", "put", "b", "old"]);
    s.cli(&["memory", "export", "backup"]);
    s.cli(&["memory", "remove", "a"]);
    s.cli(&["memory", "put", "b", "new"]);
    s.reject(&["memory", "restore", "backup"]);
    s.reject(&["memory", "show", "a"]);
    assert_eq!(s.cli(&["memory", "show", "b"])["text"], "new");
    let file = s.0.join("data/memory.json");
    fs::write(&file, "{").unwrap();
    s.reject(&["memory", "put", "c", "new"]);
    assert_eq!(fs::read_to_string(file).unwrap(), "{");
}
#[test]
fn concurrent_writers() {
    let s = Sandbox::new("writers");
    let jobs: Vec<_> = (0..12)
        .map(|i| {
            s.command(&["memory", "put", &i.to_string(), "记录"])
                .stdout(Stdio::null())
                .spawn()
                .unwrap()
        })
        .collect();
    for mut job in jobs {
        assert!(job.wait().unwrap().success())
    }
    assert_eq!(
        s.cli(&["memory", "list"])["entries"]
            .as_array()
            .unwrap()
            .len(),
        12
    );
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(
            fs::metadata(s.0.join("data/memory.json"))
                .unwrap()
                .permissions()
                .mode()
                & 0o077,
            0
        );
    }
}
