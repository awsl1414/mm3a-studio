#!/usr/bin/env node
/**
 * 确定性原生截图物理门禁与 Agent 审查包生成器（MM3A Studio Agent-First QA Layer 3）。
 * 零外部依赖：拦截空/损坏 PNG、纯白/纯黑/单色屏、桌宠四角 Alpha 泄漏与 WKWebView 洗白块，
 * 输出 ai-visual-qa-report.json 与 agent-review-bundle.json 供 Coding Agent 用 read_file 复审。
 */

import { existsSync, mkdirSync, readdirSync, readFileSync, statSync, writeFileSync } from 'node:fs';
import path from 'node:path';
import process from 'node:process';
import { fileURLToPath } from 'node:url';
import { parseArgs } from 'node:util';
import { inflateSync } from 'node:zlib';

const PNG_SIG = Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]);
const CHANNELS = { 0: 1, 2: 3, 4: 2, 6: 4 };
const issue = (code, severity, message) => ({ code, severity, message });
const round = (v, n = 4) => Math.round(v * 10 ** n) / 10 ** n;
const luma = (d, i) => 0.2126 * d[i] + 0.7152 * d[i + 1] + 0.0722 * d[i + 2];
const sat = (d, i) => {
  const mx = Math.max(d[i], d[i + 1], d[i + 2]);
  return mx ? (mx - Math.min(d[i], d[i + 1], d[i + 2])) / mx : 0;
};
const paeth = (a, b, c) => {
  const p = a + b - c;
  const pa = Math.abs(p - a);
  const pb = Math.abs(p - b);
  return pa <= pb && pa <= Math.abs(p - c) ? a : pb <= Math.abs(p - c) ? b : c;
};

/** 纯 Node PNG 解码器（非交错 8/16-bit 灰度、GA、RGB、RGBA）。 */
export function decodePng(buffer) {
  const buf = Buffer.isBuffer(buffer) ? buffer : Buffer.from(buffer);
  if (buf.length < 33 || !buf.subarray(0, 8).equals(PNG_SIG)) throw new Error('Invalid PNG');
  let off = 8;
  let ihdr = null;
  const idat = [];
  while (off + 12 <= buf.length) {
    const len = buf.readUInt32BE(off);
    const type = buf.subarray(off + 4, off + 8).toString('ascii');
    if (off + 12 + len > buf.length) throw new Error(`Truncated chunk: ${type}`);
    const body = buf.subarray(off + 8, off + 8 + len);
    if (type === 'IHDR' && len === 13)
      ihdr = [body.readUInt32BE(0), body.readUInt32BE(4), body[8], body[9], body[12]];
    else if (type === 'IDAT') idat.push(body);
    else if (type === 'IEND') break;
    off += 12 + len;
  }
  if (!ihdr?.[0] || !ihdr[1] || !idat.length) throw new Error('Missing IHDR/IDAT');
  const [width, height, bd, ct, il] = ihdr;
  const ch = CHANNELS[ct];
  if (il || !ch || (bd !== 8 && bd !== 16)) throw new Error(`Unsupported PNG: ${ct}/${bd}/${il}`);
  const bps = bd / 8;
  const bpp = ch * bps;
  const stride = width * bpp;
  const inf = inflateSync(Buffer.concat(idat));
  if (inf.length < (stride + 1) * height) throw new Error('Truncated IDAT payload');
  const raw = Buffer.alloc(stride * height);
  for (let y = 0; y < height; y += 1) {
    const src = y * (stride + 1);
    const dst = y * stride;
    const f = inf[src];
    if (f > 4) throw new Error(`Unsupported PNG filter: ${f}`);
    for (let x = 0; x < stride; x += 1) {
      const l = x >= bpp ? raw[dst + x - bpp] : 0;
      const u = y ? raw[dst - stride + x] : 0;
      const ul = y && x >= bpp ? raw[dst - stride + x - bpp] : 0;
      const p = f === 1 ? l : f === 2 ? u : f === 3 ? (l + u) >> 1 : f === 4 ? paeth(l, u, ul) : 0;
      raw[dst + x] = (inf[src + 1 + x] + p) & 0xff;
    }
  }
  const data = new Uint8Array(width * height * 4);
  const rgb = ct === 2 || ct === 6;
  const hasAlpha = ct === 4 || ct === 6;
  for (let i = 0; i < width * height; i += 1) {
    const s = i * bpp;
    const d = i * 4;
    data[d] = raw[s];
    data[d + 1] = rgb ? raw[s + bps] : raw[s];
    data[d + 2] = rgb ? raw[s + 2 * bps] : raw[s];
    data[d + 3] = hasAlpha ? raw[s + (ch - 1) * bps] : 255;
  }
  return { width, height, hasAlpha, data };
}

