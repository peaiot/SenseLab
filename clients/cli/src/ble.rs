//! Loopback test adapter. Each length-prefixed value is one simulated ATT operation.
use serde_json::Value;
use std::io::{BufReader, Read, Write};
use std::net::{Ipv4Addr, TcpStream};
use std::time::{Duration, Instant};

const HEADER: usize = 7;
const LIMIT: usize = 384;

#[repr(C)]
struct Receiver {
    started_ms: u64,
    id: u16,
    total: u16,
    used: u16,
    data: [u8; LIMIT],
}

extern "C" {
    fn sl_ble_encode(
        id: u16,
        data: *const u8,
        total: u16,
        offset: u16,
        frame: *mut u8,
        capacity: u16,
        written: *mut u16,
    ) -> i32;
    fn sl_ble_accept(
        rx: *mut Receiver,
        id: u16,
        now_ms: u64,
        frame: *const u8,
        length: u16,
        size: *mut u16,
    ) -> i32;
}

pub fn exchange(req: &Value) -> Result<Value, Box<dyn std::error::Error>> {
    let port = std::env::var("SENSELAB_BLE_PORT")
        .unwrap_or_else(|_| "18765".to_string())
        .parse::<u16>()?;
    let timeout = Duration::from_secs(3);
    let mut socket = TcpStream::connect_timeout(&(Ipv4Addr::LOCALHOST, port).into(), timeout)?;
    socket.set_read_timeout(Some(timeout))?;
    socket.set_write_timeout(Some(timeout))?;
    let limits = read_preface(&mut socket)?;
    transaction(&mut socket, limits, req)
}

pub fn read_preface(socket: &mut impl Read) -> Result<(u16, usize), Box<dyn std::error::Error>> {
    let mut preface = [0; 8];
    socket.read_exact(&mut preface)?;
    let mtu = u16::from_le_bytes([preface[4], preface[5]]);
    let limit = u16::from_le_bytes([preface[6], preface[7]]) as usize;
    if &preface[..4] != b"SLB1" || !(23..=517).contains(&mtu) || !(1..=LIMIT).contains(&limit) {
        return Err("BLE 实验协议不匹配".into());
    }
    Ok((mtu, limit))
}

pub fn transaction(
    socket: &mut (impl Read + Write),
    (mtu, limit): (u16, usize),
    req: &Value,
) -> Result<Value, Box<dyn std::error::Error>> {
    let timeout = Duration::from_secs(3);
    let payload = serde_json::to_vec(req)?;
    if payload.len() > limit {
        return Err("LINK_LIMIT".into());
    }
    let mut frame = [0; 514];
    let mut offset = 0;
    let mut packets = Vec::new();
    while offset < payload.len() {
        let mut written = 0;
        // Payload length is bounded by LIMIT and the frame fits the largest ATT value.
        let status = unsafe {
            sl_ble_encode(
                1,
                payload.as_ptr(),
                payload.len() as u16,
                offset as u16,
                frame.as_mut_ptr(),
                mtu - 3,
                &mut written,
            )
        };
        if status != 0 {
            return Err("无法编码 BLE 分片".into());
        }
        packets.extend_from_slice(&written.to_le_bytes());
        packets.extend_from_slice(&frame[..written as usize]);
        offset += written as usize - HEADER;
    }
    socket.write_all(&packets)?;
    let mut reader = BufReader::new(socket);
    let mut rx = Receiver {
        started_ms: 0,
        id: 0,
        total: 0,
        used: 0,
        data: [0; LIMIT],
    };
    let mut reply = Vec::new();
    let mut id = 1;
    let start = Instant::now();
    loop {
        let mut length = [0; 2];
        reader.read_exact(&mut length)?;
        let n = u16::from_le_bytes(length);
        if n > mtu - 3 || n as usize <= HEADER {
            return Err("BLE 分片长度无效".into());
        }
        reader.read_exact(&mut frame[..n as usize])?;
        if start.elapsed() >= timeout {
            return Err("BLE 响应超时".into());
        }
        let mut size = 0;
        // C consumes exactly n bytes, stores at most LIMIT and retains no pointers.
        let status = unsafe {
            sl_ble_accept(
                &mut rx,
                id,
                start.elapsed().as_millis() as u64,
                frame.as_ptr(),
                n,
                &mut size,
            )
        };
        if status != 0 || rx.total as usize > limit {
            return Err("BLE 分片无效".into());
        }
        if size == 0 {
            continue;
        }
        if reply.len() + size as usize > 128 * 1024 {
            return Err("LINK_LIMIT".into());
        }
        reply.extend_from_slice(&rx.data[..size as usize]);
        if reply.ends_with(b"\n") {
            return Ok(serde_json::from_slice(&reply)?);
        }
        if size as usize != limit {
            return Err("BLE 响应中断".into());
        }
        id = id.checked_add(1).ok_or("LINK_LIMIT")?;
    }
}
