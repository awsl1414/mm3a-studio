#!/usr/bin/env node
import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { existsSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import test from 'node:test';
import { fileURLToPath } from 'node:url';
import { deflateSync } from 'node:zlib';
import {
  checkNonBlankRender,
  checkTransparentPetAlpha,
  checkWashedOutOverlay,
  decodePng,
  runAiVisualQaJudge,
  runDeterministicChecksForScreenshot,
} from '../ai_visual_qa_judge.mjs';
import {
  findAxElementByText,
  findMascotBubbleElement,
  matchMainWindow,
  matchMascotWindow,
  matchPopoverWindow,
  parseAxTreeElements,
} from '../verify_studio_native_macos.mjs';

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const JUDGE_CLI = path.resolve(__dirname, '../ai_visual_qa_judge.mjs');
const NATIVE_CLI = path.resolve(__dirname, '../verify_studio_native_macos.mjs');
const PNG_SIGNATURE = Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]);

function crc32(buf) {
  let crc = 0xffffffff;
  for (let i = 0; i < buf.length; i += 1) {
    crc ^= buf[i];
    for (let b = 0; b < 8; b += 1) {
      crc = crc & 1 ? 0xedb88320 ^ (crc >>> 1) : crc >>> 1;
    }
  }
  return (crc ^ 0xffffffff) >>> 0;
}

function pngChunk(type, data) {
  const typeBuf = Buffer.from(type, 'ascii');
  const len = Buffer.alloc(4);
  len.writeUInt32BE(data.length, 0);
  const crc = Buffer.alloc(4);
  crc.writeUInt32BE(crc32(Buffer.concat([typeBuf, data])), 0);
  return Buffer.concat([len, typeBuf, data, crc]);
}

function encodePngRgba(width, height, rgba) {
  const ihdr = Buffer.alloc(13);
  ihdr.writeUInt32BE(width, 0);
  ihdr.writeUInt32BE(height, 4);
  ihdr[8] = 8;
  ihdr[9] = 6;
  const stride = width * 4;
  const raw = Buffer.alloc((stride + 1) * height);
  for (let y = 0; y < height; y += 1) {
    Buffer.from(rgba.buffer, rgba.byteOffset + y * stride, stride).copy(raw, y * (stride + 1) + 1);
  }
  return Buffer.concat([
    PNG_SIGNATURE,
    pngChunk('IHDR', ihdr),
    pngChunk('IDAT', deflateSync(raw)),
    pngChunk('IEND', Buffer.alloc(0)),
  ]);
}

function createCanvas(width, height, fill = [0, 0, 0, 0]) {
  const rgba = new Uint8Array(width * height * 4);
  for (let i = 0; i < width * height; i += 1) {
    rgba.set(fill, i * 4);
  }
  return rgba;
}

function fillRect(rgba, width, height, x0, y0, w, h, color) {
  for (let y = Math.max(0, y0); y < Math.min(height, y0 + h); y += 1) {
    for (let x = Math.max(0, x0); x < Math.min(width, x0 + w); x += 1) {
      rgba.set(color, (y * width + x) * 4);
    }
  }
}

function makeHealthyUiPng(width = 240, height = 160) {
  const rgba = createCanvas(width, height, [18, 22, 32, 255]);
  fillRect(rgba, width, height, 0, 0, 56, height, [26, 32, 46, 255]);
  for (let row = 0; row < 6; row += 1) {
    fillRect(rgba, width, height, 10, 20 + row * 20, 34, 6, [216, 228, 248, 255]);
  }
  fillRect(rgba, width, height, 68, 16, 156, 56, [34, 42, 60, 255]);
  fillRect(rgba, width, height, 78, 28, 96, 8, [56, 189, 248, 255]);
  fillRect(rgba, width, height, 78, 44, 124, 6, [232, 238, 248, 255]);
  return encodePngRgba(width, height, rgba);
}

function makeMascotPng({ opaqueCorners = false, emptyCenter = false } = {}) {
  const rgba = createCanvas(120, 140, opaqueCorners ? [255, 255, 255, 255] : [0, 0, 0, 0]);
  if (!emptyCenter) {
    fillRect(rgba, 120, 140, 34, 48, 52, 76, [120, 168, 236, 255]);
    fillRect(rgba, 120, 140, 42, 62, 36, 32, [252, 224, 214, 255]);
  }
  return encodePngRgba(120, 140, rgba);
}

