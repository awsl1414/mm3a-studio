#!/usr/bin/env node
/**
 * 原生 macOS Tauri 2 三窗系统级自动化验证器（MM3A Studio Agent-First QA Layer 2）
 *
 * 覆盖 Chrome Headless 无法验证的 macOS 原生系统能力：
 * 1. CoreGraphics（CGWindowListCopyWindowInfo）枚举 PID 全部窗口（含 layer=0 主窗与 layer=5 透明浮动窗）；
 * 2. 全后台无抢焦点驱动（严禁 --restore-window）：通过 orca computer 实操主窗、浅/暗双主题、
 *    柔和/通透玻璃光感与原生 macOS 通知中心，同时校验 Vite Dev Bridge 零错误；
 * 3. 真实独立透明桌宠（260x280, layer=5）拉起、Alpha 原始通道截屏（screencapture -x -o -l）、
 *    摸头实时气泡断言与召回中枢闭环；
 * 4. 硬件安全隔离：自拉起 Tauri 时强制注入 MM3A_MOCK_TRACK=v2full，绝不触碰真实 MM3A 音箱。
 */

import { spawn, spawnSync } from 'node:child_process';
import {
  accessSync,
  copyFileSync,
  existsSync,
  constants as fsConstants,
  mkdirSync,
  mkdtempSync,
  readFileSync,
  statSync,
  writeFileSync,
} from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import process from 'node:process';
import { fileURLToPath } from 'node:url';
import { runAiVisualQaJudge } from './ai_visual_qa_judge.mjs';

const DEFAULT_BRIDGE_URL = 'http://localhost:1420';
const DEFAULT_LAUNCH_TIMEOUT_MS = 180_000;
const DEFAULT_STEP_TIMEOUT_MS = 15_000;
const MASCOT_EXPECTED_WIDTH = 260;
const MASCOT_EXPECTED_HEIGHT = 280;
const MASCOT_EXPECTED_LAYER = 5;
const MASCOT_TITLES = ['星月·米娅 — 桌面声学伙伴', 'Starlight Mia — Desktop Companion'];
const POPOVER_EXPECTED_WIDTH = 360;
const POPOVER_EXPECTED_HEIGHT = 520;
const POPOVER_TITLES = ['MM3A 快捷控制', 'MM3A Quick Control'];

const UI_SELECTORS = {
  settingsNav: ['设置', 'Settings'],
  lightThemeCard: ['樱羽晴空', 'Sakura Sky'],
  glassModeLiquid: ['液态玻璃', 'Liquid Glass'],
  glassSubtle: ['柔和', 'Subtle'],
  glassVivid: ['通透', 'Vivid'],
  darkThemeCard: ['星月监听', 'Starlight Monitor'],
  settingsGeneralTab: ['通用与系统', 'General'],
  sendTestNotification: ['发送测试', 'Send Test', '发送测试通知', 'Send Test Notification'],
  notificationFeedback: [
    '已发送测试通知',
    '已向系统通知中心发送测试通知',
    '未获得系统通知权限',
    '发送过于频繁',
    'Test notification sent',
    'Permission not granted',
    'Sent too recently',
    'Test notification delivered',
    'Notifications were sent too recently',
  ],
  stepOutMascot: ['走出程序，开启桌面桌宠陪伴', 'Step onto desktop as an interactive companion'],
  recallMascot: [
    '召回中枢',
    '将桌面伙伴召回主控台侧栏',
    'Recall desktop companion back to the sidebar',
  ],
  mascotStage: ['桌面声学伙伴交互舞台', 'Desktop acoustic companion stage'],
};

// ---------------------------------------------------------------------------
// CLI 解析与环境探测工具
// ---------------------------------------------------------------------------

export function parseCliArgs(argv) {
  const opts = {
    outputDir: null,
    reuseRunning: false,
    skipLaunch: false,
    runAiJudge: false,
    bridgeUrl: DEFAULT_BRIDGE_URL,
    launchTimeoutMs: DEFAULT_LAUNCH_TIMEOUT_MS,
    stepTimeoutMs: DEFAULT_STEP_TIMEOUT_MS,
    help: false,
  };

  for (let i = 0; i < argv.length; i += 1) {
    const arg = argv[i];
    const nextValue = () => {
      if (i + 1 >= argv.length || argv[i + 1].startsWith('-')) {
        throw new Error(`${arg} 缺少参数值`);
      }
      i += 1;
      return argv[i];
    };
    if (arg === '--help' || arg === '-h') {
      opts.help = true;
    } else if (arg === '--output-dir') {
      opts.outputDir = nextValue();
    } else if (arg.startsWith('--output-dir=')) {
      opts.outputDir = arg.slice('--output-dir='.length);
    } else if (arg === '--reuse-running') {
      opts.reuseRunning = true;
    } else if (arg === '--skip-launch') {
      opts.skipLaunch = true;
    } else if (arg === '--run-ai-judge') {
      opts.runAiJudge = true;
    } else if (arg === '--bridge-url') {
      opts.bridgeUrl = nextValue();
    } else if (arg.startsWith('--bridge-url=')) {
      opts.bridgeUrl = arg.slice('--bridge-url='.length);
    } else if (arg === '--launch-timeout-ms' || arg.startsWith('--launch-timeout-ms=')) {
      const raw =
        arg === '--launch-timeout-ms' ? nextValue() : arg.slice('--launch-timeout-ms='.length);
      const parsed = Number(raw);
      if (!Number.isFinite(parsed) || parsed <= 0) {
        throw new Error(`--launch-timeout-ms 参数无效：${raw}`);
      }
      opts.launchTimeoutMs = parsed;
    } else if (arg === '--step-timeout-ms' || arg.startsWith('--step-timeout-ms=')) {
      const raw =
        arg === '--step-timeout-ms' ? nextValue() : arg.slice('--step-timeout-ms='.length);
      const parsed = Number(raw);
      if (!Number.isFinite(parsed) || parsed <= 0) {
        throw new Error(`--step-timeout-ms 参数无效：${raw}`);
      }
      opts.stepTimeoutMs = parsed;
    } else {
      throw new Error(`未知参数：${arg}`);
    }
  }

  return opts;
}

export function resolveOrcaCli(env = process.env) {
  if (env.ORCA_CLI_COMMAND && env.ORCA_CLI_COMMAND.trim().length > 0) {
    return env.ORCA_CLI_COMMAND.trim();
  }
  if (env.ORCA_DEV_REPO_ROOT && env.ORCA_DEV_REPO_ROOT.trim().length > 0) {
    return 'orca-dev';
  }
  return 'orca';
}

function isExecutableFile(candidate) {
  if (!existsSync(candidate)) return false;
  try {
    if (!statSync(candidate).isFile()) return false;
    accessSync(candidate, fsConstants.X_OK);
    return true;
  } catch {
    return false;
  }
}

function commandExists(cmd) {
  if (!cmd) return false;
  if (cmd.includes('/') || (path.sep !== '/' && cmd.includes(path.sep))) {
    return isExecutableFile(cmd);
  }
  const pathEnv = process.env.PATH ?? '';
  for (const dir of pathEnv.split(path.delimiter)) {
    if (!dir) continue;
    if (isExecutableFile(path.join(dir, cmd))) {
      return true;
    }
  }
  return false;
}

function sleep(ms) {
  return new Promise((resolve) => setTimeout(resolve, ms));
}

