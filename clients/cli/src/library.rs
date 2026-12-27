//! Small local text collections. Readers see either the old snapshot or the new one.
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
const MAX_TEXT: usize = 256 * 1024;
const MAX_STORE: usize = 8 * 1024 * 1024;
const MAX_ROWS: usize = 512;
const BUILTINS: &[(&str, &str)] = &[
    (
        "demo.th.v1",
        include_str!("../../../knowledge/sources/demo.th.v1.yaml"),
    ),
    ("field-guide", crate::skills::GUIDE),
    (
        "sampling",
        include_str!("../../../knowledge/guides/sampling.md"),
    ),
    (
        "storage",
        include_str!("../../../knowledge/guides/storage.md"),
    ),
    (
        "network",
        include_str!("../../../knowledge/guides/network.md"),
    ),
    (
        "diagnosis",
        include_str!("../../../knowledge/guides/diagnosis.md"),
    ),
];

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Store {
    schema: String,
    entries: BTreeMap<String, String>,
}

fn home() -> Result<PathBuf> {
    for (name, sub) in [
        ("SENSELAB_HOME", ""),
        ("XDG_DATA_HOME", "senselab"),
        ("HOME", ".local/share/senselab"),
    ] {
        if let Some(dir) = std::env::var_os(name).filter(|v| !v.is_empty()) {
            let dir = PathBuf::from(dir);
            if !dir.is_absolute() {
                return Err(format!("{name} 必须为绝对路径").into());
            }
            return Ok(if sub.is_empty() { dir } else { dir.join(sub) });
        }
    }
    Err("请设置 SENSELAB_HOME".into())
}
fn bounded(input: impl Read, max: usize) -> Result<String> {
    let mut text = String::new();
    input.take(max as u64 + 1).read_to_string(&mut text)?;
    if text.len() > max || text.contains('\0') || text.trim().is_empty() {
        return Err("仅接受非空、大小在限制内的 UTF-8 文本".into());
    }
    Ok(text)
}
fn valid(kind: &str, id: &str, text: &str) -> Result<()> {
    if id.len() > 96
        || id.is_empty()
        || !id.chars().all(|c| c.is_alphanumeric() || "._-".contains(c))
    {
        return Err("ID 限 1–96 字节，仅允许文字、数字和 ._-".into());
    }
    if kind == "kb" && BUILTINS.iter().any(|x| x.0 == id) {
        return Err("内置资料只读".into());
    }
    if text.len() > MAX_TEXT || text.trim().is_empty() || text.contains('\0') {
        return Err("条目为空、含 NUL 或超过 256 KiB".into());
    }
    Ok(())
}
fn load(path: &Path, kind: &str, allow_missing: bool) -> Result<Store> {
    let schema = format!("senselab.{kind}.v1");
    let file = match File::open(path) {
        Err(e) if allow_missing && e.kind() == io::ErrorKind::NotFound => {
            return Ok(Store {
                schema,
                entries: BTreeMap::new(),
            })
        }
        other => other?,
    };
    let store: Store = serde_json::from_str(&bounded(file, MAX_STORE)?)?;
    if store.schema != schema || store.entries.len() > MAX_ROWS {
        return Err("库类型、版本或条目数不符".into());
    }
    for (id, text) in &store.entries {
        valid(kind, id, text)?
    }
    Ok(store)
}
fn create(path: &Path) -> Result<File> {
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    Ok(options.open(path)?)
}
fn save(path: &Path, store: &Store, export: bool) -> Result<()> {
    let bytes = serde_json::to_vec(store)?;
    if bytes.len() > MAX_STORE || store.entries.len() > MAX_ROWS {
        return Err("每库最多 512 条、8 MiB".into());
    }
    let tmp = path.with_extension(format!("{}.tmp", std::process::id()));
    let mut f = create(&tmp)?;
    let result = (|| -> Result<()> {
        f.write_all(&bytes)?;
        f.sync_all()?;
        drop(f);
        if export {
            fs::hard_link(&tmp, path)?
        } else {
            fs::rename(&tmp, path)?
        }
        Ok(())
    })();
    let _ = fs::remove_file(tmp);
    result
}

