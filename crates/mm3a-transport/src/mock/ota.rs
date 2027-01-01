//! 模拟实机 BLE `FF15` OTA 状态机与分片/确认回包。

use mm3a_protocol::constants::{
    FOT_BLOCK_SIZE, OTA_ACK_OPCODE, OTA_AUTH_HANDSHAKE, OTA_DATA_SEQ_START, OTA_ENGINE_VERSION,
    OTA_FINAL_COMMIT_ACK, OTA_FRAG_CONT_HDR_LEN, OTA_FRAG_CONT_OPCODE, OTA_FRAG_FIRST_HDR_LEN,
    OTA_FRAG_FIRST_OPCODE, OTA_START_PREFIX, OTA_START_REPLY_LEN, OTA_START_REQ_LEN,
    OTA_STATUS_FINAL_COMMIT, OTA_STATUS_OK, OTA_VERSION_QUERY, OTA_VERSION_REPLY,
};
use tokio::time::Instant;

use super::state::{MOCK_OTA_ERR_SEQUENCE, MockState};

/// 严格对齐实机 BLE `FF15` OTA 线协议：
/// - Auth 无回复；
/// - `91 00 01` → `91 00 01 40 00`；
/// - 9 B Start `91 01 02 40 00 <token>` → 14 B `91 01 02 <cursor:u32> <512:u32> <peer_limit:u16> <ready=1>`；
/// - 数据分片 `seq` 从 `2` 起按分片 `mod 256` 递增，每块 ACK 校验 `blk_seq = (block_idx + 2) & 0xFF`，终块回 `90 8B FF`。
pub(super) fn handle_ota_packet(st: &mut MockState, data: &[u8]) {
    if data == OTA_AUTH_HANDSHAKE {
        // 实机协议：Auth 仅解锁引擎，不回复任何 FF14 通知。
        st.ota_authed = true;
        st.ota_started = false;
        st.ota_expected_frag_seq = OTA_DATA_SEQ_START;
        st.ota_bytes_in_block = 0;
        st.ota_blocks_acked = 0;
        st.ota_commit_sent_at = None;
        return;
    }
    if !st.ota_authed || data.is_empty() {
        return;
    }
    if data == OTA_VERSION_QUERY {
        st.ota_rx_queue.push_back(OTA_VERSION_REPLY.to_vec());
        return;
    }
    if data.len() == OTA_START_REQ_LEN
        && data[0..OTA_START_PREFIX.len()] == OTA_START_PREFIX
        && data[3..5] == OTA_ENGINE_VERSION.to_le_bytes()
    {
        st.ota_started = true;
        st.ota_expected_frag_seq = OTA_DATA_SEQ_START;
        st.ota_bytes_in_block = 0;
        st.ota_blocks_acked = 0;
        let mut rsp = [0_u8; OTA_START_REPLY_LEN];
        rsp[0..OTA_START_PREFIX.len()].copy_from_slice(&OTA_START_PREFIX);
        rsp[3..7].copy_from_slice(&0_u32.to_le_bytes()); // cursor = 0
        #[allow(clippy::cast_possible_truncation)]
        rsp[7..11].copy_from_slice(&(FOT_BLOCK_SIZE as u32).to_le_bytes()); // block = 512
        rsp[11..13].copy_from_slice(&st.peer_ota_limit.to_le_bytes());
        rsp[13] = 1; // ready = 1
        st.ota_rx_queue.push_back(rsp.to_vec());
        return;
    }
    if !st.ota_started {
        return;
    }

    match data[0] {
        OTA_FRAG_FIRST_OPCODE if data.len() >= OTA_FRAG_FIRST_HDR_LEN => {
            let seq = data[1];
            if seq != st.ota_expected_frag_seq {
                push_sequence_error(st);
                return;
            }
            st.ota_expected_frag_seq = st.ota_expected_frag_seq.wrapping_add(1);
            st.ota_bytes_in_block = data.len() - OTA_FRAG_FIRST_HDR_LEN;
            if st.ota_bytes_in_block >= FOT_BLOCK_SIZE {
                ack_ota_block(st);
            }
        }
        OTA_FRAG_CONT_OPCODE if data.len() >= OTA_FRAG_CONT_HDR_LEN => {
            let seq = data[1];
            if seq != st.ota_expected_frag_seq {
                push_sequence_error(st);
                return;
            }
            st.ota_expected_frag_seq = st.ota_expected_frag_seq.wrapping_add(1);
            st.ota_bytes_in_block += data.len() - OTA_FRAG_CONT_HDR_LEN;
            if st.ota_bytes_in_block >= FOT_BLOCK_SIZE {
                ack_ota_block(st);
            }
        }
        _ => {}
    }
}

fn push_sequence_error(st: &mut MockState) {
    #[allow(clippy::cast_possible_truncation)]
    let blk_seq = ((st.ota_blocks_acked + usize::from(OTA_DATA_SEQ_START)) & 0xFF) as u8;
    st.ota_rx_queue
        .push_back(vec![OTA_ACK_OPCODE, blk_seq, MOCK_OTA_ERR_SEQUENCE]);
}

fn ack_ota_block(st: &mut MockState) {
    let block_idx = st.ota_blocks_acked;
    st.ota_bytes_in_block = 0;

    #[allow(clippy::cast_possible_truncation)]
    let default_blk_seq = ((block_idx + usize::from(OTA_DATA_SEQ_START)) & 0xFF) as u8;
    let blk_seq = st
        .ota_wrong_seq_injections
        .remove(&block_idx)
        .unwrap_or(default_blk_seq);

    if let Some(err_code) = st.ota_error_injections.remove(&block_idx) {
        st.ota_rx_queue
            .push_back(vec![OTA_ACK_OPCODE, blk_seq, err_code]);
        return;
    }

    st.ota_blocks_acked += 1;
    if st.ota_blocks_acked >= st.ota_total_blocks {
        st.ota_commit_sent_at = Some(Instant::now());
        if blk_seq == OTA_FINAL_COMMIT_ACK[1] {
            st.ota_rx_queue.push_back(OTA_FINAL_COMMIT_ACK.to_vec());
        } else {
            st.ota_rx_queue
                .push_back(vec![OTA_ACK_OPCODE, blk_seq, OTA_STATUS_FINAL_COMMIT]);
        }
    } else {
        st.ota_rx_queue
            .push_back(vec![OTA_ACK_OPCODE, blk_seq, OTA_STATUS_OK]);
    }
}