// ---------------------------------------------------------------------------
// CoreGraphics 原生窗口枚举（/usr/bin/swift）
// ---------------------------------------------------------------------------

export function buildSwiftWindowEnumSource() {
  return `
import CoreGraphics
import Foundation

let env = ProcessInfo.processInfo.environment
let filterPid: Int32? = env["MM3A_CG_FILTER_PID"].flatMap { Int32($0.trimmingCharacters(in: .whitespacesAndNewlines)) }
let filterOwner: String? = env["MM3A_CG_FILTER_OWNER"].flatMap { raw in
  let trimmed = raw.trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
  return trimmed.isEmpty ? nil : trimmed
}

let rawList = CGWindowListCopyWindowInfo([.optionAll], kCGNullWindowID) as? [[String: Any]] ?? []
var results: [[String: Any]] = []

for info in rawList {
  let pid = (info[kCGWindowOwnerPID as String] as? NSNumber)?.int32Value ?? 0
  let owner = info[kCGWindowOwnerName as String] as? String ?? ""
  if let targetPid = filterPid, pid != targetPid { continue }
  if let targetOwner = filterOwner, !owner.lowercased().contains(targetOwner) { continue }

  let wid = (info[kCGWindowNumber as String] as? NSNumber)?.intValue ?? 0
  let title = info[kCGWindowName as String] as? String ?? ""
  let layer = (info[kCGWindowLayer as String] as? NSNumber)?.intValue ?? 0
  let onscreen = (info[kCGWindowIsOnscreen as String] as? NSNumber)?.boolValue ?? false
  let alpha = (info[kCGWindowAlpha as String] as? NSNumber)?.doubleValue ?? 1.0
  let boundsDict = info[kCGWindowBounds as String] as? [String: Any] ?? [:]
  let x = (boundsDict["X"] as? NSNumber)?.doubleValue ?? 0
  let y = (boundsDict["Y"] as? NSNumber)?.doubleValue ?? 0
  let w = (boundsDict["Width"] as? NSNumber)?.doubleValue ?? 0
  let h = (boundsDict["Height"] as? NSNumber)?.doubleValue ?? 0

  results.append([
    "windowId": wid,
    "pid": Int(pid),
    "ownerName": owner,
    "title": title,
    "layer": layer,
    "onscreen": onscreen,
    "alpha": alpha,
    "bounds": ["x": x, "y": y, "width": w, "height": h]
  ])
}

let data = try JSONSerialization.data(withJSONObject: results, options: [])
if let text = String(data: data, encoding: .utf8) {
  print(text)
}
`.trim();
}

export function listCoreGraphicsWindows({ pid = null, owner = null } = {}) {
  if (process.platform !== 'darwin') {
    return [];
  }
  // 通过环境变量传参，避免 /usr/bin/swift 将 --pid/--owner 误解析为 Swift 编译器参数
  const env = { ...process.env };
  if (pid !== null && pid !== undefined) {
    env.MM3A_CG_FILTER_PID = String(pid);
  } else {
    delete env.MM3A_CG_FILTER_PID;
  }
  if (owner) {
    env.MM3A_CG_FILTER_OWNER = String(owner);
  } else {
    delete env.MM3A_CG_FILTER_OWNER;
  }
  const res = spawnSync('/usr/bin/swift', ['-e', buildSwiftWindowEnumSource()], {
    encoding: 'utf8',
    env,
    timeout: 15_000,
    maxBuffer: 4 * 1024 * 1024,
  });
  if (res.status !== 0) {
    throw new Error(`CoreGraphics 窗口枚举失败：${(res.stderr || res.stdout || '').trim()}`);
  }
  const trimmed = (res.stdout || '').trim();
  return trimmed ? JSON.parse(trimmed) : [];
}

export function matchMainWindow(windows) {
  return (
    windows.find(
      (w) =>
        w.layer === 0 &&
        w.onscreen &&
        w.bounds?.width >= 800 &&
        w.bounds?.height >= 500 &&
        (String(w.title || '').includes('MM3A Studio') ||
          String(w.ownerName || '')
            .toLowerCase()
            .includes('mm3a')),
    ) ?? null
  );
}

export function matchMascotWindow(windows, { requireOnscreen = true } = {}) {
  return (
    windows.find((w) => {
      const widthMatch = Math.round(w.bounds?.width ?? 0) === MASCOT_EXPECTED_WIDTH;
      const heightMatch = Math.round(w.bounds?.height ?? 0) === MASCOT_EXPECTED_HEIGHT;
      const layerMatch = w.layer === MASCOT_EXPECTED_LAYER;
      const titleMatch = MASCOT_TITLES.some((t) => String(w.title || '').includes(t));
      const onscreenMatch = requireOnscreen ? Boolean(w.onscreen) : true;
      return widthMatch && heightMatch && layerMatch && onscreenMatch && titleMatch;
    }) ?? null
  );
}

export function matchPopoverWindow(windows) {
  return (
    windows.find((w) => {
      const widthMatch = Math.round(w.bounds?.width ?? 0) === POPOVER_EXPECTED_WIDTH;
      const heightMatch = Math.round(w.bounds?.height ?? 0) === POPOVER_EXPECTED_HEIGHT;
      const titleMatch = POPOVER_TITLES.some((t) => String(w.title || '').includes(t));
      return widthMatch && heightMatch && titleMatch;
    }) ?? null
  );
}

// ---------------------------------------------------------------------------
// Orca Computer Use 后台封装（绝不传 --restore-window）
// ---------------------------------------------------------------------------

function runOrcaComputer(orcaCmd, subArgs, timeoutMs = 20_000) {
  if (subArgs.includes('--restore-window')) {
    throw new Error('安全红线拦截：严禁在后台自动化脚本中传递 --restore-window');
  }
  const res = spawnSync(orcaCmd, ['computer', ...subArgs, '--json'], {
    encoding: 'utf8',
    timeout: timeoutMs,
    maxBuffer: 24 * 1024 * 1024,
  });
  const rawOut = (res.stdout || '').trim();
  let parsed = null;
  if (rawOut) {
    try {
      parsed = JSON.parse(rawOut);
    } catch {
      parsed = null;
    }
  }
  if (res.status !== 0 || parsed?.ok === false) {
    const errMsg =
      parsed?.error?.message ||
      parsed?.message ||
      (res.stderr || rawOut || `exit ${res.status}`).trim();
    const err = new Error(`orca computer ${subArgs[0]} 失败：${errMsg}`);
    err.code = parsed?.error?.code || 'ORCA_COMPUTER_FAILED';
    err.payload = parsed;
    throw err;
  }
  return parsed?.result ?? parsed;
}

/**
 * 解析 orca computer 返回的 snapshot.treeText，提取带数字索引的元素行。
 * 兼容三种常见格式：
 * - macOS orca computer 原生格式：`12 button 设置 主题 · 语言 · 托盘 · 权限`
 * - 方括号格式：`[42] button "设置"`
 * - 冒号格式：`42: AXButton "设置"`
 */
