// @vitest-environment node
import { describe, expect, it } from 'vitest';
import { resolvePoseFromExpression } from '../../components/mascot/mascot-art-palettes';
import { capabilitiesForTrack, createDisconnectedSnapshot, INPUT_SOURCE_MAP } from '../constants';
import { enUS, zhCN } from '../i18n';
import {
  computeDragTiltDeg,
  createInitialPetMachineState,
  dampDragTiltDeg,
  dockEdgeToPoseAndFacing,
  MASCOT_DEPARTURE_REASONS,
  MASCOT_DOCK_HIT_BOUNDS,
  MASCOT_RETURN_REASONS,
  PET_MACHINE_CONSTANTS,
  resolveDepartureReason,
  resolveReturnReason,
  shouldRunParticleLoop,
  stepPetMachine,
  trimDockedCharacterHitRect,
} from '../mascot-pet-machine';
import {
  diffSnapshotToReaction,
  formatDepartureNote,
  formatDepartureSpeech,
  formatDepartureTag,
  formatReactionMessage,
  formatReturnLandedNote,
  formatReturnSpeech,
  HIGH_VOLUME_CARE_STEP,
} from '../mascot-reactions';
import type { MascotAnchorEventDto, StudioSnapshotDto } from '../types';

function makeOnlineSnapshot(overrides: Partial<StudioSnapshotDto> = {}): StudioSnapshotDto {
  const base = createDisconnectedSnapshot();
  return {
    ...base,
    connected: true,
    firmwareTrack: 'V2Full',
    capabilities: capabilitiesForTrack('V2Full'),
    masterVolume: 10,
    inputSource: 'Usb',
    ...overrides,
  };
}

function makeContext(overrides: Partial<Parameters<typeof stepPetMachine>[2]> = {}) {
  return {
    connected: true,
    muted: false,
    vuLevel: 0,
    audioReactive: true,
    otaPhase: 'idle',
    roamingEnabled: true,
    dockPopoverEnabled: true,
    reducedMotion: false,
    now: new Date(2026, 5, 10, 14, 0),
    random: () => 0.25,
    ...overrides,
  };
}

function makeAnchor(
  seq: number,
  popoverVisible: boolean,
  edge: 'top_peek' | 'left_peek' | 'right_peek' | 'bottom_peek' = 'left_peek',
): MascotAnchorEventDto {
  return {
    seq,
    reason: popoverVisible ? 'popover_shown' : 'popover_hidden',
    popover: {
      visible: popoverVisible,
      logicalX: 1040,
      logicalY: edge === 'top_peek' ? 320 : 32,
      logicalWidth: 360,
      logicalHeight: 520,
      scaleFactor: 2,
    },
    main: {
      visible: true,
      logicalX: 120,
      logicalY: 100,
      logicalWidth: 1220,
      logicalHeight: 780,
      scaleFactor: 2,
    },
    workArea: { x: 0, y: 25, width: 1440, height: 875 },
    recommendedDock: popoverVisible
      ? {
          edge,
          logicalX: 900,
          logicalY: 56,
          facing: edge === 'right_peek' ? 'left' : 'right',
        }
      : null,
  };
}

