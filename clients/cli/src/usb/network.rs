use super::*;
use serde::Deserialize;
use std::net::Ipv4Addr;

#[derive(Message, Serialize)]
pub(super) struct Network {
    #[prost(bool, tag = "1")]
    configured: bool,
    #[prost(bool, tag = "2")]
    wifi: bool,
    #[prost(bool, tag = "3")]
    mqtt: bool,
    #[prost(uint32, tag = "4")]
    disconnect_reason: u32,
    #[prost(uint32, tag = "5")]
    reconnects: u32,
    #[prost(uint32, tag = "6")]
    published: u32,
    #[prost(uint32, tag = "7")]
    pubacks: u32,
    #[prost(uint32, tag = "8")]
    receipts: u32,
    #[prost(uint32, tag = "9")]
    retries: u32,
    #[prost(uint32, tag = "10")]
    gaps: u32,
    #[prost(uint64, tag = "11")]
    tail: u64,
    #[prost(uint64, tag = "12")]
    confirmed: u64,
    #[prost(uint64, tag = "13")]
    utc_ms: u64,
    #[prost(uint32, tag = "14")]
    uncertainty_ms: u32,
    #[prost(uint32, tag = "15")]
    syncs: u32,
    #[prost(uint32, tag = "16")]
    errors: u32,
    #[prost(string, tag = "17")]
    ip: String,
    #[prost(bool, tag = "18")]
    saved: bool,
    #[prost(bool, tag = "19")]
    restored: bool,
    #[prost(bool, tag = "20")]
    tls: bool,
    #[prost(uint32, tag = "21")]
    tls_errors: u32,
    #[prost(uint32, tag = "22")]
    verify_flags: u32,
    #[prost(uint64, tag = "23")]
    pending_first: u64,
    #[prost(uint64, tag = "24")]
    pending_last: u64,
    #[prost(uint64, tag = "25")]
    gap_first: u64,
    #[prost(uint64, tag = "26")]
    gap_last: u64,
    #[prost(uint32, tag = "27")]
    tls_code: u32,
}

#[derive(Message)]
struct Setup {
    #[prost(bytes, tag = "1")]
    settings: Vec<u8>,
}

#[derive(Message, Serialize)]
pub(super) struct Accepted {
    #[prost(bool, tag = "1")]
    pub(super) accepted: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Wifi {
    ssid: String,
    password: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Server {
    address: Ipv4Addr,
    port: u16,
    sntp_port: u16,
    sntp_address: Option<Ipv4Addr>,
    tls_name: Option<String>,
    password: String,
}

pub(super) fn prepare(args: &[String], req: &mut Request) -> Result<&'static str> {
    let settings = match args {
        [s] if s == "status" || s == "gaps" => return Ok("network.status"),
        [s] if s == "off" => vec![0],
        [s, wifi, server] if s == "set" || s == "save" => {
            let w: Wifi =
                serde_json::from_reader(File::open(wifi)?).map_err(|_| "无线配置格式无效")?;
            let b: Server =
                serde_json::from_reader(File::open(server)?).map_err(|_| "服务器配置格式无效")?;
            if !b.address.is_private() || b.port == 0 || b.sntp_port == 0 {
                return Err("需使用局域网 IPv4 地址及非零端口".into());
            }
            let persist = s == "save";
            if persist != b.tls_name.is_some() {
                return Err("network save 必须指定 tls_name，临时明文 set 禁止指定".into());
            }
            let mut data = vec![if persist { 2 } else { 1 }];
            data.extend(b.address.octets());
            data.extend(b.port.to_le_bytes());
            data.extend(b.sntp_port.to_le_bytes());
            if let Some(ntp) = b.sntp_address {
                if !ntp.is_private() || ntp == b.address {
                    return Err("请指定独立物理校时地址".into());
                }
                data[0] += 2;
                data.extend(ntp.octets());
            }
            for (s, min, max) in [(w.ssid, 1, 32), (w.password, 8, 63), (b.password, 16, 64)] {
                if !(min..=max).contains(&s.len()) || s.as_bytes().contains(&0) {
                    return Err("无线或服务器配置的字段长度无效".into());
                }
                data.push(s.len() as u8);
                data.extend(s.as_bytes());
            }
            if let Some(name) = b.tls_name {
                if !name.bytes().any(|b| b.is_ascii_alphabetic())
                    || name.len() > 63
                    || !name.contains('.')
                    || name.parse::<Ipv4Addr>().is_ok()
                    || !name.split('.').all(|part| {
                        !part.is_empty()
                            && !part.starts_with('-')
                            && !part.ends_with('-')
                            && part.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
                    })
                {
                    return Err("需要有效的 TLS 服务器 DNS 名".into());
                }
                data.push(name.len() as u8);
                data.extend(name.as_bytes());
            }
            data
        }
        _ => return Err("network status | gaps | set/save WIFI.json SERVER.json | off".into()),
    };
    req.body = Setup { settings }.encode_to_vec();
    Ok("network.set")
}

// Pending mutation files may contain a digest, never the credential payload.
pub(super) fn fingerprint(body: &[u8]) -> [u8; 32] {
    extern "C" {
        fn sl_sha256(data: *const u8, len: usize, out: *mut u8);
    }
    let mut result = [0; 32];
    // SAFETY: shared C17 core reads exactly body.len() and writes 32 bytes.
    unsafe { sl_sha256(body.as_ptr(), body.len(), result.as_mut_ptr()) };
    result
}
