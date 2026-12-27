use super::*;
use serde::Deserialize;
use std::net::Ipv4Addr;
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Profile {
    local_id: u16,
    hub_id: u16,
    hub_host: String,
    hub_port: u16,
    local_ipv4: Ipv4Addr,
    local_prefix: u8,
    allowed_src: Ipv4Addr,
    allowed_prefix: u8,
    peer_psk: String,
    observe_key: String,
    deploy_pair_key: String,
    mtu: Option<u16>,
    keepalive_secs: Option<u16>,
    obfuscate: Option<bool>,
}
#[derive(Message)]
struct Setup {
    #[prost(message, optional, tag = "1")]
    configure: Option<Config>,
    #[prost(bool, tag = "2")]
    clear: bool,
}
#[derive(Message)]
struct Config {
    #[prost(uint32, tag = "1")]
    local_id: u32,
    #[prost(uint32, tag = "2")]
    hub_id: u32,
    #[prost(string, tag = "3")]
    hub_host: String,
    #[prost(uint32, tag = "4")]
    hub_port: u32,
    #[prost(bytes, tag = "5")]
    local_ipv4: Vec<u8>,
    #[prost(uint32, tag = "6")]
    local_prefix: u32,
    #[prost(bytes, tag = "7")]
    allowed_src: Vec<u8>,
    #[prost(uint32, tag = "8")]
    allowed_prefix: u32,
    #[prost(bytes, tag = "9")]
    peer_psk: Vec<u8>,
    #[prost(uint32, tag = "10")]
    mtu: u32,
    #[prost(uint32, tag = "11")]
    keepalive_secs: u32,
    #[prost(bool, optional, tag = "12")]
    obfuscate: Option<bool>,
    #[prost(bytes, tag = "13")]
    observe_key: Vec<u8>,
    #[prost(bytes, tag = "14")]
    deploy_pair_key: Vec<u8>,
}
#[derive(Message, Serialize)]
struct State {
    #[prost(bool, tag = "1")]
    configured: bool,
    #[prost(bool, tag = "2")]
    ready: bool,
    #[prost(string, tag = "3")]
    reason: String,
    #[prost(bytes, tag = "4")]
    local_ipv4: Vec<u8>,
    #[prost(uint64, tag = "5")]
    #[serde(serialize_with = "boot_string")]
    tx_epoch_ns: u64,
    #[prost(uint64, tag = "6")]
    #[serde(serialize_with = "boot_string")]
    rx_epoch_ns: u64,
    #[prost(uint64, tag = "7")]
    #[serde(serialize_with = "boot_string")]
    last_seen_us: u64,
    #[prost(uint64, tag = "8")]
    #[serde(serialize_with = "boot_string")]
    tx_packets: u64,
    #[prost(uint64, tag = "9")]
    #[serde(serialize_with = "boot_string")]
    rx_packets: u64,
    #[prost(uint64, tag = "10")]
    #[serde(serialize_with = "boot_string")]
    drop_header: u64,
    #[prost(uint64, tag = "11")]
    #[serde(serialize_with = "boot_string")]
    drop_epoch: u64,
    #[prost(uint64, tag = "12")]
    #[serde(serialize_with = "boot_string")]
    drop_auth: u64,
    #[prost(uint64, tag = "13")]
    #[serde(serialize_with = "boot_string")]
    drop_replay: u64,
    #[prost(uint64, tag = "14")]
    #[serde(serialize_with = "boot_string")]
    drop_ipv4: u64,
}
fn key(s: &str) -> Result<Vec<u8>> {
    if s.len() != 64 || !s.is_ascii() {
        return Err("密钥需 64 位十六进制文本".into());
    }
    (0..64)
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).map_err(|_| "密钥格式无效".into()))
        .collect()
}
pub(super) fn prepare(args: &[String], req: &mut Request) -> Result<&'static str> {
    let mut setup = Setup::default();
    match args {
        [s] if s == "status" => return Ok("net.subnetra.status"),
        [s] if s == "off" => setup.clear = true,
        [s, file] if s == "save" => {
            let p: Profile =
                serde_json::from_reader(File::open(file)?).map_err(|_| "私网配置文件无效")?;
            setup.configure = Some(Config {
                local_id: p.local_id.into(),
                hub_id: p.hub_id.into(),
                hub_host: p.hub_host,
                hub_port: p.hub_port.into(),
                local_ipv4: p.local_ipv4.octets().to_vec(),
                local_prefix: p.local_prefix.into(),
                allowed_src: p.allowed_src.octets().to_vec(),
                allowed_prefix: p.allowed_prefix.into(),
                peer_psk: key(&p.peer_psk)?,
                observe_key: key(&p.observe_key)?,
                deploy_pair_key: key(&p.deploy_pair_key)?,
                mtu: p.mtu.unwrap_or(1380).into(),
                keepalive_secs: p.keepalive_secs.unwrap_or(20).into(),
                obfuscate: p.obfuscate,
            });
        }
        _ => return Err("subnetra status | save FILE.json | off".into()),
    }
    req.body = setup.encode_to_vec();
    if req.body.len() > 240 {
        return Err("私网配置超过 240 字节".into());
    }
    Ok("net.subnetra.set")
}
pub(super) fn decode(bytes: &[u8]) -> Result<Value> {
    let s = State::decode(bytes)?;
    let mut value = json!(s);
    value["local_ipv4"] = match s.local_ipv4.as_slice() {
        [] => Value::Null,
        [a, b, c, d] => json!(Ipv4Addr::new(*a, *b, *c, *d)),
        _ => return Err("虚拟地址无效".into()),
    };
    Ok(value)
}
