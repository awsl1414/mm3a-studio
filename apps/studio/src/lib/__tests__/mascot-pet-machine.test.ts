import { describe, expect, it } from 'vitest';
import { resolvePoseFromExpression } from '../../components/mascot/mascot-art-palettes';
import { capabilitiesForTrack, createDisconnectedSnapshot, INPUT_SOURCE_MAP } from '../constants';
import { enUS, zhCN } from '../i18n';
import {
  computeDragTiltDeg,
  createInitialPetMachineState,
  dockEdgeToPoseAndFacing,
  PET_MACHINE_CONSTANTS,
  shouldRunParticleLoop,
  stepPetMachine,
} from '../mascot-pet-machine';
import {
  diffSnapshotToReaction,
  formatReactionMessage,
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