export function parseAxTreeElements(treeText) {
  if (typeof treeText !== 'string' || !treeText.trim()) return [];
  const elements = [];
  for (const rawLine of treeText.split(/\r?\n/)) {
    const line = rawLine.trim();
    if (!line) continue;
    // 跳过汇总头行，如 `1 of 114 elements match "设置"; ...` 或 `... 10 more not shown`
    if (/^\d+\s+(?:of\s+\d+\s+)?elements?\b/i.test(line)) continue;
    if (/^\.\.\.\s*\d+\s+more\b/i.test(line)) continue;
    const match = line.match(/^(?:[~+-]\s*)?(?:\[(\d+)\]|(\d+):|(\d+))\s+(.*)$/);
    if (!match) continue;
    const index = Number(match[1] ?? match[2] ?? match[3]);
    const rest = match[4] ?? '';
    elements.push({
      index,
      text: rest,
      rawLine: line,
      disabled: /\bdisabled\b/i.test(rest),
    });
  }
  return elements;
}

function extractAxLabel(elementText) {
  let s = String(elementText || '').trim();
  // 去掉末尾状态后缀，例如 `, Value: 0` / `, Value: 1` / ` disabled`
  s = s.replace(/,\s*Value:\s*[^,]+$/i, '').trim();
  s = s.replace(/\s+disabled$/i, '').trim();
  // 去掉常见角色前缀
  s = s
    .replace(
      /^(?:radio\s+button|radio\s+group|standard\s+window|scroll\s+area|html\s+content|static\s+text|menu\s+item|ax[a-z]+|button|radio|tab|checkbox|menuitem|link|text|status|container|group)\s+/i,
      '',
    )
    .trim();
  // 去掉首尾双引号
  if (s.startsWith('"') && s.endsWith('"') && s.length >= 2) {
    s = s.slice(1, -1).trim();
  }
  return s;
}

export function findAxElementByText(treeText, candidates, options = {}) {
  const elements = parseAxTreeElements(treeText);
  const needles = (Array.isArray(candidates) ? candidates : [candidates]).map((s) =>
    s.toLowerCase(),
  );
  const preferClickable = options.preferClickable !== false;
  const requireInteractive = options.requireInteractive === true;
  const matches = elements.filter((el) => {
    if (el.disabled && options.ignoreDisabled !== false) return false;
    const lower = el.text.toLowerCase();
    return needles.some((n) => lower.includes(n));
  });

  if (matches.length === 0) return null;

  const isInteractive = (el) =>
    /\b(button|axbutton|radio\s+button|radio|tab|checkbox|menuitem|link)\b/i.test(el.text) &&
    !/^radio\s+group\b/i.test(el.text);

  const pool = requireInteractive
    ? matches.filter(isInteractive)
    : preferClickable && matches.some(isInteractive)
      ? matches.filter(isInteractive)
      : matches;

  if (pool.length === 0) return null;

  // 优先精确匹配控件标题（避免「柔和」误命中「经典磨砂 柔和克制的半透明磨砂玻璃层次」等描述文案）
  const exactMatch = pool.find((el) => {
    const label = extractAxLabel(el.text).toLowerCase();
    return needles.some((n) => label === n);
  });
  if (exactMatch) return exactMatch;

  const prefixMatch = pool.find((el) => {
    const label = extractAxLabel(el.text).toLowerCase();
    return needles.some((n) => label.startsWith(n));
  });
  if (prefixMatch) return prefixMatch;

  return pool[0];
}

/**
 * 使用 `get-app-state --query` 精准查询目标控件（绕过大型页面截断，保持索引与完整树一致）。
 */
function queryAxElement(orcaCmd, appSelector, windowArgs, candidates, options = {}) {
  const list = Array.isArray(candidates) ? candidates : [candidates];
  for (const needle of list) {
    const res = runOrcaComputer(orcaCmd, [
      'get-app-state',
      '--app',
      appSelector,
      ...windowArgs,
      '--query',
      needle,
      '--no-screenshot',
    ]);
    const tree = res?.snapshot?.treeText ?? '';
    const found = findAxElementByText(tree, [needle], options);
    if (found) return found;
  }
  return null;
}

function isAxRadioSelected(el) {
  return /,\s*Value:\s*(?:1|true)\b/i.test(String(el?.text || ''));
}

async function clickRadioAndAssertSelected(
  orcaCmd,
  appSelector,
  windowArgs,
  candidates,
  label,
  timeoutMs,
) {
  const target = queryAxElement(orcaCmd, appSelector, windowArgs, candidates, {
    requireInteractive: true,
  });
  if (!target) {
    throw new Error(`未找到可交互控件「${label}」`);
  }
  if (!isAxRadioSelected(target)) {
    runOrcaComputer(orcaCmd, [
      'click',
      '--app',
      appSelector,
      ...windowArgs,
      '--element-index',
      String(target.index),
      '--no-screenshot',
    ]);
  }
  return pollUntil(
    async () => {
      const updated = queryAxElement(orcaCmd, appSelector, windowArgs, candidates, {
        requireInteractive: true,
      });
      return updated && isAxRadioSelected(updated) ? updated : null;
    },
    { timeoutMs, intervalMs: 200, label: `控件「${label}」切换为选中态` },
  );
}

/**
 * 从桌宠摸头前后的无障碍树中精准提取实时互动气泡正文节点，
 * 排除窗口标题行（standard window）、滚动区与舞台按钮，兼容 WKWebView 将
 * `<div role="status">` 映射为 `container, Text: ...` 的真实表现。
 */
export function findMascotBubbleElement(beforeTree, afterTree, stageElementIndex = null) {
  const beforeTexts = new Set(parseAxTreeElements(beforeTree).map((el) => el.text.trim()));
  const afterElements = parseAxTreeElements(afterTree);

  const candidates = afterElements.filter((el) => {
    if (stageElementIndex !== null && el.index === stageElementIndex) return false;
    const text = el.text.trim();
    if (!text) return false;
    if (MASCOT_TITLES.some((t) => text.includes(t))) return false;
    if (UI_SELECTORS.mascotStage.some((s) => text.includes(s))) return false;
    if (
      /^(?:standard window|window|scroll area|html content|webarea|button|axwindow|axscrollarea|axwebarea|axbutton)\b/i.test(
        text,
      )
    ) {
      return false;
    }
    const isTextRole = /^(?:text|static text|statictext|axstatictext|status|axstatus)\b/i.test(
      text,
    );
    const isTextBearingContainer =
      /^(?:container|group|axgroup)\b/i.test(text) && /,\s*Text:\s*\S/i.test(text);
    return isTextRole || isTextBearingContainer;
  });

  if (candidates.length === 0) return null;

  // 优先选择点击后新出现且正文最长的文本节点
  const newlyAppeared = candidates.filter((el) => !beforeTexts.has(el.text.trim()));
  const pool = newlyAppeared.length > 0 ? newlyAppeared : candidates;
  pool.sort((a, b) => b.text.length - a.text.length);
  return pool[0];
}

function persistScreenshotFromResult(result, destPath) {
  const shot = result?.screenshot;
  if (!shot) {
    throw new Error(`orca computer 未返回截图对象，无法写入 ${destPath}`);
  }
  if (shot.path && existsSync(shot.path)) {
    copyFileSync(shot.path, destPath);
    return destPath;
  }
  if (typeof shot.data === 'string' && shot.data.length > 0) {
    writeFileSync(destPath, Buffer.from(shot.data, 'base64'));
    return destPath;
  }
  throw new Error(`orca computer 截图对象既无有效 path 也无 base64 data（目标：${destPath}）`);
}

