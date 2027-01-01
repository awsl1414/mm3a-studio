//! 模拟 `v2-debug` `ACM8625S` I2C 护栏与 `HID 0x3E` 调试代理。

use mm3a_protocol::constants::{
    ACM8625S_ADDR_MASTER_RIGHT, ACM8625S_ADDR_SLAVE_LEFT, ACM8625S_MAX_IO_LEN, ACM8625S_MAX_PAGE,
    HID_DEBUG_AGENT_RING_LOG_LEN, HID_DEBUG_AGENT_SUBOP_ARM, HID_DEBUG_AGENT_SUBOP_RAM_PEEK,
    HID_DEBUG_AGENT_SUBOP_RING_LOG, HID_DEBUG_SUBOP_ACM_I2C_READ, HID_OP_READ, HID_OP_WRITE,
    HID_REPORT_LEN, V2_DBG_EVT_ARM, V2_DBG_EVT_DISARM, V2_DBG_EVT_I2C_BLOCK, V2_DBG_EVT_I2C_NACK,
    V2_DBG_EVT_I2C_READ, V2_DBG_EVT_I2C_WRITE, V2_DBG_EVT_PEEK,
};
use mm3a_protocol::{FirmwareTrack, HidCommand};

use super::hid::push_reply;
use super::state::MockState;

/// 模拟固件 `C10` `ACM8625S` I2C 写护栏（全量硬拦截规则）。
pub(super) fn c10_firmware_acm_write_allowed(
    chip_addr: u8,
    page: u8,
    reg: u8,
    data: &[u8],
) -> bool {
    let valid_chip =
        chip_addr == ACM8625S_ADDR_MASTER_RIGHT || chip_addr == ACM8625S_ADDR_SLAVE_LEFT;
    let len = data.len();
    if !valid_chip
        || page > ACM8625S_MAX_PAGE
        || !(1..=ACM8625S_MAX_IO_LEN).contains(&len)
        || usize::from(reg) + len > 256
    {
        return false;
    }
    // 0) 永久禁止写入所有页的全局页切换寄存器 reg == 0x00（防跨页突发写绕过）
    if reg == 0x00 {
        return false;
    }
    let start = usize::from(reg);
    let end = start + len;
    // 1) 整页封锁 Page 0x05..=0x09 (保护 DRC 与 2.5 kHz 分频 Biquad)
    if (0x05..=0x09).contains(&page) {
        return false;
    }
    // 2) 封锁其余末级保护 DRC/AGL 区间（P04:0x8C..0xFF, P0A:0x00..0x77, P0C:0xD4..0xFF, P0D, P0E:0x00..0x27）
    if (page == 0x04 && end > 0x8C)
        || (page == 0x0A && start <= 0x77)
        || (page == 0x0C && end > 0xD4)
        || page == 0x0D
        || (page == 0x0E && start <= 0x27)
    {
        return false;
    }
    // 3) 禁止写 Page 0x01:0x02 (Biquad 写锁存)
    if page == 0x01 && start <= 0x02 && end > 0x02 {
        return false;
    }
    // 4) Page 0x00: 禁止写 0xFC..=0xFE 解锁密钥；禁止 0x0F/0x10 > 0xCF
    if page == 0x00 {
        if start < 0xFF && end > 0xFC {
            return false;
        }
        for (i, &val) in data.iter().enumerate() {
            let r = start + i;
            if (r == 0x0F || r == 0x10) && val > 0xCF {
                return false;
            }
        }
    }
    // 5) Page 0x04: 禁止 0x20..=0x2F 局部写（仅允许完整 16 B 原子写）
    if page == 0x04 && start < 0x30 && end > 0x20 && !(reg == 0x20 && len == 16) {
        return false;
    }
    // 6) Page 0x04:0x7C..=0x83 声道数字平衡仅允许原子 8 B 等幅且 <= 0.00 dB (0x00800000)
    if page == 0x04 && start < 0x84 && end > 0x7C {
        if reg != 0x7C || len != 8 {
            return false;
        }
        let ch1 = i32::from_be_bytes([data[0], data[1], data[2], data[3]]);
        let ch2 = i32::from_be_bytes([data[4], data[5], data[6], data[7]]);
        if ch1 < 0 || ch2 < 0 || ch1 != ch2 || ch1 > 0x0080_0000 {
            return false;
        }
    }
    true
}

