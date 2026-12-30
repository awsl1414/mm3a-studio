#!/usr/bin/env node
import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { existsSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import test from 'node:test';
import { fileURLToPath } from 'node:url';
import {
  buildVisionRequestPayload,
  buildVisualQaRubric,
  checkNonBlankRender,
  checkTransparentPetAlpha,
  checkWashedOutOverlay,
  decodePng,
  encodePngRgba,
  parseVisionJudgeResponse,
  resolveVisionProviderConfig,
  runAiVisualQaJudge,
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

function createRgbaCanvas(width, height, fill = [0, 0, 0, 0]) {
  const rgba = new Uint8Array(width * height * 4);
  for (let i = 0; i < width * height; i += 1) {
    rgba[i * 4] = fill[0];
    rgba[i * 4 + 1] = fill[1];
    rgba[i * 4 + 2] = fill[2];
    rgba[i * 4 + 3] = fill[3];
  }
  return rgba;
}

function fillRect(rgba, width, height, x0, y0, w, h, color) {
  const x1 = Math.min(width, x0 + w);
  const y1 = Math.min(height, y0 + h);
  for (let y = Math.max(0, y0); y < y1; y += 1) {
    for (let x = Math.max(0, x0); x < x1; x += 1) {
      const idx = (y * width + x) * 4;
      rgba[idx] = color[0];
      rgba[idx + 1] = color[1];
      rgba[idx + 2] = color[2];
      rgba[idx + 3] = color[3];
    }
  }
}

function makeHealthyUiPng(width = 240, height = 160) {
  const rgba = createRgbaCanvas(width, height, [18, 22, 32, 255]);
  // 侧栏与对比度清晰的导航项
  fillRect(rgba, width, height, 0, 0, 56, height, [26, 32, 46, 255]);
  for (let row = 0; row < 6; row += 1) {
    fillRect(rgba, width, height, 10, 20 + row * 20, 34, 6, [216, 228, 248, 255]);
  }
  // 主内容卡片与文字条纹
  fillRect(rgba, width, height, 68, 16, 156, 56, [34, 42, 60, 255]);
  fillRect(rgba, width, height, 78, 28, 96, 8, [56, 189, 248, 255]);
  fillRect(rgba, width, height, 78, 44, 124, 6, [232, 238, 248, 255]);
  fillRect(rgba, width, height, 68, 84, 156, 60, [30, 37, 54, 255]);
  fillRect(rgba, width, height, 78, 100, 110, 8, [244, 114, 182, 255]);
  return encodePngRgba(width, height, rgba);
}

function makeTransparentPetPng({ opaqueCorners = false, emptyCenter = false } = {}) {
  const width = 120;
  const height = 140;
  const bg = opaqueCorners ? [255, 255, 255, 255] : [0, 0, 0, 0];
  const rgba = createRgbaCanvas(width, height, bg);
  if (!emptyCenter) {
    // 中心角色轮廓（包含头发、皮肤与蓝粉渐变点缀）
    fillRect(rgba, width, height, 34, 48, 52, 76, [120, 168, 236, 255]);
    fillRect(rgba, width, height, 42, 62, 36, 32, [252, 224, 214, 255]);
    fillRect(rgba, width, height, 48, 72, 6, 8, [45, 76, 180, 255]);
    fillRect(rgba, width, height, 66, 72, 6, 8, [45, 76, 180, 255]);
  }
  return encodePngRgba(width, height, rgba);
}

function makeWashedOutSidebarPng(width = 240, height = 160) {
  const rgba = createRgbaCanvas(width, height, [28, 34, 48, 255]);
  // 模拟 WKWebView 侧栏大面积惨白洗白死白块（无任何可读文字边缘）
  fillRect(rgba, width, height, 0, 0, 64, height, [252, 252, 253, 255]);
  // 主内容区正常
  fillRect(rgba, width, height, 72, 20, 150, 120, [34, 42, 60, 255]);
  fillRect(rgba, width, height, 84, 34, 100, 10, [56, 189, 248, 255]);
  return encodePngRgba(width, height, rgba);
}

test('PNG 编解码 round-trip 精确还原 RGBA 像素', () => {
  const rgba = createRgbaCanvas(8, 6, [12, 34, 56, 200]);
  fillRect(rgba, 8, 6, 2, 1, 3, 2, [250, 120, 30, 0]);
  const buf = encodePngRgba(8, 6, rgba);
  const decoded = decodePng(buf);
  assert.equal(decoded.width, 8);
  assert.equal(decoded.height, 6);
  assert.equal(decoded.hasAlpha, true);
  assert.deepEqual(Array.from(decoded.data), Array.from(rgba));
});

test('checkTransparentPetAlpha 通过真正的透明四角桌宠截图', () => {
  const png = decodePng(makeTransparentPetPng({ opaqueCorners: false, emptyCenter: false }));
  const res = checkTransparentPetAlpha(png);
  assert.equal(res.passed, true);
  assert.equal(res.metrics.maxCornerAlpha, 0);
  assert.equal(res.metrics.opaqueCorners.length, 0);
  assert.ok(res.metrics.centerOpaqueRatio > 0.2);
});

test('checkTransparentPetAlpha 严厉拦截白底方框桌宠回归', () => {
  const png = decodePng(makeTransparentPetPng({ opaqueCorners: true, emptyCenter: false }));
  const res = checkTransparentPetAlpha(png);
  assert.equal(res.passed, false);
  assert.equal(res.metrics.maxCornerAlpha, 255);
  assert.equal(res.metrics.opaqueCorners.length, 4);
  assert.ok(res.issues.some((i) => i.code === 'MASCOT_OPAQUE_BOX_CORNERS'));
});

test('checkTransparentPetAlpha 拦截全透明未渲染空白桌宠窗', () => {
  const png = decodePng(makeTransparentPetPng({ opaqueCorners: false, emptyCenter: true }));
  const res = checkTransparentPetAlpha(png);
  assert.equal(res.passed, false);
  assert.ok(res.issues.some((i) => i.code === 'MASCOT_EMPTY_CHARACTER_STAGE'));
});

test('checkNonBlankRender 拦截纯白屏、纯黑屏并放行正常渲染画面', () => {
  const whitePng = decodePng(encodePngRgba(64, 48, createRgbaCanvas(64, 48, [255, 255, 255, 255])));
  const whiteRes = checkNonBlankRender(whitePng);
  assert.equal(whiteRes.passed, false);
  assert.ok(whiteRes.issues.some((i) => i.code === 'BLANK_OR_FLAT_RENDER'));

  const blackPng = decodePng(encodePngRgba(64, 48, createRgbaCanvas(64, 48, [0, 0, 0, 255])));
  const blackRes = checkNonBlankRender(blackPng);
  assert.equal(blackRes.passed, false);
  assert.ok(blackRes.issues.some((i) => i.code === 'BLANK_OR_FLAT_RENDER'));

  const okPng = decodePng(makeHealthyUiPng());
  const okRes = checkNonBlankRender(okPng);
  assert.equal(okRes.passed, true);
  assert.ok(okRes.metrics.dynamicRange > 50);
});

test('checkWashedOutOverlay 精准捕获 WKWebView 侧栏惨白洗白块且不误报正常界面', () => {
  const washedPng = decodePng(makeWashedOutSidebarPng());
  const washedRes = checkWashedOutOverlay(washedPng);
  assert.equal(washedRes.passed, false);
  assert.ok(washedRes.issues.some((i) => i.code === 'WKWEBVIEW_WASHED_OUT_OVERLAY'));

  const healthyPng = decodePng(makeHealthyUiPng());
  const healthyRes = checkWashedOutOverlay(healthyPng);
  assert.equal(healthyRes.passed, true);
});

test('Rubric 构造与 OpenAI / Anthropic / Gemini 路由及响应解析', () => {
  const rubric = buildVisualQaRubric();
  assert.equal(rubric.dimensions.length, 6);
  const weightSum = rubric.dimensions.reduce((acc, d) => acc + d.weight, 0);
  assert.ok(Math.abs(weightSum - 1) < 1e-6);

  // 无密钥显式降级
  const noKeyCfg = resolveVisionProviderConfig({ provider: 'auto' }, {});
  assert.equal(noKeyCfg.enabled, false);
  assert.equal(noKeyCfg.status, 'skipped_no_api_key');

  // Anthropic 自动识别
  const claudeCfg = resolveVisionProviderConfig(
    { provider: 'auto' },
    { MM3A_AI_QA_API_KEY: 'sk-test', MM3A_AI_QA_MODEL: 'claude-3-7-sonnet-latest' },
  );
  assert.equal(claudeCfg.enabled, true);
  assert.equal(claudeCfg.provider, 'anthropic');

  // Gemini 自动识别
  const geminiCfg = resolveVisionProviderConfig(
    { provider: 'auto' },
    { MM3A_AI_QA_API_KEY: 'gm-test', MM3A_AI_QA_MODEL: 'gemini-2.5-flash' },
  );
  assert.equal(geminiCfg.enabled, true);
  assert.equal(geminiCfg.provider, 'gemini');

  // Payload 构造
  const dummyImages = [{ id: '01-main', role: 'window-capture', label: '主窗', base64: 'AAAA' }];
  const openaiPayload = buildVisionRequestPayload({
    provider: 'openai',
    model: 'gpt-4.1-mini',
    rubric,
    nativeReport: null,
    physicalResults: [],
    images: dummyImages,
  });
  assert.equal(openaiPayload.endpointSuffix, '/chat/completions');
  assert.equal(openaiPayload.body.response_format.type, 'json_object');

  const parsed = parseVisionJudgeResponse(
    '```json\n{"overallScore": 8.5, "summary": "整体稳健", "dimensions": {}, "findings": [{"severity": "minor", "screenshotId": "01-main", "title": "微弱反差", "description": "次级标签略淡", "reproHint": "打开设置页", "suspectedFile": "apps/studio/src/app.css"}]}\n```',
  );
  assert.equal(parsed.overallScore, 8.5);
  assert.equal(parsed.findings.length, 1);
  assert.equal(parsed.findings[0].severity, 'minor');
});

test('runAiVisualQaJudge 无 API 密钥时显式降级并产出完整 Agent 审查包', async () => {
  const tmpDir = mkdtempSync(path.join(os.tmpdir(), 'mm3a-ai-qa-test-'));
  try {
    const mainPath = path.join(tmpDir, '01-native-main-console.png');
    const alphaPath = path.join(tmpDir, '04b-native-mascot-alpha.png');
    writeFileSync(mainPath, makeHealthyUiPng());
    writeFileSync(alphaPath, makeTransparentPetPng({ opaqueCorners: false, emptyCenter: false }));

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

    const report = await runAiVisualQaJudge({
      reportPath: nativeReportPath,
      env: {},
    });

    assert.equal(report.ok, true);
    assert.equal(report.visionJudgeStatus, 'skipped_no_api_key');
    assert.equal(report.physicalSummary.passed, 2);
    assert.equal(report.physicalSummary.failed, 0);
    assert.ok(existsSync(report.artifacts.agentReviewBundlePath));
    assert.ok(existsSync(report.artifacts.agentReviewPromptPath));

    const bundle = JSON.parse(readFileSync(report.artifacts.agentReviewBundlePath, 'utf8'));
    assert.equal(bundle.visionJudgeStatus, 'skipped_no_api_key');
    assert.equal(bundle.reviewItems.length, 2);
    assert.ok(bundle.recommendedAgentActions.every((a) => a.tool === 'read_file'));

    // 注入假白框桌宠后必须失败退出
    writeFileSync(alphaPath, makeTransparentPetPng({ opaqueCorners: true, emptyCenter: false }));
    const failReport = await runAiVisualQaJudge({
      reportPath: nativeReportPath,
      env: {},
    });
    assert.equal(failReport.ok, false);
    assert.equal(failReport.physicalSummary.failed, 1);
  } finally {
    rmSync(tmpDir, { recursive: true, force: true });
  }
});

test('verify_studio_native_macos 窗口匹配与 AX 树解析工具正确工作', () => {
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

  const tree = [
    '  [12] AXStaticText "设置"',
    '  [13] AXButton "设置"',
    '  [24] AXButton "发送测试通知" disabled',
    '  [25] AXButton "走出程序，开启桌面桌宠陪伴"',
  ].join('\n');
  assert.equal(parseAxTreeElements(tree).length, 4);
  assert.equal(findAxElementByText(tree, ['设置'])?.index, 13);
  assert.equal(findAxElementByText(tree, ['发送测试通知']), null);
  assert.equal(findAxElementByText(tree, ['走出程序'])?.index, 25);

  // 兼容 macOS orca computer 原生 `<index> <role> <label>` 输出并过滤汇总头行
  const macTree = [
    'App=mm3a-studio (pid 93056)',
    'Window: "MM3A Studio — 水月雨有源监听中枢", App: mm3a-studio.',
    '',
    '1 of 114 elements match "设置"; showing them with their ancestors.',
    '0 standard window MM3A Studio — 水月雨有源监听中枢',
    '\t6 container 主功能导航',
    '\t\t12 button 设置 主题 · 语言 · 托盘 · 权限',
    '\t\t... 4 more not shown (snapshot limit)',
  ].join('\n');
  const macEls = parseAxTreeElements(macTree);
  assert.equal(macEls.length, 3);
  assert.equal(findAxElementByText(macTree, ['设置'])?.index, 12);

  // 精确标题优先：搜索「柔和」必须命中 `139 radio button 柔和`，绝不误命中「经典磨砂 柔和克制...」
  const glassTree = [
    '133 radio group 材质模式',
    '\t135 radio button 经典磨砂 柔和克制的半透明磨砂玻璃层次, Value: 1',
    '\t136 radio button 液态玻璃 多层镜面高光边与清透悬浮光学层次, Value: 0',
    '138 radio group 光感强度',
    '\t139 radio button 柔和, Value: 0',
    '\t141 radio button 通透, Value: 1',
  ].join('\n');
  assert.equal(findAxElementByText(glassTree, ['柔和'], { requireInteractive: true })?.index, 139);
  assert.equal(
    findAxElementByText(glassTree, ['液态玻璃'], { requireInteractive: true })?.index,
    136,
  );

  // 桌宠气泡提取必须忽略 standard window 标题行并命中 WKWebView `container, Text:` 气泡正文
  const mascotBefore = [
    '0 standard window 星月·米娅 — 桌面声学伙伴',
    '\t1 scroll area',
    '\t\t2 HTML content 星月·米娅 — 桌面声学伙伴',
    '\t\t\t3 button 桌面声学伙伴交互舞台',
  ].join('\n');
  const mascotAfter = [
    mascotBefore,
    '\t\t\t4 container',
    '\t\t\t\t5 container, Text: 星月·米娅 10/16 嘿嘿，米娅状态满格，随时可以帮你构思下一组听感曲线。',
  ].join('\n');
  assert.equal(findMascotBubbleElement(mascotBefore, mascotBefore, 3), null);
  const bubble = findMascotBubbleElement(mascotBefore, mascotAfter, 3);
  assert.equal(bubble?.index, 5);
  assert.match(bubble?.text ?? '', /米娅状态满格/);
});

test('CLI --help 与 --skip-launch 干跑入口健壮性校验', () => {
  const judgeHelp = spawnSync(process.execPath, [JUDGE_CLI, '--help'], { encoding: 'utf8' });
  assert.equal(judgeHelp.status, 0);
  assert.match(judgeHelp.stdout, /MM3A_AI_QA_API_KEY/);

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
