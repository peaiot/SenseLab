"""独立虚拟 Modbus RTU 从站（系统设计 §15.2）。

严格只解析来自总线的原始请求字节，按自身寄存器模型返回原始应答字节；
不了解 Runtime 字段定义或工程换算，地址不匹配时保持静默。
"""
from __future__ import annotations

from dataclasses import dataclass, field


def crc16_modbus(data: bytes) -> int:
    crc = 0xFFFF
    for b in data:
        crc ^= b
        for _ in range(8):
            crc = (crc >> 1) ^ 0xA001 if crc & 1 else crc >> 1
    return crc


def append_crc(pdu: bytes) -> bytes:
    crc = crc16_modbus(pdu)
    return pdu + bytes((crc & 0xFF, (crc >> 8) & 0xFF))


def check_crc(frame: bytes) -> bool:
    if len(frame) < 3:
        return False
    expect = crc16_modbus(frame[:-2])
    got = frame[-2] | (frame[-1] << 8)
    return expect == got


@dataclass
class VirtualModbusSlave:
    device_id: str
    unit: int
    response_delay_ms: int = 20
    input_registers: dict[int, int] = field(default_factory=dict)
    holding_registers: dict[int, int] = field(default_factory=dict)

    def handle_request(self, raw_req: bytes) -> bytes | None:
        """只根据原始请求字节生成原始应答字节；无匹配或坏请求返回 None。"""
        if len(raw_req) != 8 or not check_crc(raw_req):
            return None
        unit = raw_req[0]
        if unit != self.unit:
            return None

        fc = raw_req[1]
        address = (raw_req[2] << 8) | raw_req[3]
        count = (raw_req[4] << 8) | raw_req[5]

        if fc == 3:
            bank = self.holding_registers
        elif fc == 4:
            bank = self.input_registers
        else:
            # 非法功能码异常响应 (0x01)
            return append_crc(bytes((unit, fc | 0x80, 0x01)))

        if count < 1 or count > 125:
            return append_crc(bytes((unit, fc | 0x80, 0x03)))

        payload = bytearray((unit, fc, count * 2))
        for i in range(count):
            reg_addr = address + i
            if reg_addr not in bank:
                # 非法数据地址异常响应 (0x02)
                return append_crc(bytes((unit, fc | 0x80, 0x02)))
            val = bank[reg_addr] & 0xFFFF
            payload.append((val >> 8) & 0xFF)
            payload.append(val & 0xFF)
        return append_crc(bytes(payload))
