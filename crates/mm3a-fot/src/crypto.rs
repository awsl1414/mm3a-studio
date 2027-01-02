//! Bluetrum `.fot` 校验与加解密原语：`CRC-16/CCITT-FALSE`、对称 `LFSR` 与 SHA-256。

use std::fmt::Write as _;

use sha2::{Digest, Sha256};

use crate::layout::{CRC16_POLY, LFSR_POLY};

#[allow(clippy::cast_possible_truncation)]
const fn build_lfsr_table() -> [u32; 256] {
    let mut table = [0_u32; 256];
    let mut byte = 0_usize;
    while byte < 256 {
        let mut val = byte as u32;
        let mut bit = 0;
        while bit < 8 {
            val = (val >> 1) ^ if (val & 1) != 0 { LFSR_POLY } else { 0 };
            bit += 1;
        }
        table[byte] = val;
        byte += 1;
    }
    table
}

const LFSR_TABLE: [u32; 256] = build_lfsr_table();

/// 计算 `CRC-16/CCITT-FALSE`（多项式 `0x1021`，与 Python `binascii.crc_hqx` 一致）。
pub fn crc16_ccitt_false(data: &[u8], init: u16) -> u16 {
    let mut crc = init;
    for &byte in data {
        crc ^= u16::from(byte) << 8;
        for _ in 0..8 {
            if (crc & 0x8000) != 0 {
                crc = (crc << 1) ^ CRC16_POLY;
            } else {
                crc <<= 1;
            }
        }
    }
    crc
}

/// Bluetrum 对称按字节 `LFSR` 流密码（多项式 `0xA3000000`）。
pub fn lfsr_crypt(data: &[u8], key: u32) -> Vec<u8> {
    let mut out = data.to_vec();
    lfsr_crypt_in_place(&mut out, key);
    out
}

pub fn lfsr_crypt_in_place(buf: &mut [u8], key: u32) {
    let mut state = key;
    for byte in buf {
        let low = (state & 0xFF) as u8;
        *byte ^= low;
        state = (state >> 8) ^ LFSR_TABLE[usize::from(low)];
    }
}

pub fn sha256_hex(data: &[u8]) -> String {
    let digest = Sha256::digest(data);
    let mut hex = String::with_capacity(digest.len() * 2);
    for b in digest {
        let _ = write!(&mut hex, "{b:02x}");
    }
    hex
}

pub(crate) fn read_u16_le(buf: &[u8], offset: usize) -> u16 {
    u16::from_le_bytes([buf[offset], buf[offset + 1]])
}

pub(crate) fn read_u32_le(buf: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes([
        buf[offset],
        buf[offset + 1],
        buf[offset + 2],
        buf[offset + 3],
    ])
}

pub(crate) fn write_u16_le(buf: &mut [u8], offset: usize, val: u16) {
    buf[offset..offset + 2].copy_from_slice(&val.to_le_bytes());
}

/// 严格 fail-closed 十六进制字符串 serde 编解码器（供 `PatchChunk` JSON 唯一真相源使用）。
///
/// 序列化恒输出小写十六进制字符串；反序列化拒绝非字符串、奇数长度与任何非 ASCII 十六进制字符（含空白）。
pub(crate) mod serde_hex {
    use std::fmt::{self, Write as _};

    use serde::de::{Error as DeError, Visitor};
    use serde::{Deserializer, Serializer};

    fn decode_hex_nibble(byte: u8) -> Option<u8> {
        match byte {
            b'0'..=b'9' => Some(byte - b'0'),
            b'a'..=b'f' => Some(byte - b'a' + 10),
            b'A'..=b'F' => Some(byte - b'A' + 10),
            _ => None,
        }
    }

    pub(crate) fn serialize<S>(bytes: &[u8], serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        let mut hex = String::with_capacity(bytes.len() * 2);
        for &byte in bytes {
            let _ = write!(&mut hex, "{byte:02x}");
        }
        serializer.serialize_str(&hex)
    }

    pub(crate) fn deserialize<'de, D>(deserializer: D) -> Result<Vec<u8>, D::Error>
    where
        D: Deserializer<'de>,
    {
        struct HexBytesVisitor;

        impl Visitor<'_> for HexBytesVisitor {
            type Value = Vec<u8>;

            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str("an even-length ASCII hexadecimal string")
            }

            fn visit_str<E>(self, value: &str) -> Result<Self::Value, E>
            where
                E: DeError,
            {
                let raw = value.as_bytes();
                let (pairs, remainder) = raw.as_chunks::<2>();
                if !remainder.is_empty() {
                    return Err(E::custom(format!(
                        "十六进制字节串长度必须为偶数，实际为 {} 字符",
                        raw.len()
                    )));
                }
                let mut out = Vec::with_capacity(pairs.len());
                for (pair_idx, &[hi_byte, lo_byte]) in pairs.iter().enumerate() {
                    let Some(hi) = decode_hex_nibble(hi_byte) else {
                        return Err(E::custom(format!(
                            "十六进制字节串第 {} 字符含非法字符 0x{hi_byte:02X}",
                            pair_idx * 2,
                        )));
                    };
                    let Some(lo) = decode_hex_nibble(lo_byte) else {
                        return Err(E::custom(format!(
                            "十六进制字节串第 {} 字符含非法字符 0x{lo_byte:02X}",
                            pair_idx * 2 + 1,
                        )));
                    };
                    out.push((hi << 4) | lo);
                }
                Ok(out)
            }
        }

        deserializer.deserialize_str(HexBytesVisitor)
    }
}
