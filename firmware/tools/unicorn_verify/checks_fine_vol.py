"""Case U-12：全三档 0..100 精细主音量（0.50 dB/步）Unicorn 真二进制回归门禁。

覆盖：
  1. VOL_MAX (0x10024C00..0x10024C40) 初始化 100、HFP 缩放系数 0x4E4FB=6 与 HFP 0..15 线性安全；
  2. 全量 0..100 v2_vol_to_q15 / RAM bsp_set_volume_do (0x00024648) 扫描：单调性、v=0->0、
     v=100->0x5A9D（与原厂 1.2.5 满音逐比特一致）、每步 0.50 dB 精度、vol=101 安全拒收；
  3. AVRCP 0..100 <-> 0..127 零误差往返与 bsp_change_volume (0x10020F7C) 同源 Q15 + UAC GET_CUR 同步；
  4. 物理后置旋钮 bsp_volume_inc/dec (+-2/格，50 格满量程，0 与 100 干净钳位)；
  5. USB UAC1 初始化 (0x1000D16A) 在 vol=75 (>50) 下零越界读并同步 0x6200A；
  6. 首次从原厂 1.2.5 升级 (key 0x04=8, 0xE0=FF FF -> 50, 零写盘)、0xE0 损坏兜底与有效 0xE0 精确恢复；
  7. bsp_set_volume (0x10021020) 实时同步 0x6200A + 写回滚安全 key 0x04 (<=16) 与 key 0xE0 ([v, v^0xA5])。
"""
from __future__ import annotations

import math

from .emulator import RV32Emulator, create_v2_harness
from .rom_stubs import (
    A0,
    A1,
    DONE,
    FLASH,
    S0,
    S1,
    UC_HOOK_MEM_READ,
)