test('PNG 解码 round-trip 精确还原 RGBA 像素', () => {
  const rgba = createCanvas(8, 6, [12, 34, 56, 200]);
  fillRect(rgba, 8, 6, 2, 1, 3, 2, [250, 120, 30, 0]);
  const decoded = decodePng(encodePngRgba(8, 6, rgba));
  assert.equal(decoded.width, 8);
  assert.equal(decoded.height, 6);
  assert.equal(decoded.hasAlpha, true);
  assert.deepEqual(Array.from(decoded.data), Array.from(rgba));
});

test('checkTransparentPetAlpha 放行透明桌宠并拦截白底方框与空白舞台', () => {
  const ok = checkTransparentPetAlpha(decodePng(makeMascotPng()));
  assert.equal(ok.passed, true);
  assert.equal(ok.metrics.maxCornerAlpha, 0);

  const box = checkTransparentPetAlpha(decodePng(makeMascotPng({ opaqueCorners: true })));
  assert.equal(box.passed, false);
  assert.ok(box.issues.some((i) => i.code === 'MASCOT_OPAQUE_BOX_CORNERS'));

  const empty = checkTransparentPetAlpha(decodePng(makeMascotPng({ emptyCenter: true })));
  assert.equal(empty.passed, false);
  assert.ok(empty.issues.some((i) => i.code === 'MASCOT_EMPTY_CHARACTER_STAGE'));
});

test('checkNonBlankRender 与 checkWashedOutOverlay 拦截白屏、黑屏与洗白块', () => {
  const white = checkNonBlankRender(
    decodePng(encodePngRgba(64, 48, createCanvas(64, 48, [255, 255, 255, 255]))),
  );
  assert.equal(white.passed, false);
  assert.ok(white.issues.some((i) => i.code === 'BLANK_OR_FLAT_RENDER'));

  const black = checkNonBlankRender(
    decodePng(encodePngRgba(64, 48, createCanvas(64, 48, [0, 0, 0, 255]))),
  );
  assert.equal(black.passed, false);

  const healthy = decodePng(makeHealthyUiPng());
  assert.equal(checkNonBlankRender(healthy).passed, true);
  assert.equal(checkWashedOutOverlay(healthy).passed, true);

  const washedRgba = createCanvas(240, 160, [28, 34, 48, 255]);
  fillRect(washedRgba, 240, 160, 0, 0, 64, 160, [252, 252, 253, 255]);
  const washed = checkWashedOutOverlay(decodePng(encodePngRgba(240, 160, washedRgba)));
  assert.equal(washed.passed, false);
  assert.ok(washed.issues.some((i) => i.code === 'WKWEBVIEW_WASHED_OUT_OVERLAY'));
});

test('runDeterministicChecksForScreenshot 拦截空文件，runAiVisualQaJudge 输出 Agent 审查包', async () => {
  const tmpDir = mkdtempSync(path.join(os.tmpdir(), 'mm3a-ai-qa-test-'));
  try {
    const emptyFile = path.join(tmpDir, 'empty.png');
    writeFileSync(emptyFile, Buffer.alloc(0));
    const emptyRes = runDeterministicChecksForScreenshot({ id: 'empty', path: emptyFile });
    assert.equal(emptyRes.passed, false);
    assert.ok(emptyRes.issues.some((i) => i.code === 'SCREENSHOT_FILE_EMPTY'));

    const mainPath = path.join(tmpDir, '01-native-main-console.png');
    const alphaPath = path.join(tmpDir, '04b-native-mascot-alpha.png');
    writeFileSync(mainPath, makeHealthyUiPng());
    writeFileSync(alphaPath, makeMascotPng());

    const nativeReportPath = path.join(tmpDir, 'native-qa-report.json');
    writeFileSync(
      nativeReportPath,
      JSON.stringify({
        schemaVersion: '1.0.0',
        summary: { ok: true, passed: 2, failed: 0 },
        screenshots: [
          {
            id: '01-native-main-console',
            path: mainPath,
            windowKind: 'main',
            role: 'window-capture',
          },
          {
            id: '04b-native-mascot-alpha',
            path: alphaPath,
            windowKind: 'mascot',
            role: 'mascot-alpha',
            checkAlphaBox: true,
          },
        ],
      }),
    );

    const report = await runAiVisualQaJudge({ reportPath: nativeReportPath });
    assert.equal(report.ok, true);
    assert.equal(report.visionJudgeStatus, 'agent_review_only');
    assert.equal(report.physicalSummary.passed, 2);
    assert.ok(existsSync(report.artifacts.agentReviewBundlePath));

    const bundle = JSON.parse(readFileSync(report.artifacts.agentReviewBundlePath, 'utf8'));
    assert.equal(bundle.reviewItems.length, 2);
    assert.ok(bundle.recommendedAgentActions.every((a) => a.tool === 'read_file'));

    writeFileSync(alphaPath, makeMascotPng({ opaqueCorners: true }));
    const failReport = await runAiVisualQaJudge({ reportPath: nativeReportPath });
    assert.equal(failReport.ok, false);
    assert.equal(failReport.physicalSummary.failed, 1);
  } finally {
    rmSync(tmpDir, { recursive: true, force: true });
  }
});