function captureWindowAlphaPng(windowId, destPath) {
  const res = spawnSync('/usr/sbin/screencapture', ['-x', '-o', '-l', String(windowId), destPath], {
    encoding: 'utf8',
    timeout: 15_000,
  });
  if (res.status !== 0 || !existsSync(destPath)) {
    throw new Error(
      `screencapture -x -o -l ${windowId} 失败：${(res.stderr || res.stdout || '').trim()}`,
    );
  }
  return destPath;
}

// ---------------------------------------------------------------------------
// Vite Dev Bridge 探测与零错误追踪
// ---------------------------------------------------------------------------

async function fetchDevBridgeJson(bridgeUrl, endpoint) {
  const normalizedBase = bridgeUrl.replace(/\/+$/, '');
  const parsed = new URL(normalizedBase);
  const candidateBases = [normalizedBase];
  if (parsed.hostname === 'localhost') {
    candidateBases.push(`${parsed.protocol}//[::1]:${parsed.port || 1420}`);
    candidateBases.push(`${parsed.protocol}//127.0.0.1:${parsed.port || 1420}`);
  } else if (parsed.hostname === '127.0.0.1') {
    candidateBases.push(`${parsed.protocol}//[::1]:${parsed.port || 1420}`);
  } else if (parsed.hostname === '[::1]' || parsed.hostname === '::1') {
    candidateBases.push(`${parsed.protocol}//127.0.0.1:${parsed.port || 1420}`);
  }

  let lastErr = null;
  for (const base of candidateBases) {
    const url = `${base}${endpoint}`;
    const controller = new AbortController();
    const timer = setTimeout(() => controller.abort(), 5_000);
    try {
      const res = await fetch(url, { signal: controller.signal });
      if (!res.ok) {
        throw new Error(`Dev Bridge HTTP ${res.status} (${endpoint})`);
      }
      return await res.json();
    } catch (err) {
      lastErr = err;
    } finally {
      clearTimeout(timer);
    }
  }
  throw lastErr ?? new Error(`无法连接 Dev Bridge (${bridgeUrl}${endpoint})`);
}

function summarizeDevBridgeHealth(health) {
  const windows = health?.windows ?? {};
  let totalErrors = 0;
  for (const info of Object.values(windows)) {
    totalErrors += Number(info?.errorCount ?? 0);
  }
  return {
    ok: Boolean(health?.ok),
    reportedWindows: Object.keys(windows),
    windows,
    totalErrors,
  };
}

// ---------------------------------------------------------------------------
// Tauri Dev 生命周期管理（强制 MM3A_MOCK_TRACK=v2full）
// ---------------------------------------------------------------------------

function findRunningStudioPid() {
  const windows = listCoreGraphicsWindows({ owner: 'mm3a' });
  const mainWin = matchMainWindow(windows);
  if (mainWin?.pid) return mainWin.pid;

  const pgrep = spawnSync('pgrep', ['-f', 'target/debug/mm3a-studio'], { encoding: 'utf8' });
  if (pgrep.status === 0) {
    const pid = Number((pgrep.stdout || '').trim().split(/\s+/)[0]);
    if (Number.isInteger(pid) && pid > 0) return pid;
  }
  return null;
}

function launchTauriDevWithMockTrack() {
  const repoRoot = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
  const child = spawn(
    'pnpm',
    [
      '--filter',
      '@mm3a/studio',
      'tauri',
      'dev',
      '--config',
      'src-tauri/tauri.dev.conf.json',
      '--',
      '--features',
      'dev-debug',
    ],
    {
      cwd: repoRoot,
      detached: true,
      stdio: ['ignore', 'pipe', 'pipe'],
      env: {
        ...process.env,
        // 硬件安全红线：强制隔离真实 MM3A 音箱，严禁向真实硬件发任何写命令
        MM3A_MOCK_TRACK: 'v2full',
      },
    },
  );

  const recentLogs = [];
  const collect = (chunk) => {
    const lines = String(chunk).split(/\r?\n/).filter(Boolean);
    for (const line of lines) {
      recentLogs.push(line);
      if (recentLogs.length > 80) recentLogs.shift();
    }
  };
  child.stdout?.on('data', collect);
  child.stderr?.on('data', collect);

  return { child, recentLogs };
}

function isPidAlive(pid) {
  if (!Number.isInteger(pid) || pid <= 0) return false;
  try {
    process.kill(pid, 0);
    return true;
  } catch {
    return false;
  }
}

function listListeningPidsOnPort(port) {
  if (!Number.isInteger(port) || port <= 0) return [];
  const res = spawnSync('lsof', ['-nP', `-iTCP:${port}`, '-sTCP:LISTEN', '-t'], {
    encoding: 'utf8',
    timeout: 5_000,
  });
  if (res.status !== 0 || !res.stdout) return [];
  return res.stdout
    .trim()
    .split(/\s+/)
    .map((s) => Number(s))
    .filter((n) => Number.isInteger(n) && n > 0);
}

function sendSignalToGroupOrPid(pid, signal) {
  if (!Number.isInteger(pid) || pid <= 0) return;
  try {
    process.kill(-pid, signal);
  } catch {
    try {
      process.kill(pid, signal);
    } catch {
      // 进程可能已退出
    }
  }
}

function killProcessGroupImmediate(child, extraPids = []) {
  if (child?.pid) {
    sendSignalToGroupOrPid(child.pid, 'SIGTERM');
  }
  for (const pid of extraPids) {
    if (isPidAlive(pid)) {
      try {
        process.kill(pid, 'SIGTERM');
      } catch {
        // 忽略已退出进程
      }
    }
  }
}

async function killProcessGroupAndWait(child, { extraPids = [], bridgePort = null } = {}) {
  const trackedPids = new Set(extraPids.filter((p) => Number.isInteger(p) && p > 0));
  if (bridgePort) {
    for (const pid of listListeningPidsOnPort(bridgePort)) {
      trackedPids.add(pid);
    }
  }

  killProcessGroupImmediate(child, [...trackedPids]);

  const deadline = Date.now() + 4_000;
  while (Date.now() < deadline) {
    const childAlive = child?.pid && child.exitCode === null && isPidAlive(child.pid);
    const anyExtraAlive = [...trackedPids].some((p) => isPidAlive(p));
    if (!childAlive && !anyExtraAlive) return;
    await sleep(150);
  }

  if (child?.pid) {
    sendSignalToGroupOrPid(child.pid, 'SIGKILL');
  }
  for (const pid of trackedPids) {
    if (isPidAlive(pid)) {
      try {
        process.kill(pid, 'SIGKILL');
      } catch {
        // 忽略已退出进程
      }
    }
  }
  await sleep(200);
}

async function pollUntil(fn, { timeoutMs, intervalMs = 350, label }) {
  const deadline = Date.now() + timeoutMs;
  let lastError = null;
  while (Date.now() < deadline) {
    try {
      const value = await fn();
      if (value) return value;
    } catch (err) {
      lastError = err;
    }
    await sleep(intervalMs);
  }
  throw new Error(
    `等待超时（${label}, ${timeoutMs} ms）${lastError ? `：${lastError.message}` : ''}`,
  );
}

// ---------------------------------------------------------------------------
// 预检（--skip-launch）与完整原生三窗实测流程
// ---------------------------------------------------------------------------