/** 透明桌宠方框硬检：四角 Alpha===0，中心舞台不透明像素占比达标。 */
export function checkTransparentPetAlpha(png, opts = {}) {
  const { width: w, height: h, data } = png;
  const p = Math.max(1, Math.min(opts.cornerPatchPx ?? 6, Math.floor(Math.min(w, h) / 4)));
  const corners = [
    ['top-left', 0, 0],
    ['top-right', w - p, 0],
    ['bottom-left', 0, h - p],
    ['bottom-right', w - p, h - p],
  ];
  let maxCornerAlpha = 0;
  const opaqueCorners = [];
  for (const [name, x0, y0] of corners) {
    let mx = 0;
    for (let dy = 0; dy < p; dy += 1)
      for (let dx = 0; dx < p; dx += 1) mx = Math.max(mx, data[((y0 + dy) * w + x0 + dx) * 4 + 3]);
    maxCornerAlpha = Math.max(maxCornerAlpha, mx);
    if (mx > (opts.maxAllowedCornerAlpha ?? 0)) opaqueCorners.push(name);
  }
  let total = 0;
  let opaque = 0;
  for (let y = Math.floor(h * 0.28); y < Math.ceil(h * 0.96); y += 1)
    for (let x = Math.floor(w * 0.2); x < Math.ceil(w * 0.8); x += 1) {
      total += 1;
      if (data[(y * w + x) * 4 + 3] > (opts.centerOpaqueThreshold ?? 200)) opaque += 1;
    }
  const ratio = total ? opaque / total : 0;
  const issues = [];
  if (!png.hasAlpha) issues.push(issue('MASCOT_NO_ALPHA_CHANNEL', 'critical', '缺少 Alpha 通道'));
  if (opaqueCorners.length)
    issues.push(issue('MASCOT_OPAQUE_BOX_CORNERS', 'critical', `四角不透明: ${opaqueCorners}`));
  if (ratio < (opts.minCenterOpaqueRatio ?? 0.025))
    issues.push(
      issue(
        'MASCOT_EMPTY_CHARACTER_STAGE',
        'critical',
        `中心角色占比 ${(ratio * 100).toFixed(1)}%`,
      ),
    );
  const metrics = { maxCornerAlpha, opaqueCorners, centerOpaqueRatio: round(ratio) };
  return { check: 'transparent_pet_alpha', passed: !issues.length, metrics, issues };
}

/** 窗口有效渲染检测：拦截全透明、纯白、纯黑或单色崩溃屏。 */
export function checkNonBlankRender(png, opts = {}) {
  const { width: w, height: h, data } = png;
  const step = w * h > 250_000 ? 2 : 1;
  const hist = new Uint32Array(256);
  const buckets = new Map();
  let visible = 0;
  let sum = 0;
  let sumSq = 0;
  for (let y = 0; y < h; y += step)
    for (let x = 0; x < w; x += step) {
      const i = (y * w + x) * 4;
      if (data[i + 3] < 16) continue;
      const l = luma(data, i);
      visible += 1;
      sum += l;
      sumSq += l * l;
      hist[Math.min(255, Math.max(0, Math.round(l)))] += 1;
      const k = ((data[i] >> 4) << 8) | ((data[i + 1] >> 4) << 4) | (data[i + 2] >> 4);
      buckets.set(k, (buckets.get(k) ?? 0) + 1);
    }
  if (!visible) {
    const issues = [issue('BLANK_TRANSPARENT_FRAME', 'critical', '截图完全透明')];
    return { check: 'non_blank_render', passed: false, metrics: { visiblePixels: 0 }, issues };
  }
  const mean = sum / visible;
  const std = Math.sqrt(Math.max(0, sumSq / visible - mean * mean));
  let cum = 0;
  let p05 = null;
  let p95 = 255;
  for (let i = 0; i < 256; i += 1) {
    cum += hist[i];
    if (p05 === null && cum >= visible * 0.05) p05 = i;
    if (cum >= visible * 0.95) {
      p95 = i;
      break;
    }
  }
  const range = p95 - (p05 ?? 0);
  const dom = Math.max(...buckets.values()) / visible;
  const issues = [];
  if (std < (opts.minStdLuma ?? 3.5) || range < (opts.minDynamicRange ?? 14)) {
    const kind = mean > 240 ? '纯白' : mean < 15 ? '纯黑' : '单色';
    issues.push(
      issue(
        'BLANK_OR_FLAT_RENDER',
        'critical',
        `疑似${kind}屏 (mean=${mean.toFixed(1)}, range=${range})`,
      ),
    );
  } else if (dom > (opts.maxDominantBucketRatio ?? 0.985)) {
    issues.push(
      issue('MONOCHROME_DOMINANT_RENDER', 'major', `单一色桶占比 ${(dom * 100).toFixed(1)}%`),
    );
  }
  const metrics = {
    visiblePixels: visible,
    meanLuma: round(mean, 2),
    stdLuma: round(std, 2),
    dynamicRange: range,
    dominantColorBucketRatio: round(dom),
  };
  return { check: 'non_blank_render', passed: !issues.length, metrics, issues };
}