test('verify_studio_native_macos 窗口匹配与 AX 树解析正确工作', () => {
  const sampleWindows = [
    {
      windowId: 1001,
      pid: 999,
      ownerName: 'mm3a-studio',
      title: 'MM3A Studio [DEV]',
      layer: 0,
      onscreen: true,
      bounds: { x: 100, y: 100, width: 1220, height: 780 },
    },
    {
      windowId: 1002,
      pid: 999,
      ownerName: 'mm3a-studio',
      title: '星月·米娅 — 桌面声学伙伴',
      layer: 5,
      onscreen: true,
      bounds: { x: 20, y: 600, width: 260, height: 280 },
    },
    {
      windowId: 1003,
      pid: 999,
      ownerName: 'mm3a-studio',
      title: 'MM3A 快捷控制',
      layer: 5,
      onscreen: false,
      bounds: { x: 780, y: 146, width: 360, height: 520 },
    },
  ];
  assert.equal(matchMainWindow(sampleWindows)?.windowId, 1001);
  assert.equal(matchMascotWindow(sampleWindows)?.windowId, 1002);
  assert.equal(matchPopoverWindow(sampleWindows)?.windowId, 1003);

  const glassTree = [
    '133 radio group 材质模式',
    '\t135 radio button 经典磨砂 柔和克制的半透明磨砂玻璃层次, Value: 1',
    '\t136 radio button 液态玻璃 多层镜面高光边与清透悬浮光学层次, Value: 0',
    '138 radio group 光感强度',
    '\t139 radio button 柔和, Value: 0',
    '\t141 radio button 通透, Value: 1',
  ].join('\n');
  assert.equal(findAxElementByText(glassTree, ['柔和'], { requireInteractive: true })?.index, 139);
  assert.equal(parseAxTreeElements(glassTree).length, 6);

  const mascotBefore = [
    '0 standard window 星月·米娅 — 桌面声学伙伴',
    '\t3 button 桌面声学伙伴交互舞台',
  ].join('\n');
  const mascotAfter = `${mascotBefore}\n\t\t5 container, Text: 星月·米娅 10/16 嘿嘿，米娅状态满格。`;
  assert.equal(findMascotBubbleElement(mascotBefore, mascotBefore, 3), null);
  assert.match(findMascotBubbleElement(mascotBefore, mascotAfter, 3)?.text ?? '', /米娅状态满格/);
});

test('CLI --help 与 --skip-launch 干跑入口健壮性校验', () => {
  const judgeHelp = spawnSync(process.execPath, [JUDGE_CLI, '--help'], { encoding: 'utf8' });
  assert.equal(judgeHelp.status, 0);
  assert.match(judgeHelp.stdout, /read_file/);

  const tmpOut = mkdtempSync(path.join(os.tmpdir(), 'mm3a-native-dry-'));
  try {
    const nativeDry = spawnSync(
      process.execPath,
      [NATIVE_CLI, '--skip-launch', '--output-dir', tmpOut],
      { encoding: 'utf8' },
    );
    assert.equal(nativeDry.status, 0, nativeDry.stderr);
    const parsed = JSON.parse(nativeDry.stdout);
    assert.equal(parsed.ok, true);
    assert.equal(parsed.mode, 'skip-launch');
    assert.ok(existsSync(parsed.reportPath));
  } finally {
    rmSync(tmpOut, { recursive: true, force: true });
  }
});