def _case_u12_fine_volume_suite(xcod: bytes, is_full: bool) -> dict:
    """对 v2-lite / v2-full / v2-debug 全三档执行 0..100 精细主音量全路径真二进制仿真验证。"""
    # ------------------------------------------------------------------
    # 1) VOL_MAX 冷启初始化 (0x10024C00..0x10024C40) 与 HFP 0..15 缩放器
    # ------------------------------------------------------------------
    for raw_sel in (0, 1):
        emu_init = RV32Emulator(xcod)
        emu_init.write_u(0x402B7, raw_sel, 1)  # boot_page[0x11F]
        emu_init.write_u(0x402B8, 16, 1)       # xcfg_default_vol
        emu_init.write_u(0x402BA, 16, 1)       # call_vol
        emu_init.u.reg_write(S1, 0x4E000)
        emu_init.run(FLASH + 0x24C00, stop=FLASH + 0x24C40)
        assert emu_init.read_u(0x402B7) == 100, f"raw_sel={raw_sel}: VOL_MAX 应为 100"
        assert emu_init.read_u(0x4E4FB) == 6, f"raw_sel={raw_sel}: HFP scale 应为 6"
        assert emu_init.read_u(0x402B8) == 16 and emu_init.read_u(0x402BA) == 16
        # HFP 0..15 -> 6..96 单调且 <= 100
        hfp_out = []
        for hv in range(16):
            res = emu_init.run(FLASH + 0x22020, stop=DONE, args=(hv,))
            hfp_out.append(res)
        assert hfp_out == [(h + 1) * 6 for h in range(16)] and max(hfp_out) <= 100

    # ------------------------------------------------------------------
    # 2) 全量 0..100 RAM bsp_set_volume_do (0x00024648) Q15 曲线验证
    # ------------------------------------------------------------------
    emu_q = RV32Emulator(xcod)
    emu_q.write_u(0x402B7, 100, 1)
    emu_q.write_u(0x4E4FA, 1, 1)  # 实机 MM3A boot_page[0x12B] = 1 -> ceiling idx = 3 (0x5A9D)
    emu_q.u.mem_write(0xE0938, b"\x82\x80")
    emu_q.custom_hooks[0xE0938] = lambda e, _a: (e.record("rom_dac_dvol", e.u.reg_read(A0)), e.ret(0), True)[2]
    emu_q.custom_hooks[0x25458] = lambda e, _a: (
        e.record("soft_vol", e.u.reg_read(A0), e.u.reg_read(A1)),
        e.ret(0),
        True,
    )[2]

    q15_curve: list[int] = []
    for vol in range(101):
        emu_q.calls.clear()
        emu_q.run(0x00024648, stop=DONE, args=(vol,), seed_sentinels=True)
        sv = emu_q.calls.get("soft_vol", [])
        assert len(sv) == 1 and sv[0][1] == 0, f"vol={vol}: soft_vol 异常 {sv}"
        q15_curve.append(sv[0][0])

    assert q15_curve[0] == 0x0000, f"vol=0 必须为 0x0000，实际 {q15_curve[0]:#x}"
    assert q15_curve[100] == 0x5A9D, f"vol=100 必须对齐原厂上限 0x5A9D，实际 {q15_curve[100]:#x}"
    max_step_err = 0.0
    max_step_err_ge10 = 0.0
    for v in range(1, 101):
        assert q15_curve[v] > q15_curve[v - 1], (
            f"Q15 非严格单调：v={v - 1}({q15_curve[v - 1]}) -> v={v}({q15_curve[v]})"
        )
        if v >= 2:
            step_db = 20.0 * math.log10(q15_curve[v] / q15_curve[v - 1])
            err = abs(step_db - 0.50)
            max_step_err = max(max_step_err, err)
            assert err <= 0.07, f"v={v - 1}->{v} 步进误差超限：{step_db:.4f} dB"
            if v >= 10:
                max_step_err_ge10 = max(max_step_err_ge10, err)
                assert err <= 0.03, f"v={v - 1}->{v} (>=10) 步进误差超限：{step_db:.4f} dB"
    span_db = 20.0 * math.log10(q15_curve[1] / q15_curve[100])
    assert abs(span_db - (-49.50)) <= 0.05, f"v=1..100 总跨度异常：{span_db:.4f} dB"

    # vol=101 越界必须被 bsp_set_volume_do 静默拒绝，不写 soft_vol
    emu_q.calls.clear()
    emu_q.run(0x00024648, stop=DONE, args=(101,), seed_sentinels=True)
    assert "soft_vol" not in emu_q.calls

    # ------------------------------------------------------------------
    # 3) AVRCP 0..100 <-> 0..127 零误差往返与 bsp_change_volume (0x10020F7C)
    # ------------------------------------------------------------------
    avrcp_mismatches = 0
    for vol in range(101):
        emu_q.write_u(0x4E4F1, vol, 1)
        avrcp_v = emu_q.run(FLASH + 0x2229E, stop=DONE, seed_sentinels=True)
        assert 0 <= avrcp_v <= 127
        emu_q.calls.clear()
        emu_q.messages.clear()
        emu_q.run(FLASH + 0x222DE, stop=DONE, args=(avrcp_v,), seed_sentinels=True)
        got_vol = emu_q.read_u(0x4E4F1)
        if got_vol != vol:
            avrcp_mismatches += 1
        sv = emu_q.calls.get("soft_vol", [])
        assert len(sv) == 1 and sv[0] == (q15_curve[vol], 0), (
            f"AVRCP vol={vol}: soft_vol={sv} != expected {q15_curve[vol]:#x}"
        )
        assert emu_q.read_i16(0x6200A) == (vol - 100) * 128, (
            f"AVRCP vol={vol}: UAC GET_CUR 0x6200A 未同步：{emu_q.read_i16(0x6200A)}"
        )
    assert avrcp_mismatches == 0, f"AVRCP 往返存在 {avrcp_mismatches} 处失配"

    # ------------------------------------------------------------------
    # 4) 物理后置旋钮 bsp_volume_inc / dec (+-2/格，50 格满量程，干净钳位)
    # ------------------------------------------------------------------
    assert emu_q.run(FLASH + 0x2107E, stop=DONE, args=(0,), seed_sentinels=True) == 2
    assert emu_q.run(FLASH + 0x2107E, stop=DONE, args=(50,), seed_sentinels=True) == 52
    assert emu_q.run(FLASH + 0x2107E, stop=DONE, args=(98,), seed_sentinels=True) == 100
    assert emu_q.run(FLASH + 0x2107E, stop=DONE, args=(99,), seed_sentinels=True) == 100
    assert emu_q.run(FLASH + 0x2107E, stop=DONE, args=(100,), seed_sentinels=True) == 100

    assert emu_q.run(FLASH + 0x21092, stop=DONE, args=(100,), seed_sentinels=True) == 98
    assert emu_q.run(FLASH + 0x21092, stop=DONE, args=(50,), seed_sentinels=True) == 48
    assert emu_q.run(FLASH + 0x21092, stop=DONE, args=(2,), seed_sentinels=True) == 0
    assert emu_q.run(FLASH + 0x21092, stop=DONE, args=(1,), seed_sentinels=True) == 0
    assert emu_q.run(FLASH + 0x21092, stop=DONE, args=(0,), seed_sentinels=True) == 0

    cur, clicks_up = 0, 0
    while cur < 100:
        cur = emu_q.run(FLASH + 0x2107E, stop=DONE, args=(cur,))
        clicks_up += 1
    assert clicks_up == 50 and cur == 100
    clicks_dn = 0
    while cur > 0:
        cur = emu_q.run(FLASH + 0x21092, stop=DONE, args=(cur,))
        clicks_dn += 1
    assert clicks_dn == 50 and cur == 0

    # ------------------------------------------------------------------
    # 5) USB UAC1 初始化 (0x1000D16A) 在 vol=75 (>50) 下零越界读并同步 0x6200A
    # ------------------------------------------------------------------
    oob_reads: list[int] = []
    emu_uac = RV32Emulator(xcod)
    emu_uac.write_u(0x402B7, 100, 1)
    emu_uac.write_u(0x4E4F1, 75, 1)

    def _watch_uac_table_read(_u, _access, address, _size, _value, _user) -> None:
        oob_reads.append(address)

    h_oob = emu_uac.u.hook_add(
        UC_HOOK_MEM_READ,
        _watch_uac_table_read,
        begin=FLASH + 0x0D1C4,
        end=FLASH + 0x0D290,
    )
    emu_uac.u.reg_write(S0, 0x62000)
    emu_uac.run(FLASH + 0x0D16A, stop=FLASH + 0x0D1A4)
    emu_uac.u.hook_del(h_oob)
    assert not oob_reads, f"USB UAC1 初始化仍读取旧查表区：{[hex(a) for a in oob_reads]}"
    assert emu_uac.read_u(0x62016) == 100
    assert emu_uac.read_u(0x6200D) == 75
    assert emu_uac.read_i16(0x6200A) == (75 - 100) * 128

    # ------------------------------------------------------------------
    # 6) 冷启恢复 (0x10024E34)：首次从 1.2.5 升级、损坏 0xE0 兜底与精确 0xE0 恢复
    # ------------------------------------------------------------------
    emu_b, st_b = create_v2_harness(xcod)
    # 6a) 首次从原厂 1.2.5 升级：0x4E4F1=8 (stock 0..16)，0xE0 空白 (0xFF, 0xFF) -> 50，零写盘
    st_b["nvram"].pop(0xE0, None)
    emu_b.write_u(0x4E4F1, 8, 1)
    emu_b.u.reg_write(S1, 0x4E4EC)
    emu_b.calls.clear()
    emu_b.run(FLASH + 0x24E34, stop=FLASH + 0x24E38, check_callee_saved=True)
    assert emu_b.read_u(0x4E4F1) == 50, f"原厂 v16=8 升级应换算为 50，实际 {emu_b.read_u(0x4E4F1)}"
    assert emu_b.read_i16(0x6200A) == -6400
    assert "cm_write" not in emu_b.calls and "cm_sync" not in emu_b.calls

    # 6b) 0xE0 校验坏块 (坏 XOR / 越界 101) -> 安全回退原厂换算，零写盘
    for bad_e0 in (bytes([35, 0x00]), bytes([101, 101 ^ 0xA5])):
        st_b["nvram"][0xE0] = bad_e0
        emu_b.write_u(0x4E4F1, 12, 1)
        emu_b.u.reg_write(S1, 0x4E4EC)
        emu_b.calls.clear()
        emu_b.run(FLASH + 0x24E34, stop=FLASH + 0x24E38, check_callee_saved=True)
        assert emu_b.read_u(0x4E4F1) == 75  # (12 * 100 + 8) >> 4 = 75
        assert "cm_write" not in emu_b.calls and "cm_sync" not in emu_b.calls

    # 6c) 合法 0xE0=[35, 35^0xA5] 优先恢复精确值 35（覆盖 0x04 的粗粒值 6）
    st_b["nvram"][0xE0] = bytes([35, 35 ^ 0xA5])
    emu_b.write_u(0x4E4F1, 6, 1)
    emu_b.u.reg_write(S1, 0x4E4EC)
    emu_b.calls.clear()
    emu_b.run(FLASH + 0x24E34, stop=FLASH + 0x24E38, check_callee_saved=True)
    assert emu_b.read_u(0x4E4F1) == 35
    assert emu_b.read_i16(0x6200A) == (35 - 100) * 128
    assert "cm_write" not in emu_b.calls and "cm_sync" not in emu_b.calls

    # ------------------------------------------------------------------
    # 7) 真 bsp_set_volume (0x10021020) 联动 nvram_vol_save (0x100247F8)：
    #    双键安全懒写 (0x04<=16 + 0xE0=[v, v^0xA5]) + UAC1 GET_CUR 实时同步
    # ------------------------------------------------------------------
    emu_s, st_s = create_v2_harness(xcod)
    emu_s.custom_hooks.pop(FLASH + 0x21020, None)  # 运行真实 bsp_set_volume
    emu_s.custom_hooks[0x247F0] = lambda e, _a: (e.ret(0), True)[1]
    emu_s.custom_hooks[0x25458] = lambda e, _a: (e.record("soft_vol", e.u.reg_read(A0)), e.ret(0), True)[2]
    emu_s.u.mem_write(0xE0938, b"\x82\x80")
    emu_s.custom_hooks[0xE0938] = lambda e, _a: (e.ret(0), True)[1]
    emu_s.write_u(0x4E4FA, 1, 1)
    emu_s.write_u(0x4E4F1, 50, 1)

    for target_vol, exp_v16 in ((0, 0), (35, 6), (50, 8), (100, 16)):
        emu_s.calls.clear()
        emu_s.run(FLASH + 0x21020, stop=DONE, args=(target_vol,), seed_sentinels=True)
        assert emu_s.read_u(0x4E4F1) == target_vol
        assert emu_s.read_u(0x6200D) == target_vol
        assert emu_s.read_i16(0x6200A) == (target_vol - 100) * 128
        assert emu_s.calls["soft_vol"][-1] == (q15_curve[target_vol],)
        assert st_s["nvram"][0x04] == bytes([exp_v16]), (
            f"vol={target_vol}: key 0x04 应为 {exp_v16}，实际 {st_s['nvram'][0x04].hex()}"
        )
        assert st_s["nvram"][0xE0] == bytes([target_vol, target_vol ^ 0xA5])
        assert "cm_sync" not in emu_s.calls

    return {
        "vol_max": 100,
        "q15_v0": hex(q15_curve[0]),
        "q15_v100": hex(q15_curve[100]),
        "span_db": round(span_db, 3),
        "max_step_err_db": round(max_step_err, 4),
        "max_step_err_ge10_db": round(max_step_err_ge10, 4),
        "avrcp_mismatches": avrcp_mismatches,
        "rotary_clicks_full_sweep": (clicks_up, clicks_dn),
        "uac_init_oob_reads": len(oob_reads),
        "is_full": is_full,
        "abi_checked_calls": emu_q.abi_checked_calls + emu_b.abi_checked_calls + emu_s.abi_checked_calls,
    }