describe('MascotPetMachine 状态转换、停靠优先级与无障碍降级', () => {
  it('覆盖全部 4 方向悬浮窗停靠映射与失序 anchor seq 丢弃', () => {
    expect(dockEdgeToPoseAndFacing('top_peek')).toEqual({ pose: 'dock_top', facing: 'right' });
    expect(dockEdgeToPoseAndFacing('left_peek')).toEqual({ pose: 'dock_side', facing: 'right' });
    expect(dockEdgeToPoseAndFacing('right_peek')).toEqual({ pose: 'dock_side', facing: 'left' });
    expect(dockEdgeToPoseAndFacing('bottom_peek')).toEqual({ pose: 'sit_sleep', facing: 'right' });

    const ctx = makeContext();
    let state = createInitialPetMachineState(() => 0.5);

    const docked = stepPetMachine(
      state,
      { type: 'anchor_update', anchor: makeAnchor(5, true, 'top_peek'), dockedText: 'docked' },
      ctx,
    );
    expect(docked.next.state).toBe('docked_popover');
    expect(docked.next.pose).toBe('dock_top');
    expect(docked.emitBubble).toBe('docked');

    // 旧序列号（seq=3 <= 5）严格丢弃，不破坏当前停靠态
    const stale = stepPetMachine(
      docked.next,
      { type: 'anchor_update', anchor: makeAnchor(3, false), goodbyeText: 'bye' },
      ctx,
    );
    expect(stale.next.state).toBe('docked_popover');
    expect(stale.next.lastAnchorSeq).toBe(5);

    // 新序列号（seq=6）关闭浮窗：播放挥手告别并回到自由态
    const hidden = stepPetMachine(
      stale.next,
      { type: 'anchor_update', anchor: makeAnchor(6, false), goodbyeText: 'bye' },
      ctx,
    );
    expect(hidden.next.state).toBe('reacting_event');
    expect(hidden.next.pose).toBe('wave_bye');
    expect(hidden.next.dockEdge).toBeNull();
    expect(hidden.emitBubble).toBe('bye');

    state = hidden.next;
    const afterBye = stepPetMachine(
      state,
      { type: 'tick', dtMs: PET_MACHINE_CONSTANTS.POPOVER_GOODBYE_MS + 100 },
      ctx,
    );
    expect(afterBye.next.state).toBe('idle_stand');
  });

  it('OTA 活动期拥有最高优先级：立即暂停自由漫步并转入静默护航态', () => {
    const initial = createInitialPetMachineState(() => 0);
    const walking = {
      ...initial,
      state: 'roam_walk' as const,
      pose: 'walk' as const,
      roamRemainingPx: 180,
    };

    const duringOta = stepPetMachine(
      walking,
      { type: 'tick', dtMs: 100 },
      makeContext({ otaPhase: 'streaming' }),
    );
    expect(duringOta.next.state).toBe('ota_escort');
    expect(duringOta.next.pose).toBe('guard_focus');
    expect(duringOta.roamDeltaX).toBe(0);
    expect(
      shouldRunParticleLoop({
        state: duringOta.next.state,
        vuLevel: 0.9,
        audioReactive: true,
        muted: false,
        activeParticleCount: 0,
        reducedMotion: false,
      }),
    ).toBe(false);
  });

  it('拖拽拎起动态倾角受速度与 reducedMotion 约束，松手支持磁吸停靠或底边落坐', () => {
    expect(computeDragTiltDeg(1000, false)).toBe(-PET_MACHINE_CONSTANTS.MAX_DRAG_TILT_DEG);
    expect(computeDragTiltDeg(-1000, false)).toBe(PET_MACHINE_CONSTANTS.MAX_DRAG_TILT_DEG);
    expect(computeDragTiltDeg(800, true)).toBe(0);

    const ctx = makeContext();
    let s = createInitialPetMachineState(() => 0.5);
    s = stepPetMachine(s, { type: 'drag_start' }, ctx).next;
    expect(s.state).toBe('dragging');
    expect(s.pose).toBe('drag_dangle');

    s = stepPetMachine(s, { type: 'drag_move', vxPxPerSec: 300 }, ctx).next;
    expect(s.facing).toBe('right');
    expect(s.dragTiltDeg).toBeLessThan(0);

    // 磁吸至悬浮窗右侧探头
    const docked = stepPetMachine(
      s,
      { type: 'drag_end', dockedToPopover: true, dockEdge: 'right_peek', nearBottomEdge: false },
      ctx,
    ).next;
    expect(docked.state).toBe('docked_popover');
    expect(docked.pose).toBe('dock_side');
    expect(docked.facing).toBe('left');
    expect(docked.dragTiltDeg).toBe(0);

    // 靠近屏幕底边松手 -> sit_rest
    const sat = stepPetMachine(
      s,
      { type: 'drag_end', dockedToPopover: false, dockEdge: null, nearBottomEdge: true },
      ctx,
    ).next;
    expect(sat.state).toBe('sit_rest');
    expect(sat.pose).toBe('sit_sleep');
  });

  it('拖离可见悬浮窗后收到 drag_settled 无推荐停靠事件时保持自由态，绝不悬空误切 dock_side', () => {
    const ctx = makeContext();
    let s = createInitialPetMachineState(() => 0.5);

    // 1. 先停靠在左侧
    s = stepPetMachine(
      s,
      { type: 'anchor_update', anchor: makeAnchor(1, true, 'left_peek'), dockedText: 'docked' },
      ctx,
    ).next;
    expect(s.state).toBe('docked_popover');
    expect(s.pose).toBe('dock_side');

    // 2. 拖离副板并松手在空白桌面
    s = stepPetMachine(s, { type: 'drag_start' }, ctx).next;
    s = stepPetMachine(
      s,
      { type: 'drag_end', dockedToPopover: false, dockEdge: null, nearBottomEdge: false },
      ctx,
    ).next;
    expect(s.state).toBe('idle_stand');
    expect(s.pose).toBe('idle');

    // 3. 随后收到宿主 DragSettled 锚点事件（popover 仍可见，但 recommendedDock 为 null）
    const detachedAnchor: MascotAnchorEventDto = {
      ...makeAnchor(2, true, 'left_peek'),
      reason: 'drag_settled',
      recommendedDock: null,
    };
    const afterSettle = stepPetMachine(s, { type: 'anchor_update', anchor: detachedAnchor }, ctx);
    expect(afterSettle.next.state).toBe('idle_stand');
    expect(afterSettle.next.pose).toBe('idle');
    expect(afterSettle.next.dockEdge).toBeNull();

    // 4. 若停靠态直接收到无推荐停靠的 drag_settled，应主动释放为 idle_stand
    const dockedAgain = stepPetMachine(
      afterSettle.next,
      { type: 'anchor_update', anchor: makeAnchor(3, true, 'left_peek') },
      ctx,
    ).next;
    expect(dockedAgain.state).toBe('docked_popover');
    const released = stepPetMachine(
      dockedAgain,
      {
        type: 'anchor_update',
        anchor: { ...detachedAnchor, seq: 4 },
      },
      ctx,
    ).next;
    expect(released.state).toBe('idle_stand');
    expect(released.pose).toBe('idle');
    expect(released.dockEdge).toBeNull();
  });

  it('trimDockedCharacterHitRect 在贴边停靠时精确裁剪面向悬浮窗侧留白，零越界吞点击', () => {
    // 184×184 角色按钮带 ±4 px 扩边后的原始命中矩形
    const rawCharHit = { x: 34, y: 88, width: 192, height: 192 };

    const leftTrimmed = trimDockedCharacterHitRect(rawCharHit, 'docked_popover', 'left_peek');
    expect(leftTrimmed.x).toBe(MASCOT_DOCK_HIT_BOUNDS.SIDE_OUTER_MARGIN_PX);
    expect(leftTrimmed.x + leftTrimmed.width).toBe(MASCOT_DOCK_HIT_BOUNDS.LEFT_SEAM_LOCAL_X);

    const rightTrimmed = trimDockedCharacterHitRect(rawCharHit, 'docked_popover', 'right_peek');
    expect(rightTrimmed.x).toBe(MASCOT_DOCK_HIT_BOUNDS.RIGHT_SEAM_LOCAL_X);
    expect(rightTrimmed.x + rightTrimmed.width).toBe(
      MASCOT_DOCK_HIT_BOUNDS.STAGE_WIDTH - MASCOT_DOCK_HIT_BOUNDS.SIDE_OUTER_MARGIN_PX,
    );

    const topTrimmed = trimDockedCharacterHitRect(rawCharHit, 'docked_popover', 'top_peek');
    expect(topTrimmed.y + topTrimmed.height).toBe(MASCOT_DOCK_HIT_BOUNDS.TOP_SEAM_LOCAL_Y);

    // 停靠原地摸头反应期间仍保持裁剪
    const reactingTrimmed = trimDockedCharacterHitRect(rawCharHit, 'reacting_event', 'left_peek');
    expect(reactingTrimmed.x + reactingTrimmed.width).toBe(
      MASCOT_DOCK_HIT_BOUNDS.LEFT_SEAM_LOCAL_X,
    );

    // 自由态或拖拽中不裁剪
    expect(trimDockedCharacterHitRect(rawCharHit, 'idle_stand', null)).toEqual(rawCharHit);
    expect(trimDockedCharacterHitRect(rawCharHit, 'dragging', 'left_peek')).toEqual(rawCharHit);
  });

  it('自由漫步、深夜微眠与 prefers-reduced-motion 节能降级符合规范', () => {
    const start = {
      ...createInitialPetMachineState(() => 0.2),
      nextRoamDelayMs: 50,
    };

    // reducedMotion=true 时禁止触发自由漫步与粒子 RAF 循环
    const noRoam = stepPetMachine(
      start,
      { type: 'tick', dtMs: 100 },
      makeContext({ reducedMotion: true }),
    );
    expect(noRoam.next.state).toBe('idle_stand');
    expect(
      shouldRunParticleLoop({
        state: 'music_groove',
        vuLevel: 0.9,
        audioReactive: true,
        muted: false,
        activeParticleCount: 4,
        reducedMotion: true,
      }),
    ).toBe(false);

    // 正常模式触发漫步并产出水平位移
    const startedWalk = stepPetMachine(start, { type: 'tick', dtMs: 100 }, makeContext());
    expect(startedWalk.next.state).toBe('roam_walk');
    expect(startedWalk.next.pose).toBe('walk');

    const walked = stepPetMachine(startedWalk.next, { type: 'tick', dtMs: 500 }, makeContext());
    expect(Math.abs(walked.roamDeltaX)).toBeGreaterThan(10);

    // 深夜 02:30 自动进入 sleep_doze
    const night = stepPetMachine(
      createInitialPetMachineState(),
      { type: 'tick', dtMs: 100 },
      makeContext({ now: new Date(2026, 5, 10, 2, 30) }),
    );
    expect(night.next.state).toBe('sleep_doze');
    expect(night.next.pose).toBe('sit_sleep');
    expect(night.next.isNightSleep).toBe(true);
  });

  it('resolvePoseFromExpression 覆盖所有基础设备表情映射', () => {
    expect(resolvePoseFromExpression('happy_tap')).toBe('happy_tap');
    expect(resolvePoseFromExpression('listening')).toBe('listen_groove');
    expect(resolvePoseFromExpression('muted')).toBe('mute_shush');
    expect(resolvePoseFromExpression('guarding_flash')).toBe('guard_focus');
    expect(resolvePoseFromExpression('ota_escort')).toBe('guard_focus');
    expect(resolvePoseFromExpression('night_owl')).toBe('sit_sleep');
    expect(resolvePoseFromExpression('calm')).toBe('idle');
  });
});