export function evaluatePreflight(options = {}) {
  const orcaCmd = resolveOrcaCli();
  const isMac = process.platform === 'darwin';
  const hasSwift = existsSync('/usr/bin/swift');
  const hasScreencapture = existsSync('/usr/sbin/screencapture');
  const hasOrca = commandExists(orcaCmd);

  let cgProbeOk = false;
  let cgProbeError = null;
  if (isMac && hasSwift) {
    try {
      listCoreGraphicsWindows({ owner: 'WindowServer' });
      cgProbeOk = true;
    } catch (err) {
      cgProbeError = err instanceof Error ? err.message : String(err);
    }
  }

  return {
    platform: process.platform,
    isMac,
    orcaCmd,
    tools: {
      swift: hasSwift,
      screencapture: hasScreencapture,
      orca: hasOrca,
      coreGraphicsProbe: cgProbeOk,
    },
    cgProbeError,
    forcedMockTrack: 'v2full',
    restoreWindowForbidden: true,
    bridgeUrl: options.bridgeUrl ?? DEFAULT_BRIDGE_URL,
    readyForLiveRun: isMac && hasSwift && hasScreencapture && hasOrca && cgProbeOk,
  };
}

async function runCheck(checks, id, name, fn) {
  const start = Date.now();
  console.error(`[verify_studio_native_macos] ▶ ${id}: ${name}`);
  try {
    const details = await fn();
    const durationMs = Date.now() - start;
    console.error(`[verify_studio_native_macos] ✔ ${id} (${durationMs} ms)`);
    checks.push({ id, name, status: 'pass', durationMs, details });
    return { ok: true, details };
  } catch (err) {
    const message = err instanceof Error ? err.message : String(err);
    const durationMs = Date.now() - start;
    console.error(`[verify_studio_native_macos] ✖ ${id} (${durationMs} ms): ${message}`);
    checks.push({
      id,
      name,
      status: 'fail',
      durationMs,
      details: { error: message },
    });
    return { ok: false, error: message };
  }
}

