"""18 段硬件 PEQ 验证使用的 RBJ Biquad 系数计算、极点稳定性与幅频响应数学工具。"""
from __future__ import annotations

import cmath
import math

def _rbj_biquad_fw_order(
    freq_hz: float,
    q: float,
    gain_db: float,
    type_internal: int,
    fs: float = 48000.0,
) -> tuple[float, float, float, float, float]:
    """独立 Python RBJ 双二阶公式，输出对齐固件 0x10026178 词序 (b0, b2, -b1, a1, -a2)。"""
    if type_internal == 0xFF:
        return (1.0, 0.0, 0.0, 0.0, 0.0)
    a = 10.0 ** (gain_db / 40.0)
    w0 = 2.0 * math.pi * freq_hz / fs
    cw = math.cos(w0)
    sw = math.sin(w0)
    alpha = sw / (2.0 * q)
    if type_internal == 0:  # Peaking
        b0, b1, b2 = 1.0 + alpha * a, -2.0 * cw, 1.0 - alpha * a
        a0, a1, a2 = 1.0 + alpha / a, -2.0 * cw, 1.0 - alpha / a
    elif type_internal == 1:  # LowPass
        b0, b1, b2 = (1.0 - cw) / 2.0, 1.0 - cw, (1.0 - cw) / 2.0
        a0, a1, a2 = 1.0 + alpha, -2.0 * cw, 1.0 - alpha
    elif type_internal == 2:  # HighPass
        b0, b1, b2 = (1.0 + cw) / 2.0, -(1.0 + cw), (1.0 + cw) / 2.0
        a0, a1, a2 = 1.0 + alpha, -2.0 * cw, 1.0 - alpha
    elif type_internal == 3:  # LowShelf
        s = 2.0 * math.sqrt(a) * alpha
        b0 = a * ((a + 1.0) - (a - 1.0) * cw + s)
        b1 = 2.0 * a * ((a - 1.0) - (a + 1.0) * cw)
        b2 = a * ((a + 1.0) - (a - 1.0) * cw - s)
        a0 = (a + 1.0) + (a - 1.0) * cw + s
        a1 = -2.0 * ((a - 1.0) + (a + 1.0) * cw)
        a2 = (a + 1.0) + (a - 1.0) * cw - s
    elif type_internal == 4:  # HighShelf
        s = 2.0 * math.sqrt(a) * alpha
        b0 = a * ((a + 1.0) + (a - 1.0) * cw + s)
        b1 = -2.0 * a * ((a - 1.0) + (a + 1.0) * cw)
        b2 = a * ((a + 1.0) + (a - 1.0) * cw - s)
        a0 = (a + 1.0) - (a - 1.0) * cw + s
        a1 = 2.0 * ((a - 1.0) - (a + 1.0) * cw)
        a2 = (a + 1.0) - (a - 1.0) * cw - s
    else:
        raise ValueError(f"未知内部滤波类型：{type_internal}")
    return (b0 / a0, b2 / a0, -(a1 / a0), b1 / a0, -(a2 / a0))


def _assert_biquad_stable(fw_words: tuple[int, int, int, int, int], label: str) -> None:
    """校验固件 Q5.27 Biquad (b0, b2, -a1, b1, -a2) 满足 Schur-Cohn 极点稳定条件：|a2| < 1 且 |a1| < 1 + a2。"""
    scale = float(1 << 27)
    a1 = -fw_words[2] / scale
    a2 = -fw_words[4] / scale
    assert abs(a2) < 1.0 and abs(a1) < 1.0 + a2, (
        f"IIR 极点不稳定 [{label}]: a1={a1:.6f}, a2={a2:.6f}, words={[hex(w & 0xFFFFFFFF) for w in fw_words]}"
    )


def _fw_biquad_mag_db(fw_words: tuple[int, int, int, int, int], freq: float, fs: float = 48000.0) -> float:
    """按固件 0x10026178 词序 (b0, b2, -a1, b1, -a2) 计算单段 Q5.27 Biquad 在 freq Hz 的幅频响应 (dB)。"""
    scale = float(1 << 27)
    b0 = fw_words[0] / scale
    b2 = fw_words[1] / scale
    a1 = -fw_words[2] / scale
    b1 = fw_words[3] / scale
    a2 = -fw_words[4] / scale
    w = 2.0 * math.pi * freq / fs
    z1 = cmath.exp(-1j * w)
    z2 = z1 * z1
    h = (b0 + b1 * z1 + b2 * z2) / (1.0 + a1 * z1 + a2 * z2)
    return 20.0 * math.log10(max(abs(h), 1e-12))