describe('MascotReactionEngine 快照差分联动与双语合规校验', () => {
  it('正常调音量打拍子，高音量（≥14 档）捂耳护耳提醒，静音嘘手势，切源同步 LED 色', () => {
    const base = makeOnlineSnapshot({ masterVolume: 10, inputSource: 'Usb', muted: false });

    const volNormal = diffSnapshotToReaction(base, makeOnlineSnapshot({ masterVolume: 12 }));
    expect(volNormal?.kind).toBe('volume_normal');
    expect(volNormal?.pose).toBe('listen_groove');
    expect(volNormal?.particleKind).toBe('notes');

    const volHigh = diffSnapshotToReaction(
      base,
      makeOnlineSnapshot({ masterVolume: HIGH_VOLUME_CARE_STEP }),
    );
    expect(volHigh?.kind).toBe('volume_high_care');
    expect(volHigh?.pose).toBe('guard_focus');

    // 100 档精细模式下按 >=85% 比例判定：14/100（14% 低音量）绝不误触发高音量护耳，85/100 才触发
    const fineBase = makeOnlineSnapshot({
      masterVolume: 10,
      masterVolumeMax: 100,
      inputSource: 'Usb',
      muted: false,
    });
    const fineQuiet14 = diffSnapshotToReaction(
      fineBase,
      makeOnlineSnapshot({ masterVolume: 14, masterVolumeMax: 100 }),
    );
    expect(fineQuiet14?.kind).toBe('volume_normal');
    const fine84 = diffSnapshotToReaction(
      fineBase,
      makeOnlineSnapshot({ masterVolume: 84, masterVolumeMax: 100 }),
    );
    expect(fine84?.kind).toBe('volume_normal');
    const fine85 = diffSnapshotToReaction(
      fineBase,
      makeOnlineSnapshot({ masterVolume: 85, masterVolumeMax: 100 }),
    );
    expect(fine85?.kind).toBe('volume_high_care');
    expect(fine85?.pose).toBe('guard_focus');

    const muted = diffSnapshotToReaction(base, makeOnlineSnapshot({ muted: true }));
    expect(muted?.kind).toBe('muted');
    expect(muted?.pose).toBe('mute_shush');
    expect(muted?.particleKind).toBe('none');

    const switchedBt = diffSnapshotToReaction(
      base,
      makeOnlineSnapshot({ inputSource: 'Bluetooth' }),
    );
    expect(switchedBt?.kind).toBe('input_switched');
    expect(switchedBt?.ledColorHex).toBe(INPUT_SOURCE_MAP.Bluetooth.ledColorHex);

    const eqChanged = diffSnapshotToReaction(base, makeOnlineSnapshot({ eqPreset: 'Music' }));
    expect(eqChanged?.kind).toBe('eq_changed');
    expect(eqChanged?.pose).toBe('happy_tap');

    const otaStarted = diffSnapshotToReaction(
      base,
      makeOnlineSnapshot({ ota: { ...base.ota, phase: 'handshaking' } }),
    );
    expect(otaStarted?.kind).toBe('ota_escort');
    expect(otaStarted?.pose).toBe('guard_focus');

    // 验证全部派生双语台词非空且零感叹号
    for (const reaction of [volNormal, volHigh, muted, switchedBt, eqChanged, otaStarted]) {
      expect(reaction).not.toBeNull();
      if (!reaction) continue;
      const zh = formatReactionMessage(reaction, zhCN);
      const en = formatReactionMessage(reaction, enUS);
      expect(zh.length).toBeGreaterThan(4);
      expect(en.length).toBeGreaterThan(4);
      expect(zh).not.toMatch(/[!！]/);
      expect(en).not.toMatch(/[!！]/);
    }
  });
});