/** WKWebView 乳白洗白块检测：侧栏与顶部 ROI 高亮度+低饱和+低梯度拦截。 */
export function checkWashedOutOverlay(png, opts = {}) {
  const { width: w, height: h, data } = png;
  const rois = opts.rois ?? [
    { name: 'sidebar_nav', rect: [0.01, 0.1, 0.22, 0.88] },
    { name: 'top_controls', rect: [0.22, 0.02, 0.96, 0.24] },
  ];
  const reports = [];
  const issues = [];
  for (const r of rois) {
    const [rx0, ry0, rx1, ry1] = r.rect ?? [r.x0, r.y0, r.x1, r.y1];
    const [x0, y0] = [Math.max(0, Math.floor(rx0 * w)), Math.max(0, Math.floor(ry0 * h))];
    const [x1, y1] = [Math.min(w, Math.ceil(rx1 * w)), Math.min(h, Math.ceil(ry1 * h))];
    let total = 0;
    let washed = 0;
    let edges = 0;
    let minL = 255;
    let maxL = 0;
    for (let y = y0; y < y1; y += 1)
      for (let x = x0; x < x1; x += 1) {
        const i = (y * w + x) * 4;
        if (data[i + 3] < 16) continue;
        const l = luma(data, i);
        total += 1;
        minL = Math.min(minL, l);
        maxL = Math.max(maxL, l);
        const dx = x + 1 < x1 ? Math.abs(l - luma(data, i + 4)) : 0;
        const dy = y + 1 < y1 ? Math.abs(l - luma(data, i + w * 4)) : 0;
        const diff = Math.max(dx, dy);
        if (diff >= 28) edges += 1;
        if (l >= 242 && sat(data, i) <= 0.06 && diff <= 6) washed += 1;
      }
    const wf = total ? washed / total : 0;
    const te = total ? edges / total : 0;
    const flagged = total > 0 && wf > 0.62 && (te < 0.012 || maxL - minL < 35);
    reports.push({ name: r.name, washedFlatRatio: round(wf), textEdgeRatio: round(te), flagged });
    if (flagged)
      issues.push(
        issue(
          'WKWEBVIEW_WASHED_OUT_OVERLAY',
          'major',
          `${r.name} 疑似洗白块 (${(wf * 100).toFixed(1)}%)`,
        ),
      );
  }
  return {
    check: 'washed_out_overlay',
    passed: !issues.length,
    metrics: { rois: reports },
    issues,
  };
}

export function runDeterministicChecksForScreenshot(entry) {
  const role = entry.role ?? 'window';
  const windowKind = entry.windowKind ?? 'main';
  const fail = (exists, code, msg) => ({
    id: entry.id,
    path: entry.path,
    role,
    windowKind,
    exists,
    passed: false,
    checks: [],
    issues: [issue(code, 'critical', msg)],
  });
  if (!existsSync(entry.path))
    return fail(false, 'SCREENSHOT_FILE_MISSING', `不存在: ${entry.path}`);
  const fileBytes = statSync(entry.path).size;
  if (!fileBytes) return fail(true, 'SCREENSHOT_FILE_EMPTY', `空文件: ${entry.path}`);
  let png;
  try {
    png = decodePng(readFileSync(entry.path));
  } catch (err) {
    return fail(
      true,
      'PNG_DECODE_FAILED',
      `解码失败: ${err instanceof Error ? err.message : String(err)}`,
    );
  }
  const checks = [checkNonBlankRender(png)];
  if (role === 'mascot-alpha' || entry.checkAlphaBox) checks.push(checkTransparentPetAlpha(png));
  if (windowKind === 'main' && role !== 'mascot-alpha' && entry.checkWashedOut !== false)
    checks.push(checkWashedOutOverlay(png));
  const issues = checks.flatMap((c) => c.issues);
  const dimensions = { width: png.width, height: png.height, hasAlpha: png.hasAlpha, fileBytes };
  return {
    id: entry.id,
    path: entry.path,
    role,
    windowKind,
    exists: true,
    passed: !issues.length,
    dimensions,
    checks,
    issues,
  };
}

