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


def _biquad_max_pole_radius(fw_words: tuple[int, int, int, int, int]) -> float:
    """按固件 Q5.27 词序 (b0, b2, -a1, b1, -a2) 精确求解特征方程 z^2 + a1*z + a2 = 0 的最大极点模长。"""
    scale = float(1 << 27)
    a1 = -fw_words[2] / scale
    a2 = -fw_words[4] / scale
    disc = a1 * a1 - 4.0 * a2
    if disc >= 0.0:
        s = math.sqrt(disc)
        z1 = (-a1 + s) * 0.5
        z2 = (-a1 - s) * 0.5
        return max(abs(z1), abs(z2))
    # 共轭复根：|z1| = |z2| = sqrt(a2)
    return math.sqrt(max(a2, 0.0))


def _assert_biquad_stable(
    fw_words: tuple[int, int, int, int, int],
    label: str,
    *,
    max_pole_radius: float = 0.9999,
) -> float:
    """校验固件 Q5.27 Biquad (b0, b2, -a1, b1, -a2) 无饱和发散、满足 Schur-Cohn 且 |z|_max < max_pole_radius。"""
    for idx, w in enumerate(fw_words):
        assert w not in (0x7FFFFFFF, -0x80000000), (
            f"IIR 系数饱和/NaN 溢出 [{label}]: word[{idx}]={w:#x}, words={[hex(x & 0xFFFFFFFF) for x in fw_words]}"
        )
    scale = float(1 << 27)
    a1 = -fw_words[2] / scale
    a2 = -fw_words[4] / scale
    assert abs(a2) < 1.0 and abs(a1) < 1.0 + a2, (
        f"IIR 极点不稳定 [{label}]: a1={a1:.6f}, a2={a2:.6f}, words={[hex(w & 0xFFFFFFFF) for w in fw_words]}"
    )
    radius = _biquad_max_pole_radius(fw_words)
    assert math.isfinite(radius) and radius < max_pole_radius, (
        f"IIR 极点模长越界 [{label}]: |z|_max={radius:.6f} >= {max_pole_radius}"
    )
    return radius


def _simulate_biquad_cascade(
    sections_fw_words: list[tuple[int, int, int, int, int]],
    samples: list[float],
    *,
    pre_gain_linear: float = 1.0,
) -> list[float]:
    """按固件 Q5.27 词序 (b0, b2, -a1, b1, -a2) 级联执行 Direct Form I 时域差分方程。"""
    scale = float(1 << 27)
    coeffs = [
        (w[0] / scale, w[3] / scale, w[1] / scale, -w[2] / scale, -w[4] / scale)
        for w in sections_fw_words
    ]
    buf = [x * pre_gain_linear for x in samples]
    for b0, b1, b2, a1, a2 in coeffs:
        x1 = x2 = y1 = y2 = 0.0
        nxt: list[float] = []
        for x0 in buf:
            y0 = b0 * x0 + b1 * x1 + b2 * x2 - a1 * y1 - a2 * y2
            if not math.isfinite(y0) or abs(y0) > 1e12:
                # 防止 IEEE-754 溢出成 Inf/NaN 丢掉发散样本，保留截断大值供调用者断言检测
                y0 = math.copysign(1e12, y0) if math.isfinite(y0) else float("inf")
            nxt.append(y0)
            x2, x1 = x1, x0
            y2, y1 = y1, y0
        buf = nxt
    return buf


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