fn search<'a>(
    rows: impl Iterator<Item = (&'a str, &'a str, &'a str)>,
    query: &str,
) -> Result<Value> {
    let query = query.trim().to_lowercase();
    if query.is_empty() || query.len() > 128 {
        return Err("检索词限 1–128 字节".into());
    }
    let mut hits = Vec::new();
    for (id, source, text) in rows {
        let by_id = id.to_lowercase().contains(&query);
        for (i, line) in text.lines().enumerate() {
            let lower = line.to_lowercase();
            let start = lower.find(&query);
            if start.is_none() && !(i == 0 && by_id) {
                continue;
            }
            if hits.len() == 40 {
                return Ok(json!({"hits":hits,"truncated":true}));
            }
            let offset = start.map_or(0, |p| lower[..p].chars().count().saturating_sub(48));
            let excerpt: String = line.chars().skip(offset).take(220).collect();
            hits.push(json!({"id":id,"source":source,"line":i+1,"excerpt":excerpt}));
        }
    }
    Ok(json!({"hits":hits,"truncated":false}))
}
fn builtin_rows<'a>() -> impl Iterator<Item = (&'a str, &'a str, &'a str)> {
    BUILTINS.iter().map(|&(id, text)| (id, "builtin", text))
}
pub fn public_search(query: &str) -> std::result::Result<Value, String> {
    search(builtin_rows(), query).map_err(|e| e.to_string())
}

pub fn doctor() -> Result<Value> {
    let dir = home()?;
    let counts = ["kb", "memory"]
        .map(|kind| load(&dir.join(format!("{kind}.json")), kind, true).map(|s| s.entries.len()));
    let [kb, memory] = counts;
    Ok(
        json!({"version":env!("CARGO_PKG_VERSION"),"home":dir,"offline":true,"device_checked":false,
        "skills":crate::skills::catalog()["skills"].as_array().unwrap().len(),"builtins":BUILTINS.len(),
        "documents":kb?,"memories":memory?}),
    )
}

pub fn execute(kind: &str, args: &[&str]) -> Result<Value> {
    let dir = home()?;
    let path = dir.join(format!("{kind}.json"));
    let writing = matches!(
        args.first(),
        Some(&("put" | "import" | "remove" | "restore"))
    );
    let _guard = if writing {
        let mut builder = fs::DirBuilder::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            builder.mode(0o700);
        }
        builder.recursive(true).create(&dir)?;
        let lock = File::options()
            .create(true)
            .truncate(false)
            .write(true)
            .open(dir.join(".lock"))?;
        lock.lock()?;
        Some(lock)
    } else {
        None
    };
    let mut store = load(&path, kind, true)?;
    let rows = || {
        store
            .entries
            .iter()
            .map(|(id, v)| (id.as_str(), kind, v.as_str()))
            .chain(builtin_rows().filter(|_| kind == "kb"))
    };
    let result = match args {
        ["list"] => {
            return Ok(
                json!({"entries":rows().map(|(id,source,text)|json!({"id":id,"source":source,"bytes":text.len()})).collect::<Vec<_>>()}),
            )
        }
        ["search", q] => return search(rows(), q),
        ["show", key] => {
            let (id, source, text) = rows().find(|r| r.0 == *key).ok_or("未找到条目")?;
            return Ok(json!({"id":id,"source":source,"text":text}));
        }
        ["export", file] => {
            save(Path::new(file), &store, true)?;
            return Ok(json!({"exported":store.entries.len(),"file":file}));
        }
        ["restore", file] => {
            let backup = load(Path::new(file), kind, false)?;
            let before = store.entries.len();
            for (id, text) in backup.entries {
                if store.entries.get(&id).is_some_and(|old| *old != text) {
                    return Err(format!("同名条目内容不同: {id}，未写入").into());
                }
                store.entries.insert(id, text);
            }
            json!({"added":store.entries.len()-before})
        }
        ["remove", id] => {
            store.entries.remove(*id).ok_or("未找到可删除的本地条目")?;
            json!({"removed":id})
        }
        ["import", id, arg] if kind == "kb" => {
            let text = if *arg == "-" {
                bounded(io::stdin().lock(), MAX_TEXT)?
            } else {
                bounded(File::open(arg)?, MAX_TEXT)?
            };
            valid(kind, id, &text)?;
            if store.entries.get(*id).is_some_and(|old| *old != text) {
                return Err("资料 ID 已存在，请用新的版本 ID".into());
            }
            store.entries.insert(id.to_string(), text);
            json!({"imported":id})
        }
        ["put", id, arg] if kind == "memory" => {
            let text = if *arg == "-" {
                bounded(io::stdin().lock(), MAX_TEXT)?
            } else {
                arg.to_string()
            };
            valid(kind, id, &text)?;
            let replaced = store.entries.insert(id.to_string(), text).is_some();
            json!({"saved":id,"replaced":replaced})
        }
        _ => return Err("参数错误，执行 senselab --help 查看用法".into()),
    };
    save(&path, &store, false)?;
    Ok(result)
}