describe('二次元离位/归位理由自动推理、过渡阶段与趣味互动', () => {
  const daytime = new Date(2026, 5, 10, 14, 0);
  const lateNight = new Date(2026, 5, 10, 2, 15);

  it('resolveDepartureReason 与 resolveReturnReason 覆盖全部 10 种情境并尊重显式理由', () => {
    const baseCtx = {
      connected: true,
      muted: false,
      vuLevel: 0,
      audioReactive: true,
      activeSection: 'console' as const,
      otaPhase: 'idle',
      popoverVisible: false,
      pureMonitorMode: false,
      ambientActive: false,
      idleElapsedMs: 0,
      now: daytime,
    };

    expect(resolveDepartureReason(baseCtx)).toBe('user_summon');
    expect(resolveDepartureReason({ ...baseCtx, popoverVisible: true })).toBe('popover_visit');
    expect(resolveDepartureReason({ ...baseCtx, vuLevel: 0.45 })).toBe('music_groove');
    expect(resolveDepartureReason({ ...baseCtx, ambientActive: true })).toBe('weather_wonder');
    expect(
      resolveDepartureReason({
        ...baseCtx,
        idleElapsedMs: PET_MACHINE_CONSTANTS.CURIOUS_PATROL_IDLE_MS,
      }),
    ).toBe('curious_patrol');
    expect(resolveDepartureReason({ ...baseCtx, vuLevel: 0.9 }, 'curious_patrol')).toBe(
      'curious_patrol',
    );

    expect(resolveReturnReason(baseCtx)).toBe('user_recall');
    expect(resolveReturnReason({ ...baseCtx, pureMonitorMode: true })).toBe('pure_monitor');
    expect(resolveReturnReason({ ...baseCtx, activeSection: 'eq_community' })).toBe('focus_tuning');
    expect(resolveReturnReason({ ...baseCtx, otaPhase: 'streaming' })).toBe('focus_tuning');
    expect(resolveReturnReason({ ...baseCtx, now: lateNight })).toBe('sleepy_rest');
    expect(resolveReturnReason({ ...baseCtx, connected: false })).toBe('sleepy_rest');
    expect(resolveReturnReason(baseCtx, 'drag_home')).toBe('drag_home');
  });

  it('全部离位与归位理由在双语下均非空、零感叹号且英文无汉字残留', () => {
    const cjk = /[\u4e00-\u9fff]/;
    for (const reason of MASCOT_DEPARTURE_REASONS) {
      for (const fn of [formatDepartureSpeech, formatDepartureNote, formatDepartureTag]) {
        const zh = fn(reason, zhCN);
        const en = fn(reason, enUS);
        expect(zh.trim().length).toBeGreaterThan(0);
        expect(en.trim().length).toBeGreaterThan(0);
        expect(zh).not.toMatch(/[!！]/);
        expect(en).not.toMatch(/[!！]/);
        expect(en).not.toMatch(cjk);
      }
    }
    for (const reason of MASCOT_RETURN_REASONS) {
      for (const fn of [formatReturnSpeech, formatReturnLandedNote]) {
        const zh = fn(reason, zhCN);
        const en = fn(reason, enUS);
        expect(zh.trim().length).toBeGreaterThan(0);
        expect(en.trim().length).toBeGreaterThan(0);
        expect(zh).not.toMatch(/[!！]/);
        expect(en).not.toMatch(/[!！]/);
        expect(en).not.toMatch(cjk);
      }
    }
  });

  it('支持双击星光小跳跃、热可可/贴耳试听趣味互动、三段式过渡事件与拖拽阻尼平滑', () => {
    const ctx = makeContext();
    let state = createInitialPetMachineState(() => 0.4);

    // 双击星光小跳跃
    const hop = stepPetMachine(state, { type: 'double_tap_hop', bubbleText: 'starlight' }, ctx);
    expect(hop.next.pose).toBe('happy_tap');
    expect(hop.next.sparkleHopActive).toBe(true);
    expect(hop.emitBubble).toBe('starlight');

    // 倒计时结束自动收起 sparkleHopActive（单次 tick 钳位至 1000 ms，分 3 步推进）
    let settled = hop;
    for (let i = 0; i < 3; i += 1) {
      settled = stepPetMachine(settled.next, { type: 'tick', dtMs: 1_000 }, ctx);
    }
    expect(settled.next.sparkleHopActive).toBe(false);

    // 热可可 & 贴耳试听
    const cocoa = stepPetMachine(
      settled.next,
      { type: 'fun_interaction', kind: 'hot_cocoa', bubbleText: 'warm cocoa' },
      ctx,
    );
    expect(cocoa.next.pose).toBe('happy_tap');
    expect(cocoa.emitBubble).toBe('warm cocoa');

    const ear = stepPetMachine(
      cocoa.next,
      { type: 'fun_interaction', kind: 'ear_listen', bubbleText: 'clean vocals' },
      ctx,
    );
    expect(ear.next.pose).toBe('listen_groove');
    expect(ear.emitBubble).toBe('clean vocals');

    // 过渡阶段事件：flying_out -> landed -> returning (drag_home) -> docked_home
    state = stepPetMachine(
      ear.next,
      { type: 'transition_phase', phase: 'flying_out', reason: 'music_groove' },
      ctx,
    ).next;
    expect(state.transitionPhase).toBe('flying_out');
    expect(state.departureReason).toBe('music_groove');

    state = stepPetMachine(state, { type: 'transition_phase', phase: 'landed' }, ctx).next;
    expect(state.transitionPhase).toBe('landed');

    state = stepPetMachine(
      state,
      { type: 'transition_phase', phase: 'returning', reason: 'drag_home' },
      ctx,
    ).next;
    expect(state.state).toBe('returning_home');
    expect(state.returnReason).toBe('drag_home');

    state = stepPetMachine(
      state,
      { type: 'transition_phase', phase: 'docked_home', reason: 'drag_home' },
      ctx,
    ).next;
    expect(state.transitionPhase).toBe('docked_home');

    // 拖拽倾角阻尼平滑与 reducedMotion 归零
    const damped = dampDragTiltDeg(10, 0, 55, false);
    expect(damped).toBeGreaterThan(0);
    expect(damped).toBeLessThan(10);
    expect(dampDragTiltDeg(10, 0, 55, true)).toBe(0);
  });
});