const inferMeta = (fp) => {
  const id = path.basename(fp, '.png');
  const low = id.toLowerCase();
  const isAlpha = low.includes('alpha');
  const isMascot = low.includes('mascot');
  const role = isAlpha ? 'mascot-alpha' : isMascot ? 'mascot-capture' : 'window-capture';
  const windowKind = isMascot ? 'mascot' : low.includes('popover') ? 'popover' : 'main';
  return { id, path: path.resolve(fp), role, windowKind, checkAlphaBox: isAlpha };
};

export async function runAiVisualQaJudge(opts = {}) {
  const fb =
    !opts.reportPath && opts.inputDir ? path.resolve(opts.inputDir, 'native-qa-report.json') : null;
  const rp = opts.reportPath ? path.resolve(opts.reportPath) : fb && existsSync(fb) ? fb : null;
  const native = rp && existsSync(rp) ? JSON.parse(readFileSync(rp, 'utf8')) : null;
  const dir = opts.inputDir ? path.resolve(opts.inputDir) : rp ? path.dirname(rp) : null;
  const shots = native?.screenshots?.length
    ? native.screenshots.map((s) => ({ ...inferMeta(s.path), ...s, path: path.resolve(s.path) }))
    : dir && existsSync(dir)
      ? readdirSync(dir)
          .filter((f) => f.toLowerCase().endsWith('.png'))
          .sort()
          .map((f) => inferMeta(path.join(dir, f)))
      : [];
  const outDir = path.resolve(
    opts.outputDir || (rp ? path.dirname(rp) : null) || opts.inputDir || '.',
  );
  mkdirSync(outDir, { recursive: true });
  const results = shots.map(runDeterministicChecksForScreenshot);
  const failed = results.filter((r) => !r.passed).length;
  const aiReportPath = path.join(outDir, 'ai-visual-qa-report.json');
  const agentReviewBundlePath = path.join(outDir, 'agent-review-bundle.json');
  const reviewItems = results.map((r) => ({
    ...r,
    physicalPassed: r.passed,
    physicalIssues: r.issues,
    needsVisualCheck: true,
  }));
  const report = {
    schemaVersion: '2.0.0',
    generatedAt: new Date().toISOString(),
    ok: shots.length > 0 && failed === 0,
    outputDir: outDir,
    sourceNativeReport: rp,
    visionJudgeStatus: 'agent_review_only',
    physicalSummary: { total: results.length, passed: results.length - failed, failed },
    nativeSummary: native?.summary ?? null,
    reviewItems,
    recommendedAgentActions: reviewItems.map((i) => ({
      tool: 'read_file',
      path: i.path,
      reason: i.passed
        ? '需 Agent 用 read_file 复审视觉效果'
        : `物理门禁失败：${i.issues.map((x) => x.code).join(', ')}`,
    })),
    artifacts: { aiReportPath, agentReviewBundlePath },
  };
  const json = `${JSON.stringify(report, null, 2)}\n`;
  writeFileSync(agentReviewBundlePath, json, 'utf8');
  writeFileSync(aiReportPath, json, 'utf8');
  return report;
}

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  const { values } = parseArgs({
    options: {
      report: { type: 'string' },
      dir: { type: 'string' },
      'output-dir': { type: 'string' },
      help: { type: 'boolean', short: 'h', default: false },
    },
  });
  if (values.help) {
    console.log(
      '用法：node scripts/ai_visual_qa_judge.mjs --report <json> | --dir <dir> [--output-dir <dir>]\n确定性像素门禁，输出 JSON 供 Coding Agent 用 read_file 复审。',
    );
  } else if (!values.report && !values.dir) {
    console.error('请通过 --report 或 --dir 指定输入。');
    process.exit(2);
  } else {
    const r = await runAiVisualQaJudge({
      reportPath: values.report,
      inputDir: values.dir,
      outputDir: values['output-dir'],
    });
    console.log(
      JSON.stringify(
        {
          ok: r.ok,
          physicalSummary: r.physicalSummary,
          visionJudgeStatus: r.visionJudgeStatus,
          artifacts: r.artifacts,
        },
        null,
        2,
      ),
    );
    process.exit(r.ok ? 0 : 1);
  }
}