export async function runNativeMacosVerification(options = {}) {
  const startedAt = Date.now();
  const outputDir = options.outputDir
    ? path.resolve(options.outputDir)
    : mkdtempSync(path.join(os.tmpdir(), 'mm3a-native-qa-'));
  mkdirSync(outputDir, { recursive: true });

  const preflight = evaluatePreflight(options);
  const reportPath = path.join(outputDir, 'native-qa-report.json');

  if (options.skipLaunch) {
    const dryReport = {
      schemaVersion: '1.0.0',
      generatedAt: new Date().toISOString(),
      mode: 'skip-launch',
      platform: process.platform,
      outputDir,
      mockTrack: 'v2full',
      preflight,
      windows: [],
      devBridge: null,
      checks: [
        {
          id: 'preflight_structure',
          name: '环境与工具链干跑预检（--skip-launch）',
          status: 'pass',
          durationMs: Date.now() - startedAt,
          details: preflight,
        },
      ],
      screenshots: [],
      summary: {
        ok: true,
        passed: 1,
        failed: 0,
        skipped: 0,
        totalDurationMs: Date.now() - startedAt,
      },
    };
    writeFileSync(reportPath, `${JSON.stringify(dryReport, null, 2)}\n`, 'utf8');
    return { reportPath, report: dryReport };
  }

  if (!preflight.readyForLiveRun) {
    throw new Error(
      `原生 macOS 验证环境未就绪：${JSON.stringify({
        isMac: preflight.isMac,
        tools: preflight.tools,
        cgProbeError: preflight.cgProbeError,
      })}`,
    );
  }

  const orcaCmd = preflight.orcaCmd;
  const bridgeUrl = options.bridgeUrl ?? DEFAULT_BRIDGE_URL;
  const bridgePort = Number(new URL(bridgeUrl).port || 1420);
  const stepTimeoutMs = options.stepTimeoutMs ?? DEFAULT_STEP_TIMEOUT_MS;
  const repoRoot = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
  const tauriCargoTomlPath = path.join(repoRoot, 'apps/studio/src-tauri/Cargo.toml');
  let tauriCargoTomlSnapshot = null;
  const checks = [];
  const screenshots = [];
  let spawnedProc = null;
  let targetPid = null;
  let mainWindow = null;
  let mascotWindow = null;
  let lastDevBridgeHealth = null;
  let windowsSnapshot = [];

  const restoreTauriCargoTomlIfMutated = () => {
    if (tauriCargoTomlSnapshot === null || !existsSync(tauriCargoTomlPath)) return;
    try {
      const current = readFileSync(tauriCargoTomlPath, 'utf8');
      if (current !== tauriCargoTomlSnapshot) {
        writeFileSync(tauriCargoTomlPath, tauriCargoTomlSnapshot, 'utf8');
      }
    } catch {
      // 忽略只读文件系统场景
    }
    tauriCargoTomlSnapshot = null;
  };
  const cleanupSync = () => {
    if (spawnedProc) {
      const extraPids = new Set(targetPid ? [targetPid] : []);
      for (const pid of listListeningPidsOnPort(bridgePort)) {
        extraPids.add(pid);
      }
      killProcessGroupImmediate(spawnedProc.child, [...extraPids]);
      spawnedProc = null;
    }
    restoreTauriCargoTomlIfMutated();
  };
  const cleanupAsync = async () => {
    if (spawnedProc) {
      const proc = spawnedProc;
      spawnedProc = null;
      await killProcessGroupAndWait(proc.child, {
        extraPids: targetPid ? [targetPid] : [],
        bridgePort,
      });
    }
    restoreTauriCargoTomlIfMutated();
  };
  const onSignal = () => {
    cleanupSync();
    process.exit(130);
  };
  process.once('SIGINT', onSignal);
  process.once('SIGTERM', onSignal);

  try {
    // 1. 进程拉起或复用（强制 MM3A_MOCK_TRACK=v2full）
    if (options.reuseRunning) {
      targetPid = findRunningStudioPid();
    }
    if (!targetPid) {
      const occupiedPids = listListeningPidsOnPort(bridgePort);
      if (occupiedPids.length > 0) {
        throw new Error(
          `启动前检测到端口 ${bridgePort} 已被占用（PID=${occupiedPids.join(', ')}），请先清理占用进程或显式传入 --reuse-running`,
        );
      }
      // `@tauri-apps/cli` 在 macOSPrivateApi=true 下会改写 Cargo.toml；提前快照并在退出时还原，避免污染工作区
      if (existsSync(tauriCargoTomlPath)) {
        tauriCargoTomlSnapshot = readFileSync(tauriCargoTomlPath, 'utf8');
      }
      spawnedProc = launchTauriDevWithMockTrack();
      const discovered = await pollUntil(
        async () => {
          if (spawnedProc.child.exitCode !== null) {
            const tail = spawnedProc.recentLogs.slice(-25).join('\n');
            throw new Error(`Tauri Dev 提前退出（exit=${spawnedProc.child.exitCode}）：\n${tail}`);
          }
          const pid = findRunningStudioPid();
          if (!pid) return null;
          const wins = listCoreGraphicsWindows({ pid });
          const main = matchMainWindow(wins);
          if (!main) return null;
          const health = await fetchDevBridgeJson(bridgeUrl, '/__mm3a_dev/health');
          if (!health?.ok) return null;
          return { pid, main, wins, health };
        },
        {
          timeoutMs: options.launchTimeoutMs ?? DEFAULT_LAUNCH_TIMEOUT_MS,
          intervalMs: 1_000,
          label: 'Tauri Dev 主窗与 Dev Bridge 就绪',
        },
      );
      targetPid = discovered.pid;
      mainWindow = discovered.main;
      windowsSnapshot = discovered.wins;
      lastDevBridgeHealth = summarizeDevBridgeHealth(discovered.health);
    }

    const appSelector = `pid:${targetPid}`;

    // Check 1: CoreGraphics 三窗与 Dev Bridge 健康探测
    await runCheck(
      checks,
      'env_and_bridge_health',
      'CoreGraphics 窗口探测与 Dev Bridge 健康检查',
      async () => {
        windowsSnapshot = listCoreGraphicsWindows({ pid: targetPid });
        mainWindow = matchMainWindow(windowsSnapshot);
        if (!mainWindow) {
          throw new Error(`未找到 PID=${targetPid} 的 layer=0 主窗口`);
        }
        const health = await fetchDevBridgeJson(bridgeUrl, '/__mm3a_dev/health');
        lastDevBridgeHealth = summarizeDevBridgeHealth(health);
        if (!lastDevBridgeHealth.ok) {
          throw new Error('Vite Dev Bridge 返回 ok=false');
        }
        if (lastDevBridgeHealth.totalErrors > 0) {
          throw new Error(`Dev Bridge 启动即存在 ${lastDevBridgeHealth.totalErrors} 条前端错误`);
        }
        const popoverWindow = matchPopoverWindow(windowsSnapshot);
        return {
          pid: targetPid,
          mainWindowId: mainWindow.windowId,
          popoverWindow: popoverWindow
            ? {
                windowId: popoverWindow.windowId,
                bounds: popoverWindow.bounds,
                layer: popoverWindow.layer,
                onscreen: popoverWindow.onscreen,
                title: popoverWindow.title,
              }
            : null,
          windowCount: windowsSnapshot.length,
          devBridge: lastDevBridgeHealth,
        };
      },
    );

    const mainWidArgs = mainWindow ? ['--window-id', String(mainWindow.windowId)] : [];

    // Check 2: 主窗初始控制台截图
    let currentMainTree = '';
    await runCheck(
      checks,
      'main_console_capture',
      '抓取原生主窗控制台 ScreenCaptureKit 截图',
      async () => {
        // Ready-to-Show 窗口 show() 后 WKWebView 首帧 AX 树仅有标题栏按钮，须等 HTML content 挂出导航项再截屏
        await pollUntil(
          async () => {
            const probe = runOrcaComputer(orcaCmd, [
              'get-app-state',
              '--app',
              appSelector,
              ...mainWidArgs,
              '--no-screenshot',
            ]);
            const tree = probe?.snapshot?.treeText ?? '';
            return findAxElementByText(tree, UI_SELECTORS.settingsNav, {
              requireInteractive: true,
            });
          },
          {
            timeoutMs: 8_000,
            intervalMs: 300,
            label: '主窗无障碍树暴露「设置 / Settings」导航按钮',
          },
        );
        const state = runOrcaComputer(orcaCmd, [
          'get-app-state',
          '--app',
          appSelector,
          ...mainWidArgs,
        ]);
        currentMainTree = state?.snapshot?.treeText ?? '';
        const outPath = path.join(outputDir, '01-native-main-console.png');
        persistScreenshotFromResult(state, outPath);
        screenshots.push({
          id: '01-native-main-console',
          path: outPath,
          windowKind: 'main',
          role: 'window-capture',
          label: '原生主窗控制台首屏',
        });
        return { screenshot: outPath };
      },
    );

    // Check 3: 切换设置页、确保亮色主题并切换光感「柔和 -> 通透」实拍 WKWebView 弹簧收敛态
    await runCheck(
      checks,
      'main_settings_light',
      '进入设置页并切换亮色与柔和/通透玻璃光感',
      async () => {
        const navBtn = findAxElementByText(currentMainTree, UI_SELECTORS.settingsNav);
        if (!navBtn) {
          throw new Error('未在主窗无障碍树中找到「设置 / Settings」导航项');
        }
        runOrcaComputer(orcaCmd, [
          'click',
          '--app',
          appSelector,
          ...mainWidArgs,
          '--element-index',
          String(navBtn.index),
          '--no-screenshot',
        ]);
        await pollUntil(
          async () => {
            const probe = runOrcaComputer(orcaCmd, [
              'get-app-state',
              '--app',
              appSelector,
              ...mainWidArgs,
              '--no-screenshot',
            ]);
            const tree = probe?.snapshot?.treeText ?? '';
            currentMainTree = tree;
            return (
              findAxElementByText(tree, UI_SELECTORS.sendTestNotification) ||
              findAxElementByText(tree, UI_SELECTORS.glassSubtle)
            );
          },
          { timeoutMs: stepTimeoutMs, intervalMs: 350, label: '设置页控件就绪' },
        );

        const lightEl = await clickRadioAndAssertSelected(
          orcaCmd,
          appSelector,
          mainWidArgs,
          UI_SELECTORS.lightThemeCard,
          '樱羽晴空 / Sakura Sky',
          stepTimeoutMs,
        );
        const liquidEl = await clickRadioAndAssertSelected(
          orcaCmd,
          appSelector,
          mainWidArgs,
          UI_SELECTORS.glassModeLiquid,
          '液态玻璃 / Liquid Glass',
          stepTimeoutMs,
        );
        const subtleEl = await clickRadioAndAssertSelected(
          orcaCmd,
          appSelector,
          mainWidArgs,
          UI_SELECTORS.glassSubtle,
          '光感强度-柔和 / Subtle',
          stepTimeoutMs,
        );
        // 等待滑块先停稳在「柔和」，再跨轨滑向「通透」验证完整双时钟弹簧收敛
        await sleep(350);
        const vividEl = await clickRadioAndAssertSelected(
          orcaCmd,
          appSelector,
          mainWidArgs,
          UI_SELECTORS.glassVivid,
          '光感强度-通透 / Vivid',
          stepTimeoutMs,
        );
        await sleep(600);

        const state = runOrcaComputer(orcaCmd, [
          'get-app-state',
          '--app',
          appSelector,
          ...mainWidArgs,
        ]);
        currentMainTree = state?.snapshot?.treeText ?? '';
        const outPath = path.join(outputDir, '02-native-main-settings-light.png');
        persistScreenshotFromResult(state, outPath);
        screenshots.push({
          id: '02-native-main-settings-light',
          path: outPath,
          windowKind: 'main',
          role: 'window-capture',
          label: '设置页亮色与液态玻璃光感滑块收敛态实拍',
        });
        return {
          screenshot: outPath,
          selectedLightTheme: lightEl.text,
          selectedLiquidGlass: liquidEl.text,
          toggledSubtle: subtleEl.text,
          toggledVivid: vividEl.text,
        };
      },
    );

    // Check 4: 切换星月监听暗色主题并验证液态玻璃双层防直透 + 光感切换
    await runCheck(
      checks,
      'main_settings_dark_glass',
      '切换星月监听暗色双层液态玻璃与光感档位',
      async () => {
        const darkEl = await clickRadioAndAssertSelected(
          orcaCmd,
          appSelector,
          mainWidArgs,
          UI_SELECTORS.darkThemeCard,
          '星月监听 / Starlight Monitor',
          stepTimeoutMs,
        );
        const subtleEl = await clickRadioAndAssertSelected(
          orcaCmd,
          appSelector,
          mainWidArgs,
          UI_SELECTORS.glassSubtle,
          '光感强度-柔和 / Subtle',
          stepTimeoutMs,
        );
        await sleep(300);
        const vividEl = await clickRadioAndAssertSelected(
          orcaCmd,
          appSelector,
          mainWidArgs,
          UI_SELECTORS.glassVivid,
          '光感强度-通透 / Vivid',
          stepTimeoutMs,
        );
        await sleep(600);
        const state = runOrcaComputer(orcaCmd, [
          'get-app-state',
          '--app',
          appSelector,
          ...mainWidArgs,
        ]);
        currentMainTree = state?.snapshot?.treeText ?? '';
        const outPath = path.join(outputDir, '03-native-main-settings-dark.png');
        persistScreenshotFromResult(state, outPath);
        screenshots.push({
          id: '03-native-main-settings-dark',
          path: outPath,
          windowKind: 'main',
          role: 'window-capture',
          label: '星月监听暗色原生双层液态玻璃实拍',
        });
        return {
          screenshot: outPath,
          selectedDarkTheme: darkEl.text,
          toggledSubtle: subtleEl.text,
          toggledVivid: vividEl.text,
        };
      },
    );

    // Check 5: 发送测试通知并验证 UI 反馈与 Dev Bridge 零错误
    await runCheck(
      checks,
      'native_test_notification',
      '触发系统测试通知并校验零错误与反馈',
      async () => {
        let notifyBtn = queryAxElement(
          orcaCmd,
          appSelector,
          mainWidArgs,
          UI_SELECTORS.sendTestNotification,
          { requireInteractive: true },
        );
        if (!notifyBtn) {
          await clickRadioAndAssertSelected(
            orcaCmd,
            appSelector,
            mainWidArgs,
            UI_SELECTORS.settingsGeneralTab,
            '通用与系统 / General',
            stepTimeoutMs,
          );
          notifyBtn = await pollUntil(
            async () =>
              queryAxElement(orcaCmd, appSelector, mainWidArgs, UI_SELECTORS.sendTestNotification, {
                requireInteractive: true,
              }),
            {
              timeoutMs: stepTimeoutMs,
              intervalMs: 350,
              label: '通用与系统分区的发送测试按钮就绪',
            },
          ).catch((err) => {
            const diag = runOrcaComputer(orcaCmd, [
              'get-app-state',
              '--app',
              appSelector,
              ...mainWidArgs,
              '--query',
              '通知',
              '--no-screenshot',
            ]);
            const snippet = (diag?.snapshot?.treeText ?? '').slice(0, 600);
            throw new Error(`${err.message} | AX(通知): ${snippet}`);
          });
        }
        if (!notifyBtn) {
          throw new Error('未找到「发送测试 / Send Test」按钮');
        }
        runOrcaComputer(orcaCmd, [
          'click',
          '--app',
          appSelector,
          ...mainWidArgs,
          '--element-index',
          String(notifyBtn.index),
          '--no-screenshot',
        ]);

        const feedback = await pollUntil(
          async () => {
            const matched = queryAxElement(
              orcaCmd,
              appSelector,
              mainWidArgs,
              UI_SELECTORS.notificationFeedback,
              { preferClickable: false, ignoreDisabled: false },
            );
            if (matched) return matched;
            const state = runOrcaComputer(orcaCmd, [
              'get-app-state',
              '--app',
              appSelector,
              ...mainWidArgs,
              '--no-screenshot',
            ]);
            currentMainTree = state?.snapshot?.treeText ?? '';
            return findAxElementByText(currentMainTree, UI_SELECTORS.notificationFeedback, {
              preferClickable: false,
              ignoreDisabled: false,
            });
          },
          { timeoutMs: stepTimeoutMs, intervalMs: 400, label: '测试通知状态反馈出现' },
        );

        const refreshed = runOrcaComputer(orcaCmd, [
          'get-app-state',
          '--app',
          appSelector,
          ...mainWidArgs,
          '--no-screenshot',
        ]);
        currentMainTree = refreshed?.snapshot?.treeText ?? currentMainTree;

        const errorEvents = await fetchDevBridgeJson(bridgeUrl, '/__mm3a_dev/events?kind=error');
        const errorCount = Array.isArray(errorEvents?.events) ? errorEvents.events.length : 0;
        if (errorCount > 0) {
          throw new Error(`发送测试通知后 Dev Bridge 记录到 ${errorCount} 条错误事件`);
        }
        return { feedbackText: feedback.text, devBridgeErrorEvents: errorCount };
      },
    );

    // Check 6: 独立透明桌宠拉起、CoreGraphics 几何硬断言与 Alpha 原始截屏
    await runCheck(
      checks,
      'mascot_launch_and_alpha_capture',
      '拉起独立透明桌宠并验证 260x280 layer=5 与 Alpha 通道',
      async () => {
        const stepOutBtn = findAxElementByText(currentMainTree, UI_SELECTORS.stepOutMascot);
        if (!stepOutBtn) {
          throw new Error('未在侧栏找到「走出程序，开启桌面桌宠陪伴」按钮');
        }
        runOrcaComputer(orcaCmd, [
          'click',
          '--app',
          appSelector,
          ...mainWidArgs,
          '--element-index',
          String(stepOutBtn.index),
          '--no-screenshot',
        ]);

        mascotWindow = await pollUntil(
          async () => {
            const wins = listCoreGraphicsWindows({ pid: targetPid });
            windowsSnapshot = wins;
            return matchMascotWindow(wins, { requireOnscreen: true });
          },
          { timeoutMs: stepTimeoutMs, intervalMs: 350, label: '独立桌宠窗口 260x280 layer=5 出现' },
        );

        const mascotWidArgs = ['--window-id', String(mascotWindow.windowId)];
        const mascotState = runOrcaComputer(orcaCmd, [
          'get-app-state',
          '--app',
          appSelector,
          ...mascotWidArgs,
        ]);

        const idlePath = path.join(outputDir, '04-native-mascot-idle.png');
        persistScreenshotFromResult(mascotState, idlePath);
        screenshots.push({
          id: '04-native-mascot-idle',
          path: idlePath,
          windowKind: 'mascot',
          role: 'mascot-capture',
          label: '独立桌面桌宠静息态 2x 截图',
        });

        const alphaPath = path.join(outputDir, '04b-native-mascot-alpha.png');
        captureWindowAlphaPng(mascotWindow.windowId, alphaPath);
        screenshots.push({
          id: '04b-native-mascot-alpha',
          path: alphaPath,
          windowKind: 'mascot',
          role: 'mascot-alpha',
          checkAlphaBox: true,
          label: '独立桌面桌宠原始 Alpha 通道 PNG',
        });

        return {
          mascotWindowId: mascotWindow.windowId,
          bounds: mascotWindow.bounds,
          layer: mascotWindow.layer,
          title: mascotWindow.title,
          idleScreenshot: idlePath,
          alphaScreenshot: alphaPath,
        };
      },
    );

    // Check 7: 真实点击摸头桌宠并断言互动气泡
    await runCheck(
      checks,
      'mascot_pat_head_bubble',
      '摸头独立桌宠并硬断言实时互动气泡文本',
      async () => {
        if (!mascotWindow) {
          throw new Error('前置步骤未拉起独立桌宠窗口');
        }
        const mascotWidArgs = ['--window-id', String(mascotWindow.windowId)];
        const beforeReady = await pollUntil(
          async () => {
            const state = runOrcaComputer(orcaCmd, [
              'get-app-state',
              '--app',
              appSelector,
              ...mascotWidArgs,
              '--no-screenshot',
            ]);
            const tree = state?.snapshot?.treeText ?? '';
            const btn =
              findAxElementByText(tree, UI_SELECTORS.mascotStage) ??
              parseAxTreeElements(tree).find((e) => /\b(button|axbutton)\b/i.test(e.text));
            return btn ? { tree, stageBtn: btn } : null;
          },
          { timeoutMs: stepTimeoutMs, intervalMs: 300, label: '独立桌宠交互舞台按钮就绪' },
        );
        const beforeTree = beforeReady.tree;
        const stageBtn = beforeReady.stageBtn;

        runOrcaComputer(orcaCmd, [
          'click',
          '--app',
          appSelector,
          ...mascotWidArgs,
          '--element-index',
          String(stageBtn.index),
          '--no-screenshot',
        ]);

        const bubbleCapture = await pollUntil(
          async () => {
            const state = runOrcaComputer(orcaCmd, [
              'get-app-state',
              '--app',
              appSelector,
              ...mascotWidArgs,
            ]);
            const tree = state?.snapshot?.treeText ?? '';
            const bubbleEl = findMascotBubbleElement(beforeTree, tree, stageBtn.index);
            return bubbleEl ? { state, bubbleEl } : null;
          },
          { timeoutMs: stepTimeoutMs, intervalMs: 350, label: '桌宠摸头实时互动气泡出现' },
        );

        const bubblePath = path.join(outputDir, '05-native-mascot-bubble.png');
        persistScreenshotFromResult(bubbleCapture.state, bubblePath);
        screenshots.push({
          id: '05-native-mascot-bubble',
          path: bubblePath,
          windowKind: 'mascot',
          role: 'mascot-capture',
          label: '独立桌面桌宠摸头互动气泡实拍',
        });
        return {
          stageElementIndex: stageBtn.index,
          bubbleText: bubbleCapture.bubbleEl.text,
          screenshot: bubblePath,
        };
      },
    );

    // Check 8: 召回中枢并断言桌宠窗口正常收起
    await runCheck(
      checks,
      'mascot_recall_hidden',
      '召回桌宠并断言独立窗口收起（onscreen!=1）',
      async () => {
        const mainState = runOrcaComputer(orcaCmd, [
          'get-app-state',
          '--app',
          appSelector,
          ...mainWidArgs,
          '--no-screenshot',
        ]);
        currentMainTree = mainState?.snapshot?.treeText ?? '';
        const recallBtn = findAxElementByText(currentMainTree, UI_SELECTORS.recallMascot);
        if (!recallBtn) {
          throw new Error('未在主窗侧栏找到「召回中枢 / Recall to Hub」按钮');
        }
        runOrcaComputer(orcaCmd, [
          'click',
          '--app',
          appSelector,
          ...mainWidArgs,
          '--element-index',
          String(recallBtn.index),
          '--no-screenshot',
        ]);

        await pollUntil(
          async () => {
            const wins = listCoreGraphicsWindows({ pid: targetPid });
            windowsSnapshot = wins;
            return matchMascotWindow(wins, { requireOnscreen: true }) === null;
          },
          { timeoutMs: stepTimeoutMs, intervalMs: 350, label: '桌宠独立窗口收起' },
        );

        const finalHealth = await fetchDevBridgeJson(bridgeUrl, '/__mm3a_dev/health');
        lastDevBridgeHealth = summarizeDevBridgeHealth(finalHealth);
        if (lastDevBridgeHealth.totalErrors > 0) {
          throw new Error(`全流程结束后 Dev Bridge 存在 ${lastDevBridgeHealth.totalErrors} 条错误`);
        }
        return { recalled: true, devBridge: lastDevBridgeHealth };
      },
    );
  } finally {
    process.off('SIGINT', onSignal);
    process.off('SIGTERM', onSignal);
    await cleanupAsync();
  }

  const passed = checks.filter((c) => c.status === 'pass').length;
  const failed = checks.filter((c) => c.status === 'fail').length;
  const skipped = checks.filter((c) => c.status === 'skipped').length;

  const report = {
    schemaVersion: '1.0.0',
    generatedAt: new Date().toISOString(),
    mode: 'live',
    platform: process.platform,
    outputDir,
    pid: targetPid,
    mockTrack: 'v2full',
    preflight,
    windows: windowsSnapshot,
    devBridge: lastDevBridgeHealth,
    checks,
    screenshots,
    summary: {
      ok: failed === 0,
      passed,
      failed,
      skipped,
      totalDurationMs: Date.now() - startedAt,
    },
    aiJudge: null,
  };

  writeFileSync(reportPath, `${JSON.stringify(report, null, 2)}\n`, 'utf8');

  if (options.runAiJudge) {
    const aiReport = await runAiVisualQaJudge({ reportPath, outputDir });
    report.aiJudge = {
      ok: aiReport.ok,
      visionJudgeStatus: aiReport.visionJudgeStatus,
      physicalSummary: aiReport.physicalSummary,
      artifacts: aiReport.artifacts,
    };
    report.summary.ok = report.summary.ok && aiReport.ok;
    writeFileSync(reportPath, `${JSON.stringify(report, null, 2)}\n`, 'utf8');
  }

  return { reportPath, report };
}