pub(super) fn handle_hid_acm_i2c_read(
    st: &mut MockState,
    frame: &[u8; HID_REPORT_LEN],
    reply: &mut [u8; HID_REPORT_LEN],
) {
    if frame[3] < 5 {
        st.push_debug_ring_event(V2_DBG_EVT_I2C_BLOCK);
        return;
    }
    let chip_addr = frame[5];
    let page = frame[6];
    let reg = frame[7];
    let len = usize::from(frame[8]);
    let valid_chip =
        chip_addr == ACM8625S_ADDR_MASTER_RIGHT || chip_addr == ACM8625S_ADDR_SLAVE_LEFT;
    if !valid_chip
        || page > ACM8625S_MAX_PAGE
        || !(1..=ACM8625S_MAX_IO_LEN).contains(&len)
        || usize::from(reg) + len > 256
    {
        st.push_debug_ring_event(V2_DBG_EVT_I2C_BLOCK);
    } else if st.acm_i2c_nack_injections.remove(&(chip_addr, page, reg)) {
        st.push_debug_ring_event(V2_DBG_EVT_I2C_NACK);
    } else {
        #[allow(clippy::cast_possible_truncation)]
        {
            reply[3] = (len + 1) as u8;
        }
        reply[4] = HID_DEBUG_SUBOP_ACM_I2C_READ;
        for i in 0..len {
            #[allow(clippy::cast_possible_truncation)]
            let cur_reg = reg.wrapping_add(i as u8);
            reply[5 + i] = st
                .acm_i2c_regs
                .get(&(chip_addr, page, cur_reg))
                .copied()
                .unwrap_or(0);
        }
        st.push_debug_ring_event(V2_DBG_EVT_I2C_READ);
        st.hid_rx_queue.push_back(*reply);
    }
}

pub(super) fn handle_hid_acm_i2c_write(st: &mut MockState, frame: &[u8; HID_REPORT_LEN]) {
    if frame[3] < 6 {
        st.push_debug_ring_event(V2_DBG_EVT_I2C_BLOCK);
        return;
    }
    let chip_addr = frame[5];
    let page = frame[6];
    let reg = frame[7];
    let len = usize::from(frame[8]);
    if usize::from(frame[3]) < 5 + len || 9 + len > HID_REPORT_LEN {
        st.push_debug_ring_event(V2_DBG_EVT_I2C_BLOCK);
        return;
    }
    let data = &frame[9..9 + len];
    if !c10_firmware_acm_write_allowed(chip_addr, page, reg, data)
        || st
            .acm_i2c_guard_block_injections
            .remove(&(chip_addr, page, reg))
    {
        st.push_debug_ring_event(V2_DBG_EVT_I2C_BLOCK);
    } else if st.acm_i2c_nack_injections.remove(&(chip_addr, page, reg)) {
        st.push_debug_ring_event(V2_DBG_EVT_I2C_NACK);
    } else {
        for (i, &byte) in data.iter().enumerate() {
            #[allow(clippy::cast_possible_truncation)]
            let cur_reg = reg.wrapping_add(i as u8);
            st.acm_i2c_regs.insert((chip_addr, page, cur_reg), byte);
        }
        st.push_debug_ring_event(V2_DBG_EVT_I2C_WRITE);
    }
}

pub(super) fn handle_hid_debug_agent(
    st: &mut MockState,
    op: u8,
    cmd: u8,
    frame: &[u8; HID_REPORT_LEN],
    reply: &mut [u8; HID_REPORT_LEN],
) {
    if st.track != FirmwareTrack::V2Debug || cmd != HidCommand::DebugAgent.as_u8() {
        return;
    }
    match op {
        HID_OP_READ if frame[3] >= 1 => match frame[4] {
            HID_DEBUG_AGENT_SUBOP_ARM => {
                push_reply(
                    st,
                    reply,
                    &[
                        HID_DEBUG_AGENT_SUBOP_ARM,
                        u8::from(st.debug_armed),
                        st.debug_ring_head,
                    ],
                );
            }
            HID_DEBUG_AGENT_SUBOP_RING_LOG if st.debug_armed => {
                let mut payload = [0_u8; 2 + HID_DEBUG_AGENT_RING_LOG_LEN];
                payload[0] = HID_DEBUG_AGENT_SUBOP_RING_LOG;
                payload[1] = st.debug_ring_head;
                payload[2..].copy_from_slice(&st.debug_ring_log);
                push_reply(st, reply, &payload);
            }
            HID_DEBUG_AGENT_SUBOP_RAM_PEEK if st.debug_armed && frame[3] >= 6 => {
                let addr = u32::from_le_bytes([frame[5], frame[6], frame[7], frame[8]]);
                let peek_len = frame[9];
                if let Some(bytes) = st.read_mock_ram_bytes(addr, peek_len) {
                    reply[3] = peek_len.saturating_add(2);
                    reply[4] = HID_DEBUG_AGENT_SUBOP_RAM_PEEK;
                    reply[5] = peek_len;
                    reply[6..6 + bytes.len()].copy_from_slice(&bytes);
                    st.push_debug_ring_event(V2_DBG_EVT_PEEK);
                    st.hid_rx_queue.push_back(*reply);
                }
            }
            _ => {}
        },
        HID_OP_WRITE if frame[3] >= 2 => match frame[4] {
            HID_DEBUG_AGENT_SUBOP_ARM if frame[5] <= 1 => {
                st.debug_armed = frame[5] == 1;
                let evt = if st.debug_armed {
                    V2_DBG_EVT_ARM
                } else {
                    V2_DBG_EVT_DISARM
                };
                st.push_debug_ring_event(evt);
            }
            HID_DEBUG_AGENT_SUBOP_RING_LOG if st.debug_armed => {
                st.push_debug_ring_event(frame[5]);
            }
            _ => {}
        },
        _ => {}
    }
}