function printHelp() {
  console.log(`用法：node scripts/verify_studio_native_macos.mjs [选项]

MM3A Studio 原生 macOS Tauri 2 三窗系统级自动化验证器（强制 MM3A_MOCK_TRACK=v2full，绝不触碰真机）

选项：
  --output-dir <dir>         指定报告与原生实拍 PNG 输出目录（默认创建系统临时目录）
  --reuse-running            复用已运行的 mm3a-studio 进程；未运行时自动以 dev-debug + v2full 拉起
  --skip-launch              仅执行 macOS 工具链预检与结构化干跑，不启动桌面窗口
  --run-ai-judge             实拍完成后自动串联 scripts/ai_visual_qa_judge.mjs 执行确定性像素门禁并生成 Agent 审查包
  --bridge-url <url>         覆盖 Vite Dev Bridge 地址（默认 http://localhost:1420）
  --launch-timeout-ms <ms>   拉起 Tauri Dev 等待超时（默认 180000）
  --step-timeout-ms <ms>     单步原生交互等待超时（默认 15000）
  -h, --help                 显示此帮助信息`);
}

async function main() {
  const opts = parseCliArgs(process.argv.slice(2));
  if (opts.help) {
    printHelp();
    process.exit(0);
  }

  const { reportPath, report } = await runNativeMacosVerification(opts);
  console.log(
    JSON.stringify(
      {
        ok: report.summary.ok,
        mode: report.mode,
        reportPath,
        summary: report.summary,
        aiJudge: report.aiJudge ?? null,
      },
      null,
      2,
    ),
  );
  process.exit(report.summary.ok ? 0 : 1);
}

const isDirectRun =
  process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url);
if (isDirectRun) {
  main().catch((err) => {
    console.error(
      `[verify_studio_native_macos] ${err instanceof Error ? err.message : String(err)}`,
    );
    process.exit(1);
  });
}
