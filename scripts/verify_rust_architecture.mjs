#!/usr/bin/env node
/**
 * MM3A Studio Rust 后端静态架构守门员（零依赖静态分析器）。
 *
 * 覆盖 8 条高危红线与反膨胀棘轮门禁：
 *   1. no-blocking-sync-tauri-command    (error) 禁止非 async #[tauri::command] 调用阻塞 I/O 或重计算
 *   2. no-lock-across-blocking-io        (error) 禁止持有 std::sync::MutexGuard 跨越磁盘/Keyring 阻塞 I/O
 *   3. no-whole-window-clear-glass       (error) 禁止整窗液态玻璃启用 Clear 直透风格
 *   4. no-unconditional-set-theme-override (error) 禁止无 follow_system 检查直接 set_theme(Some(...))
 *   5. clippy-too-many-lines-ratchet     (error) #[allow(clippy::too_many_lines)] 全仓计数只减不增
 *   6. rust-file-line-limit              (error) 生产 .rs 单文件硬红线 800 L（存量棘轮只减不增）
 *   7. no-prod-block-on                  (error) 异步生产 Rust 禁止新增 block_on 调用
 *   8. cargo-feature-isolation           (error) Cargo Feature 防泄漏与禁引入 rustls-tls 门禁
 *
 * 显式白名单注释协议（必须给出明确规则 ID 与括号内非空理由，仅作用于同行或下一行）：
 *   Rust: // arch-guard-ignore: <ruleId> (<reason>) 或 /* arch-guard-ignore: <ruleId> (<reason>) *\/
 *   （注：棘轮与 Cargo Feature 门禁不支持行级跳过。）
 */

import { existsSync, readdirSync, readFileSync, statSync } from 'node:fs';
import { extname, join, relative, resolve, sep } from 'node:path';
import { performance } from 'node:perf_hooks';
import process from 'node:process';
import { fileURLToPath } from 'node:url';
import {
  findBalancedBrace,
  skipRustAttributes,
  stripRustCommentsAndLiterals,
  stripRustTestItems,
} from './lib/rust-lexer.mjs';

export { stripRustCommentsAndLiterals, stripRustTestItems };

const __filename = fileURLToPath(import.meta.url);
const __dirname = resolve(__filename, '..');
const DEFAULT_ROOT_DIR = resolve(__dirname, '..');

/** 全仓 `#[allow(...clippy::too_many_lines...)]` / `#![allow(...)]` 棘轮硬上限（只准降不准涨）。 */
export const MAX_CLIPPY_TOO_MANY_LINES_ALLOWS = 28;

/** 生产 `.rs` 单文件硬红线（软预警 600 L，硬阻断 800 L；确保单次完整阅读）。 */
export const MAX_RUST_FILE_LINES = 800;

/** 存量超 800 L 生产 `.rs` 文件的显式递减棘轮上限（只准降不准涨，拆完即移除）。 */
export const RUST_FILE_LINE_RATCHET_LIMITS = new Map([
  ['crates/mm3a-protocol/src/gaia.rs', 1594],
  ['crates/mm3a-protocol/src/hid.rs', 1591],
  ['apps/studio/src-tauri/src/dev_debug.rs', 1512],
  ['apps/studio/src-tauri/src/commands.rs', 1502],
  ['apps/studio/src-tauri/src/automation_runtime.rs', 1465],
  ['apps/studio/src-tauri/src/tray.rs', 1239],
  ['apps/studio/src-tauri/src/power_events.rs', 1201],
  ['crates/mm3a-community/src/credentials.rs', 1127],
  ['apps/studio/src-tauri/src/updater.rs', 1105],
  ['crates/mm3a-ai/src/config.rs', 1014],
  ['apps/studio/src-tauri/src/dto.rs', 978],
  ['apps/studio/src-tauri/src/ai.rs', 974],
  ['crates/mm3a-community/src/auth.rs', 932],
  ['crates/mm3a-core/src/prefs.rs', 904],
  ['apps/studio/src-tauri/src/error.rs', 903],
  ['apps/studio/src-tauri/src/services/ota_service.rs', 856],
  ['crates/mm3a-storage/src/blobs.rs', 852],
  ['crates/mm3a-core/src/probe.rs', 834],
]);

/** 允许在生产代码中调用 `block_on` 的显式白名单（文件路径 -> 最大允许处数；当前 0 处）。 */
export const PROD_BLOCK_ON_ALLOWLIST = new Map();

/** 禁止将 `schemars` 放入 `[features].default` 的核心库 Crate 清单。 */
export const CORE_LIBRARY_CRATES_NO_DEFAULT_SCHEMARS = [
  'mm3a-protocol',
  'mm3a-fot',
  'mm3a-transport',
  'mm3a-community',
  'mm3a-ai',
  'mm3a-storage',
  'mm3a-core',
];

export const RUST_RULE_DEFINITIONS = [
  {
    id: 'no-blocking-sync-tauri-command',
    severity: 'error',
    summary:
      '禁止非 async #[tauri::command] 在主线程直接执行 SQLite/磁盘/Keyring/.fot/AutoEQ/子进程等阻塞操作',
  },
  {
    id: 'no-lock-across-blocking-io',
    severity: 'error',
    summary:
      '禁止持有 std::sync::MutexGuard 期间执行 sync_all/fs 读写/Keyring 等阻塞 I/O（专用 spawn_blocking io_lock 与 StorageEngine 除外）',
  },
  {
    id: 'no-whole-window-clear-glass',
    severity: 'error',
    summary: '禁止 liquid_glass.rs 与 mm3a-macos-glass 在整窗液态玻璃上启用 Clear 直透风格',
  },
  {
    id: 'no-unconditional-set-theme-override',
    severity: 'error',
    summary: '禁止无 follow_system 检查直接调用 set_theme(Some(...)) 强钉 NSWindow.appearance',
  },
  {
    id: 'clippy-too-many-lines-ratchet',
    severity: 'error',
    summary: `全仓 Rust clippy::too_many_lines 豁免数不得超过棘轮上限（当前上限 ${MAX_CLIPPY_TOO_MANY_LINES_ALLOWS}）`,
  },
  {
    id: 'rust-file-line-limit',
    severity: 'error',
    summary: `生产 .rs 单文件不得超过 ${MAX_RUST_FILE_LINES} 行（存量文件受只减不增棘轮白名单锁定）`,
  },
  {
    id: 'no-prod-block-on',
    severity: 'error',
    summary: '异步生产 Rust 代码禁止新增 block_on 调用（测试与显式白名单桥接除外）',
  },
  {
    id: 'cargo-feature-isolation',
    severity: 'error',
    summary:
      'src-tauri 禁含 rustls-tls、mm3a-daemon 的 clap 须为 optional = true、核心库 default 禁含 schemars',
  },
];

const KNOWN_RULE_IDS = new Set(RUST_RULE_DEFINITIONS.map((r) => r.id));
const NON_SUPPRESSIBLE_RULE_IDS = new Set([
  'clippy-too-many-lines-ratchet',
  'rust-file-line-limit',
  'cargo-feature-isolation',
]);
const SUPPRESSIBLE_RULE_IDS = new Set(
  RUST_RULE_DEFINITIONS.filter((r) => !NON_SUPPRESSIBLE_RULE_IDS.has(r.id)).map((r) => r.id),
);

function toPosix(p) {
  return p.split(sep).join('/');
}

const LINE_INDEX_CACHE_SIZE = 4;
const lineIndexCache = [];

function getNewlineOffsets(text) {
  for (let i = 0; i < lineIndexCache.length; i += 1) {
    if (lineIndexCache[i].text === text) {
      if (i > 0) {
        const hit = lineIndexCache[i];
        lineIndexCache.splice(i, 1);
        lineIndexCache.unshift(hit);
      }
      return lineIndexCache[0].offsets;
    }
  }
  const offsets = [];
  let pos = text.indexOf('\n');
  while (pos !== -1) {
    offsets.push(pos);
    pos = text.indexOf('\n', pos + 1);
  }
  lineIndexCache.unshift({ text, offsets });
  if (lineIndexCache.length > LINE_INDEX_CACHE_SIZE) {
    lineIndexCache.pop();
  }
  return offsets;
}

function lineNumberAt(text, index) {
  const target = Math.min(index, text.length);
  if (target <= 0) return 1;
  const offsets = getNewlineOffsets(text);
  let lo = 0;
  let hi = offsets.length;
  while (lo < hi) {
    const mid = (lo + hi) >>> 1;
    if (offsets[mid] < target) {
      lo = mid + 1;
    } else {
      hi = mid;
    }
  }
  return lo + 1;
}

function lineSnippet(lines, lineNum) {
  const raw = lines[lineNum - 1] ?? '';
  const trimmed = raw.trim();
  return trimmed.length > 160 ? `${trimmed.slice(0, 157)}...` : trimmed;
}

function collectRustFiles(dir, { includeTests = false } = {}) {
  if (!existsSync(dir) || !statSync(dir).isDirectory()) return [];
  const results = [];
  const stack = [dir];
  const ignoreDirs = includeTests
    ? new Set(['target', 'node_modules'])
    : new Set(['target', 'node_modules', 'tests']);
  while (stack.length > 0) {
    const current = stack.pop();
    for (const entry of readdirSync(current, { withFileTypes: true })) {
      if (entry.isDirectory()) {
        if (!ignoreDirs.has(entry.name)) {
          stack.push(join(current, entry.name));
        }
      } else if (entry.isFile() && extname(entry.name).toLowerCase() === '.rs') {
        if (
          !includeTests &&
          (entry.name === 'tests.rs' ||
            entry.name.endsWith('_test.rs') ||
            entry.name.endsWith('_tests.rs'))
        ) {
          continue;
        }
        results.push(join(current, entry.name));
      }
    }
  }
  return results.sort();
}

/**
 * 解析 Rust 文件内的合法 `arch-guard-ignore: <ruleId> (<reason>)` 行号白名单。
 */
export function parseRustSuppressions(content) {
  const suppressions = new Map();
  const pattern = /(?:\/\*|\/\/)\s*arch-guard-ignore:\s*([a-z0-9-]+)\s*\(([^)\n]+)\)\s*(?:\*\/)?/gi;

  const lines = content.split('\n');
  for (let idx = 0; idx < lines.length; idx += 1) {
    const lineText = lines[idx];
    const lineNum = idx + 1;
    for (const match of lineText.matchAll(pattern)) {
      const ruleId = match[1].trim();
      const reason = match[2].trim();
      if (!SUPPRESSIBLE_RULE_IDS.has(ruleId)) continue;
      if (reason.replace(/\s+/g, '').length < 4) continue;

      const addLine = (target) => {
        if (!suppressions.has(target)) suppressions.set(target, new Set());
        suppressions.get(target).add(ruleId);
      };
      addLine(lineNum);
      let next = idx + 1;
      while (next < lines.length && lines[next].trim() === '') {
        next += 1;
      }
      if (next < lines.length) {
        addLine(next + 1);
      }
    }
  }

  return suppressions;
}

function isSuppressed(suppressions, line, ruleId) {
  const set = suppressions.get(line);
  return set ? set.has(ruleId) : false;
}

const SYNC_TAURI_BLOCKING_PATTERNS = [
  { pattern: /\bStorageEngine\b/g, label: 'StorageEngine' },
  { pattern: /\bstorage\s*\./g, label: 'storage.*' },
  { pattern: /\.storage\s*\(\s*\)/g, label: '.storage()' },
  { pattern: /\b(?:std::)?fs::[a-zA-Z_][a-zA-Z0-9_]*/g, label: 'fs::*' },
  { pattern: /\b(?:std::fs::)?File::(?:open|create|options)\b/g, label: 'File::open/create' },
  { pattern: /\.(?:sync_all|sync_data)\s*\(/g, label: '.sync_all()' },
  { pattern: /\binspect_fot(?:_file)?\b/g, label: 'inspect_fot' },
  { pattern: /\bbuild_(?:offline_patch|synthetic)_fot\b/g, label: 'build_*_fot' },
  { pattern: /\bsolve_autoeq\b/g, label: 'solve_autoeq' },
  { pattern: /\bpref_store\b/g, label: 'pref_store' },
  { pattern: /\bset_visual_preferences\b/g, label: 'set_visual_preferences' },
  { pattern: /\bset_minimize_to_tray\b/g, label: 'set_minimize_to_tray' },
  { pattern: /\bautostart\b/g, label: 'autostart' },
  { pattern: /\blinux_udev\b/g, label: 'linux_udev' },
  { pattern: /\bkeyring\b/g, label: 'keyring' },
  { pattern: /\bCommand::new\b/g, label: 'Command::new' },
  { pattern: /\binspect_storage_health\b/g, label: 'inspect_storage_health' },
  { pattern: /\bpersist_current(?:_blocking)?\b/g, label: 'persist_current' },
  { pattern: /\breload_from_storage\b/g, label: 'reload_from_storage' },
  { pattern: /\bsync(?:_automation)?_config\b/g, label: 'sync_config' },
  { pattern: /\b(?:import|export)_apo_text\b/g, label: 'import/export_apo_text' },
  { pattern: /\bopen_community_web\b/g, label: 'open_community_web' },
  { pattern: /\b(?:export|import)_bundle_json\b/g, label: 'export/import_bundle_json' },
  {
    pattern: /\b(?:run_maintenance_now|get_maintenance_report)\b/g,
    label: 'storage maintenance',
  },
  {
    pattern:
      /\bai\s*\.\s*(?:status|save_config|upsert_profile|delete_profile|duplicate_profile|activate_profile|export_profiles|import_profiles)\b/g,
    label: 'ai.* blocking profile/keyring op',
  },
];

/**
 * 规则 1：扫描非 async `#[tauri::command]`，拦截其中调用的阻塞 I/O 或重计算原语。
 */
function auditBlockingSyncTauriCommands({ prodCode, relFile, lines, suppressions, record }) {
  const attrRe = /#\[tauri::command(?:\([^)]*\))?\]/g;

  for (const match of prodCode.matchAll(attrRe)) {
    const sigStart = skipRustAttributes(prodCode, match.index + match[0].length);
    const openBrace = prodCode.indexOf('{', sigStart);
    if (openBrace === -1) continue;

    const signature = prodCode.slice(sigStart, openBrace);
    const fnMatch = signature.match(/\bfn\s+([a-zA-Z_][a-zA-Z0-9_]*)\b/);
    if (!fnMatch) continue;
    if (/\basync\s+fn\b/.test(signature)) continue;

    const fnName = fnMatch[1];
    const closeBrace = findBalancedBrace(prodCode, openBrace);
    if (closeBrace === -1) continue;

    const body = prodCode.slice(openBrace + 1, closeBrace);
    const bodyBaseOffset = openBrace + 1;
    const reportedOnLine = new Set();

    for (const spec of SYNC_TAURI_BLOCKING_PATTERNS) {
      spec.pattern.lastIndex = 0;
      for (const hit of body.matchAll(spec.pattern)) {
        const absIdx = bodyBaseOffset + hit.index;
        const line = lineNumberAt(prodCode, absIdx);
        const dedupKey = `${line}:${spec.label}`;
        if (reportedOnLine.has(dedupKey)) continue;
        reportedOnLine.add(dedupKey);

        record({
          ruleId: 'no-blocking-sync-tauri-command',
          file: relFile,
          line,
          snippet: lineSnippet(lines, line),
          reason: `同步 \`#[tauri::command]\` 函数 \`${fnName}\` 调用了阻塞原语 \`${hit[0].trim()}\`（${spec.label}），会在主线程/WebView 派发线程上冻结 UI`,
          fixHint:
            '将该 `#[tauri::command]` 改为 `pub async fn`，并通过 `tokio::task::spawn_blocking(...)` 卸载磁盘/SQLite/Keyring/重计算逻辑。',
          suppressions,
        });
      }
    }
  }
}

const EXEMPT_DEDICATED_IO_LOCK_PATTERN =
  /\b(?:io_lock|pref_sync_write_lock|storage_conn|sqlite_conn)\s*\.\s*lock\s*\(/;

const BLOCKING_IO_UNDER_LOCK_PATTERNS = [
  { pattern: /\.(?:sync_all|sync_data)\s*\(/g, label: '.sync_all()' },
  {
    pattern:
      /\b(?:std::)?fs::(?:write|read|read_to_string|rename|remove_file|remove_dir|remove_dir_all|create_dir|create_dir_all|copy|metadata|read_dir|OpenOptions)\b/g,
    label: 'fs::* 磁盘读写',
  },
  { pattern: /\b(?:std::fs::)?File::(?:open|create|options)\b/g, label: 'File::open/create' },
  {
    pattern: /\b(?:keyring::[a-zA-Z0-9_:]+|restore_session_from_store)\b/g,
    label: 'OS Keyring 阻塞访问',
  },
  { pattern: /\bpref_store\s*\.\s*(?:save|load)\s*\(/g, label: 'pref_store.save/load' },
  { pattern: /\bsecret_store\s*\.\s*(?:save|load)\s*\(/g, label: 'secret_store.save/load' },
  { pattern: /\bCommand::new\b/g, label: 'Command::new 子进程' },
];

function escapeRegExp(str) {
  return str.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
}

function findEnclosingScopeEnd(code, startIdx) {
  let depth = 0;
  for (let i = startIdx; i < code.length; i += 1) {
    const ch = code[i];
    if (ch === '{') depth += 1;
    else if (ch === '}') {
      if (depth === 0) return i;
      depth -= 1;
    }
  }
  return code.length;
}

function findTopLevelDropOffset(scopeSlice, guardName) {
  if (!guardName || guardName.startsWith('_')) {
    // 仍支持显式 drop(_guard) 释放匿名下划线前缀守卫
    if (!guardName || guardName === '_') return -1;
  }
  const dropRe = new RegExp(`\\bdrop\\s*\\(\\s*${escapeRegExp(guardName)}\\s*\\)`, 'g');
  for (const m of scopeSlice.matchAll(dropRe)) {
    let depth = 0;
    for (let i = 0; i < m.index; i += 1) {
      if (scopeSlice[i] === '{') depth += 1;
      else if (scopeSlice[i] === '}') depth -= 1;
    }
    if (depth === 0) return m.index;
  }
  return -1;
}

/**
 * 规则 2：扫描 `std::sync::Mutex::lock()` 守卫活跃作用域，拦截持锁期间的同步阻塞 I/O。
 */
function auditLockAcrossBlockingIo({ prodCode, relFile, lines, suppressions, record }) {
  const lockScopes = [];

  // 1) let [mut] guard = ...lock()...;（跳过块表达式与在分号处立即释放临时守卫的 .clone()/.map*() 链路）
  const letLockRe =
    /\blet\s+(?:mut\s+)?([a-zA-Z_][a-zA-Z0-9_]*)\s*(?::[^=;{}]+)?=\s*([^;{}]*?\.lock(?:_cache)?\s*\(\s*\)([^;{}]*));/g;
  for (const m of prodCode.matchAll(letLockRe)) {
    const guardName = m[1];
    const rhs = m[2];
    const tailAfterLock = m[3] ?? '';
    if (/\.await\b/.test(rhs)) continue;
    if (EXEMPT_DEDICATED_IO_LOCK_PATTERN.test(rhs)) continue;
    // 若在分号前已通过 .clone() / .map*() / .is_ok*() 消费了临时 MutexGuard，则守卫在语句结束时即释放
    if (
      /\.(?:clone|to_owned|map|map_or|map_or_else|is_ok|is_ok_and|and_then)\s*\(/.test(
        tailAfterLock,
      )
    ) {
      if (!/\.map_err\s*\(/.test(tailAfterLock) || /\.clone\s*\(/.test(tailAfterLock)) {
        continue;
      }
    }

    const stmtEnd = m.index + m[0].length;
    const lockLine = lineNumberAt(prodCode, m.index);
    const scopeEnd = findEnclosingScopeEnd(prodCode, stmtEnd);
    lockScopes.push({ guardName, lockLine, scopeStart: stmtEnd, scopeEnd });
  }

  // 2) if let Ok([mut] guard) = ...lock() { ... }
  const ifLetLockRe =
    /\bif\s+let\s+Ok\s*\(\s*(?:mut\s+)?([a-zA-Z_][a-zA-Z0-9_]*)\s*\)\s*=\s*([^{;]*?\.lock(?:_cache)?\s*\(\s*\)[^;{]*)\{/g;
  for (const m of prodCode.matchAll(ifLetLockRe)) {
    const guardName = m[1];
    const rhs = m[2];
    if (/\.await\b/.test(rhs)) continue;
    if (EXEMPT_DEDICATED_IO_LOCK_PATTERN.test(rhs)) continue;

    const openBrace = m.index + m[0].length - 1;
    const closeBrace = findBalancedBrace(prodCode, openBrace);
    if (closeBrace === -1) continue;
    const lockLine = lineNumberAt(prodCode, m.index);
    lockScopes.push({ guardName, lockLine, scopeStart: openBrace + 1, scopeEnd: closeBrace });
  }

  const reportedKeys = new Set();

  for (const scope of lockScopes) {
    let activeSlice = prodCode.slice(scope.scopeStart, scope.scopeEnd);
    const dropOffset = findTopLevelDropOffset(activeSlice, scope.guardName);
    if (dropOffset !== -1) {
      activeSlice = activeSlice.slice(0, dropOffset);
    }

    for (const spec of BLOCKING_IO_UNDER_LOCK_PATTERNS) {
      spec.pattern.lastIndex = 0;
      for (const hit of activeSlice.matchAll(spec.pattern)) {
        const absIdx = scope.scopeStart + hit.index;
        const line = lineNumberAt(prodCode, absIdx);
        const dedupKey = `${line}:${spec.label}`;
        if (reportedKeys.has(dedupKey)) continue;
        reportedKeys.add(dedupKey);

        record({
          ruleId: 'no-lock-across-blocking-io',
          file: relFile,
          line,
          snippet: lineSnippet(lines, line),
          reason: `在第 ${scope.lockLine} 行获取同步锁守卫 \`${scope.guardName}\` 后尚未释放即执行阻塞 I/O \`${hit[0].trim()}\`（${spec.label}），会阻塞同进程所有读快照与热路径操作`,
          fixHint:
            '缩小 `{ ... }` 锁作用域或在阻塞 I/O 前显式 `drop(guard)`，将落盘/Keyring 操作移至锁外并通过 `tokio::task::spawn_blocking` 执行。',
          suppressions,
        });
      }
    }
  }
}

/**
 * 规则 3 & 4：扫描液态玻璃 Clear 直透与无 conditional guard 的 `set_theme(Some(...))`。
 */
function auditRustGlassAndTheme({ prodCode, relFile, lines, suppressions, record }) {
  const isGlassFile =
    relFile.endsWith('liquid_glass.rs') ||
    relFile.includes('/liquid_glass/') ||
    relFile.includes('mm3a-macos-glass/');
  const isTauriSrc = relFile.startsWith('apps/studio/src-tauri/src/');
  const prodLines = prodCode.split('\n');

  if (isGlassFile) {
    const isVendorBridge = relFile.includes('mm3a-macos-glass/');
    for (let i = 0; i < prodLines.length; i += 1) {
      const lineText = prodLines[i];
      const lineNum = i + 1;
      const violation = !isVendorBridge
        ? /\b(?:ResolvedGlassStyle|NativeGlassStyle)::Clear\b|\bNSGlassEffectViewStyleClear\b/.test(
            lineText,
          )
        : /=>\s*(?:NativeGlassStyle|Self)::Clear\b/.test(lineText) ||
          /\bstyle\s*:\s*NativeGlassStyle::Clear\b/.test(lineText) ||
          /\bsetStyle\s*:\s*1\b/.test(lineText) ||
          /\bNSGlassEffectViewStyleClear\b/.test(lineText) ||
          /\bconfig\.style\.as_raw\(\)/.test(lineText);

      if (violation) {
        record({
          ruleId: 'no-whole-window-clear-glass',
          file: relFile,
          line: lineNum,
          snippet: lineSnippet(lines, lineNum),
          reason: !isVendorBridge
            ? '整窗映射使用了 `Clear` 透字玻璃风格，会导致 macOS 26/27 背后终端文字锐利直透干扰阅读'
            : 'macOS 原生玻璃桥接层允许将 `Clear (1)` 透传给 `NSGlassEffectView`，会导致整窗背后文字直透',
          fixHint: !isVendorBridge
            ? '主窗与托盘浮窗全档位一律使用 `ResolvedGlassStyle::Regular` / `NativeGlassStyle::Regular` + 双层 `NSVisualEffectView` 基底。'
            : '在 `apply_ns_glass_effect` 中强制将 `NativeGlassStyle::Regular | NativeGlassStyle::Clear` 收敛为 `NativeGlassStyle::Regular` (0)。',
          suppressions,
        });
      }
    }
  }

  if (isTauriSrc) {
    const setThemeRe = /\.set_theme\s*\(\s*Some\s*\(/g;
    for (const match of prodCode.matchAll(setThemeRe)) {
      const lineNum = lineNumberAt(prodCode, match.index);
      const prefix = prodCode.slice(0, match.index);
      const fnMatches = [...prefix.matchAll(/\bfn\s+[a-zA-Z_][a-zA-Z0-9_]*/g)];
      const fnStartIdx = fnMatches.length > 0 ? fnMatches[fnMatches.length - 1].index : 0;
      const fnBodyBeforeCall = prefix.slice(fnStartIdx);
      if (!/\b(?:if|match)\b[^{;]*\bfollow_system\b/.test(fnBodyBeforeCall)) {
        record({
          ruleId: 'no-unconditional-set-theme-override',
          file: relFile,
          line: lineNum,
          snippet: lineSnippet(lines, lineNum),
          reason:
            '未检查 `follow_system` 即直接调用 `set_theme(Some(...))`，会强钉 macOS `NSWindow.appearance` 导致「跟随系统主题」锁死',
          fixHint:
            '经 `resolve_window_tauri_theme(follow_system, &color_scheme)` 计算 `Option<tauri::Theme>` 后调用 `window.set_theme(window_theme)`（跟随系统时传 `None`）。',
          suppressions,
        });
      }
    }
  }
}

/**
 * 规则 5（反膨胀棘轮）：统计全仓 `#[allow(...clippy::too_many_lines...)]` 与 `#![allow(...)]` 豁免总数。
 */
export function auditClippyTooManyLinesRatchet({
  absRoot,
  maxAllows = MAX_CLIPPY_TOO_MANY_LINES_ALLOWS,
  record,
}) {
  const candidates = [
    ...collectRustFiles(resolve(absRoot, 'crates'), { includeTests: true }),
    ...collectRustFiles(resolve(absRoot, 'apps', 'studio', 'src-tauri'), { includeTests: true }),
  ];

  const attrRe = /#!?\[(?:allow|expect)\(([^)]*)\)\]/g;
  const perFile = [];
  let total = 0;

  for (const fullPath of candidates) {
    const raw = readFileSync(fullPath, 'utf8');
    if (!raw.includes('too_many_lines')) continue;
    const codeOnly = stripRustCommentsAndLiterals(raw, { stripLiterals: true });
    let fileCount = 0;
    let firstLine = 1;
    for (const match of codeOnly.matchAll(attrRe)) {
      if (/\bclippy::too_many_lines\b/.test(match[1])) {
        if (fileCount === 0) firstLine = lineNumberAt(codeOnly, match.index);
        fileCount += 1;
      }
    }
    if (fileCount > 0) {
      total += fileCount;
      perFile.push({
        file: toPosix(relative(absRoot, fullPath)),
        count: fileCount,
        line: firstLine,
      });
    }
  }

  if (total > maxAllows) {
    perFile.sort((a, b) => b.count - a.count || a.file.localeCompare(b.file));
    const topHint = perFile
      .slice(0, 5)
      .map((entry) => `${entry.file}(${entry.count})`)
      .join(', ');
    record({
      ruleId: 'clippy-too-many-lines-ratchet',
      file: perFile[0]?.file ?? 'Cargo.toml',
      line: perFile[0]?.line ?? 1,
      snippet: `clippy::too_many_lines allows: ${total} / max ${maxAllows}`,
      reason: `全仓 Rust \`clippy::too_many_lines\` 豁免总数升至 ${total}，超过棘轮上限 ${maxAllows}（新增 ${total - maxAllows} 处）；Top 文件：${topHint}`,
      fixHint:
        '禁止继续新增 `#[allow(clippy::too_many_lines)]`，请拆分超长函数或子模块；拆分后同步调低 `MAX_CLIPPY_TOO_MANY_LINES_ALLOWS`。',
      suppressions: new Map(),
    });
  }

  return { total, maxAllows, scanned: candidates.length, perFile };
}

function countSourceLines(raw) {
  if (raw.length === 0) return 0;
  return raw.replace(/\r?\n$/, '').split('\n').length;
}

function collectWorkspaceProdRustFiles(absRoot) {
  const results = [];
  const cratesDir = resolve(absRoot, 'crates');
  if (existsSync(cratesDir) && statSync(cratesDir).isDirectory()) {
    for (const entry of readdirSync(cratesDir, { withFileTypes: true })) {
      if (!entry.isDirectory()) continue;
      results.push(...collectRustFiles(resolve(cratesDir, entry.name, 'src')));
    }
  }
  results.push(...collectRustFiles(resolve(absRoot, 'apps', 'studio', 'src-tauri', 'src')));
  return results.sort();
}

function stripTomlComments(raw) {
  return raw
    .split('\n')
    .map((line) => {
      let inDouble = false;
      let inSingle = false;
      for (let i = 0; i < line.length; i += 1) {
        const ch = line[i];
        if (ch === '\\' && inDouble) {
          i += 1;
          continue;
        }
        if (ch === '"' && !inSingle) inDouble = !inDouble;
        else if (ch === "'" && !inDouble) inSingle = !inSingle;
        else if (ch === '#' && !inDouble && !inSingle) {
          return line.slice(0, i);
        }
      }
      return line;
    })
    .join('\n');
}

function findTomlSection(stripped, sectionName) {
  const headerRe = new RegExp(`^\\s*\\[${escapeRegExp(sectionName)}\\]\\s*$`, 'm');
  const match = headerRe.exec(stripped);
  if (!match) return null;
  const bodyStart = match.index + match[0].length;
  const nextHeaderMatch = /^\s*\[/m.exec(stripped.slice(bodyStart));
  const bodyEnd = nextHeaderMatch ? bodyStart + nextHeaderMatch.index : stripped.length;
  return {
    text: stripped.slice(bodyStart, bodyEnd),
    startLine: lineNumberAt(stripped, bodyStart),
  };
}

function parseTomlFeaturesGraph(stripped) {
  const features = findTomlSection(stripped, 'features');
  if (!features) return null;
  const map = new Map();
  const entryRe = /^\s*([A-Za-z0-9_-]+)\s*=\s*\[([\s\S]*?)\]/gm;
  for (const match of features.text.matchAll(entryRe)) {
    const name = match[1];
    const items = [...match[2].matchAll(/["']([^"']+)["']/g)].map((m) => m[1]);
    const line = features.startLine + lineNumberAt(features.text, match.index) - 1;
    map.set(name, { items, line });
  }
  return map;
}

function resolveTransitiveFeatures(featuresMap, rootName) {
  const resolved = new Set();
  if (!featuresMap?.has(rootName)) return resolved;
  const queue = [rootName];
  const visited = new Set([rootName]);
  while (queue.length > 0) {
    const current = queue.shift();
    const entry = featuresMap.get(current);
    if (!entry) continue;
    for (const token of entry.items) {
      resolved.add(token);
      if (featuresMap.has(token) && !visited.has(token)) {
        visited.add(token);
        queue.push(token);
      }
    }
  }
  return resolved;
}

function parseTomlDefaultFeatures(stripped) {
  const graph = parseTomlFeaturesGraph(stripped);
  if (!graph?.has('default')) return null;
  const def = graph.get('default');
  return {
    items: def.items,
    transitiveItems: [...resolveTransitiveFeatures(graph, 'default')],
    line: def.line,
  };
}

/**
 * 规则 6（反膨胀棘轮）：生产 `.rs` 单文件硬上限 800 L，存量超限文件受显式递减白名单约束。
 */
export function auditRustFileLineLimit({
  absRoot,
  prodRustFiles,
  maxLines = MAX_RUST_FILE_LINES,
  ratchetLimits = RUST_FILE_LINE_RATCHET_LIMITS,
  record,
}) {
  let overLimitCount = 0;
  for (const fullPath of prodRustFiles) {
    const relFile = toPosix(relative(absRoot, fullPath));
    const raw = readFileSync(fullPath, 'utf8');
    const lineCount = countSourceLines(raw);
    const ratchetLimit = ratchetLimits.get(relFile);
    if (lineCount > maxLines) overLimitCount += 1;

    if (ratchetLimit !== undefined) {
      if (lineCount > ratchetLimit) {
        record({
          ruleId: 'rust-file-line-limit',
          file: relFile,
          line: lineCount,
          snippet: `${lineCount} lines / ratchet max ${ratchetLimit} lines (hard limit ${maxLines})`,
          reason: `存量超限文件 \`${relFile}\` 增至 ${lineCount} 行，超出只减不增棘轮上限 ${ratchetLimit} 行`,
          fixHint:
            '请先拆分子模块减负，再追加功能；拆分后同步调低或移除 `RUST_FILE_LINE_RATCHET_LIMITS`。',
          suppressions: new Map(),
        });
      }
    } else if (lineCount > maxLines) {
      record({
        ruleId: 'rust-file-line-limit',
        file: relFile,
        line: lineCount,
        snippet: `${lineCount} lines / max ${maxLines} lines`,
        reason: `生产 Rust 文件 \`${relFile}\` 共 ${lineCount} 行，超出单文件硬红线 ${maxLines} 行`,
        fixHint: '按职责拆分为多个 < 600 L 子模块，确保任何 Agent 单次 read_file 完整阅读。',
        suppressions: new Map(),
      });
    }
  }
  return { scanned: prodRustFiles.length, overLimitCount };
}

/**
 * 规则 7：扫描生产 `.rs` 文件中的 `block_on(` 调用，严防同步阻塞运行时回流。
 */
export function auditProdBlockOn({
  absRoot,
  prodRustFiles,
  allowlist = PROD_BLOCK_ON_ALLOWLIST,
  record,
}) {
  let totalHits = 0;
  for (const fullPath of prodRustFiles) {
    const relFile = toPosix(relative(absRoot, fullPath));
    const raw = readFileSync(fullPath, 'utf8');
    if (!raw.includes('block_on')) continue;

    const lines = raw.split('\n');
    const suppressions = parseRustSuppressions(raw);
    const codeOnly = stripRustCommentsAndLiterals(raw, { stripLiterals: true });
    const prodCode = stripRustTestItems(codeOnly);
    const matches = [];

    for (const match of prodCode.matchAll(/\bblock_on\s*\(/g)) {
      const before = prodCode.slice(Math.max(0, match.index - 16), match.index);
      if (/\bfn\s+$/.test(before)) continue;
      matches.push(match);
    }

    const allowedCount = allowlist.get(relFile) ?? 0;
    totalHits += matches.length;
    if (matches.length <= allowedCount) continue;

    for (const match of matches) {
      const line = lineNumberAt(prodCode, match.index);
      record({
        ruleId: 'no-prod-block-on',
        file: relFile,
        line,
        snippet: lineSnippet(lines, line),
        reason: `生产 Rust 代码检测到 \`block_on(\` 调用（允许 ${allowedCount} 处，实测 ${matches.length} 处），易在异步运行时内引发死锁或阻塞`,
        fixHint:
          '将调用链改为 `async fn` 并使用 `.await`；确属同步边界桥接时须经评审登记至 `PROD_BLOCK_ON_ALLOWLIST`。',
        suppressions,
      });
    }
  }
  return { scanned: prodRustFiles.length, totalHits };
}

const BANNED_DUAL_TLS_RE = /\b(?:rustls-tls(?:-[a-z0-9_-]+)?|native-tls|openssl-sys)\b/g;

function auditBannedDualTls({ stripped, relFile, lines, record }) {
  for (const match of stripped.matchAll(BANNED_DUAL_TLS_RE)) {
    const line = lineNumberAt(stripped, match.index);
    record({
      ruleId: 'cargo-feature-isolation',
      file: relFile,
      line,
      snippet: lineSnippet(lines, line),
      reason: `\`${relFile}\` 启用了禁止的双 TLS 特性或依赖 \`${match[0]}\`，易引入多套 TLS 密码库并增大体积`,
      fixHint:
        '移除 `rustls-tls*` / `native-tls` / `openssl-sys`，统一复用工作区既定 `rustls`（aws-lc-rs）配置。',
      suppressions: new Map(),
    });
  }
}

/**
 * 规则 8：解析校验 Cargo Feature 隔离（禁双 TLS、`clap` 保持可选、核心库 `default` 传递禁含 `schemars`/`mock`/`clap`）。
 */
export function auditCargoFeatureIsolation({ absRoot, record }) {
  let scanned = 0;

  const tauriCargoPath = resolve(absRoot, 'apps', 'studio', 'src-tauri', 'Cargo.toml');
  if (existsSync(tauriCargoPath)) {
    scanned += 1;
    const relFile = toPosix(relative(absRoot, tauriCargoPath));
    const raw = readFileSync(tauriCargoPath, 'utf8');
    const lines = raw.split('\n');
    const stripped = stripTomlComments(raw);
    auditBannedDualTls({ stripped, relFile, lines, record });

    // 确保桌面端依赖 mm3a-daemon 时显式关闭 default-features，防止 bin/clap 泄漏
    const depsSection = findTomlSection(stripped, 'dependencies');
    const daemonDepMatch = depsSection
      ? /^\s*mm3a-daemon\s*=\s*(.+)$/m.exec(depsSection.text)
      : null;
    if (daemonDepMatch && !/\bdefault-features\s*=\s*false\b/.test(daemonDepMatch[1])) {
      const line = depsSection.startLine + lineNumberAt(depsSection.text, daemonDepMatch.index) - 1;
      record({
        ruleId: 'cargo-feature-isolation',
        file: relFile,
        line,
        snippet: lineSnippet(lines, line),
        reason:
          '`src-tauri` 依赖 `mm3a-daemon` 时未设置 `default-features = false`，会传递拉入 `bin`/`clap`',
        fixHint:
          '改为 `mm3a-daemon = { workspace = true, default-features = false, features = [...] }`。',
        suppressions: new Map(),
      });
    }
  }

  const daemonCargoPath = resolve(absRoot, 'crates', 'mm3a-daemon', 'Cargo.toml');
  if (existsSync(daemonCargoPath)) {
    scanned += 1;
    const relFile = toPosix(relative(absRoot, daemonCargoPath));
    const raw = readFileSync(daemonCargoPath, 'utf8');
    const lines = raw.split('\n');
    const stripped = stripTomlComments(raw);
    auditBannedDualTls({ stripped, relFile, lines, record });

    const defaultFeatures = parseTomlDefaultFeatures(stripped);
    if (defaultFeatures?.items.some((item) => item === 'clap' || item === 'dep:clap')) {
      record({
        ruleId: 'cargo-feature-isolation',
        file: relFile,
        line: defaultFeatures.line,
        snippet: lineSnippet(lines, defaultFeatures.line),
        reason:
          '`mm3a-daemon` 的 `[features].default` 直接包含了 `clap`，会导致作为库依赖时泄漏 CLI 参数解析器',
        fixHint: '将 `clap` 保持在 `bin = ["dep:clap"]` 特性门控下，不要直接写入 `default`。',
        suppressions: new Map(),
      });
    }
    if (
      defaultFeatures?.transitiveItems.some(
        (item) => item === 'mock' || item.endsWith('/mock') || /\bschemars\b/.test(item),
      )
    ) {
      record({
        ruleId: 'cargo-feature-isolation',
        file: relFile,
        line: defaultFeatures.line,
        snippet: lineSnippet(lines, defaultFeatures.line),
        reason: '`mm3a-daemon` 的 `[features].default` 传递包含了 `mock` 或 `schemars`',
        fixHint: '将 `mock` / `schemars` 从默认特性链移除，仅保留显式特性门控。',
        suppressions: new Map(),
      });
    }

    const depsSection = findTomlSection(stripped, 'dependencies');
    const clapLineMatch = depsSection ? /^\s*clap\s*=\s*(.+)$/m.exec(depsSection.text) : null;
    const clapSubSection = findTomlSection(stripped, 'dependencies.clap');

    if (clapLineMatch) {
      const line = depsSection.startLine + lineNumberAt(depsSection.text, clapLineMatch.index) - 1;
      if (!/\boptional\s*=\s*true\b/.test(clapLineMatch[1])) {
        record({
          ruleId: 'cargo-feature-isolation',
          file: relFile,
          line,
          snippet: lineSnippet(lines, line),
          reason: '`mm3a-daemon` 的 `clap` 依赖缺少 `optional = true`，会强制污染所有库级消费方',
          fixHint:
            '改为 `clap = { workspace = true, optional = true }` 并经 `bin = ["dep:clap"]` 门控。',
          suppressions: new Map(),
        });
      }
    } else if (clapSubSection) {
      if (!/^\s*optional\s*=\s*true\s*$/m.test(clapSubSection.text)) {
        record({
          ruleId: 'cargo-feature-isolation',
          file: relFile,
          line: clapSubSection.startLine,
          snippet: lineSnippet(lines, clapSubSection.startLine),
          reason: '`mm3a-daemon` 的 `[dependencies.clap]` 缺少 `optional = true`',
          fixHint:
            '在 `[dependencies.clap]` 中设置 `optional = true` 并经 `bin = ["dep:clap"]` 门控。',
          suppressions: new Map(),
        });
      }
    }
  }

  for (const crateName of CORE_LIBRARY_CRATES_NO_DEFAULT_SCHEMARS) {
    const cargoPath = resolve(absRoot, 'crates', crateName, 'Cargo.toml');
    if (!existsSync(cargoPath)) continue;
    scanned += 1;
    const relFile = toPosix(relative(absRoot, cargoPath));
    const raw = readFileSync(cargoPath, 'utf8');
    const lines = raw.split('\n');
    const stripped = stripTomlComments(raw);
    auditBannedDualTls({ stripped, relFile, lines, record });

    const defaultFeatures = parseTomlDefaultFeatures(stripped);
    const transitive = defaultFeatures?.transitiveItems ?? [];
    if (transitive.some((item) => /\bschemars\b/.test(item))) {
      record({
        ruleId: 'cargo-feature-isolation',
        file: relFile,
        line: defaultFeatures.line,
        snippet: lineSnippet(lines, defaultFeatures.line),
        reason: `核心库 \`${crateName}\` 的 \`[features].default\` 传递泄漏了 \`schemars\``,
        fixHint:
          '将 `schemars` 从 `default` 特性链移除，仅保留独立的 `schemars = ["dep:schemars", ...]` 特性。',
        suppressions: new Map(),
      });
    }
    if (transitive.some((item) => item === 'mock' || item.endsWith('/mock'))) {
      record({
        ruleId: 'cargo-feature-isolation',
        file: relFile,
        line: defaultFeatures.line,
        snippet: lineSnippet(lines, defaultFeatures.line),
        reason: `核心库 \`${crateName}\` 的 \`[features].default\` 传递泄漏了 \`mock\``,
        fixHint: '将 `mock` 从 `default` 特性链移除，仅在测试或显式 `mock` 特性下启用。',
        suppressions: new Map(),
      });
    }
    if (transitive.some((item) => item === 'clap' || item === 'dep:clap')) {
      record({
        ruleId: 'cargo-feature-isolation',
        file: relFile,
        line: defaultFeatures.line,
        snippet: lineSnippet(lines, defaultFeatures.line),
        reason: `核心库 \`${crateName}\` 的 \`[features].default\` 传递泄漏了 \`clap\``,
        fixHint: '核心库禁止在默认特性链中包含 `clap`。',
        suppressions: new Map(),
      });
    }
  }

  return { scanned };
}

/**
 * 执行 Tauri Rust 后端静态架构审计。
 */
export function runRustArchitectureAudit({
  rootDir = DEFAULT_ROOT_DIR,
  ruleFilter = null,
  maxTooManyLinesAllows = MAX_CLIPPY_TOO_MANY_LINES_ALLOWS,
  maxRustFileLines = MAX_RUST_FILE_LINES,
  rustFileLineRatchetLimits = RUST_FILE_LINE_RATCHET_LIMITS,
  prodBlockOnAllowlist = PROD_BLOCK_ON_ALLOWLIST,
} = {}) {
  const start = performance.now();
  const absRoot = resolve(rootDir);
  const tauriSrcDir = resolve(absRoot, 'apps', 'studio', 'src-tauri', 'src');
  const glassVendorDir = resolve(
    absRoot,
    'apps',
    'studio',
    'src-tauri',
    'vendor',
    'mm3a-macos-glass',
    'src',
  );
  const rustFiles = [...collectRustFiles(tauriSrcDir), ...collectRustFiles(glassVendorDir)];
  const prodRustFiles = collectWorkspaceProdRustFiles(absRoot);

  const violations = [];
  let suppressedCount = 0;

  const record = ({ ruleId, file, line, snippet, reason, fixHint, suppressions }) => {
    if (ruleFilter && !ruleFilter.has(ruleId)) return;
    if (isSuppressed(suppressions, line, ruleId)) {
      suppressedCount += 1;
      return;
    }
    const def = RUST_RULE_DEFINITIONS.find((r) => r.id === ruleId);
    violations.push({
      ruleId,
      severity: def?.severity ?? 'error',
      file,
      line,
      snippet,
      reason,
      fixHint,
    });
  };

  for (const fullPath of rustFiles) {
    const relFile = toPosix(relative(absRoot, fullPath));
    const raw = readFileSync(fullPath, 'utf8');
    const lines = raw.split('\n');
    const suppressions = parseRustSuppressions(raw);
    const codeOnly = stripRustCommentsAndLiterals(raw, { stripLiterals: true });
    const prodCode = stripRustTestItems(codeOnly);

    if (relFile.startsWith('apps/studio/src-tauri/src/')) {
      auditBlockingSyncTauriCommands({ prodCode, relFile, lines, suppressions, record });
      auditLockAcrossBlockingIo({ prodCode, relFile, lines, suppressions, record });
    }
    auditRustGlassAndTheme({ prodCode, relFile, lines, suppressions, record });
  }

  const ratchet = auditClippyTooManyLinesRatchet({
    absRoot,
    maxAllows: maxTooManyLinesAllows,
    record,
  });
  const fileLineAudit = auditRustFileLineLimit({
    absRoot,
    prodRustFiles,
    maxLines: maxRustFileLines,
    ratchetLimits: rustFileLineRatchetLimits,
    record,
  });
  const blockOnAudit = auditProdBlockOn({
    absRoot,
    prodRustFiles,
    allowlist: prodBlockOnAllowlist,
    record,
  });
  const cargoAudit = auditCargoFeatureIsolation({ absRoot, record });

  violations.sort((a, b) => {
    if (a.severity !== b.severity) return a.severity === 'error' ? -1 : 1;
    if (a.file !== b.file) return a.file.localeCompare(b.file);
    if (a.line !== b.line) return a.line - b.line;
    return a.ruleId.localeCompare(b.ruleId);
  });

  const errorCount = violations.filter((v) => v.severity === 'error').length;
  const warningCount = violations.filter((v) => v.severity === 'warning').length;
  const durationMs = Math.round((performance.now() - start) * 100) / 100;

  return {
    ok: errorCount === 0,
    rootDir: toPosix(absRoot),
    scannedFiles: {
      rust: rustFiles.length,
      workspaceProdRust: prodRustFiles.length,
      ratchetRust: ratchet.scanned,
      cargoManifests: cargoAudit.scanned,
      total: rustFiles.length,
    },
    durationMs,
    rules: RUST_RULE_DEFINITIONS,
    summary: {
      errors: errorCount,
      warnings: warningCount,
      suppressed: suppressedCount,
      clippyTooManyLinesAllows: ratchet.total,
      clippyTooManyLinesLimit: ratchet.maxAllows,
      rustFilesOverLimit: fileLineAudit.overLimitCount,
      prodBlockOnCount: blockOnAudit.totalHits,
    },
    violations,
  };
}

function parseCliArgs(argv) {
  let json = false;
  let rootDir = DEFAULT_ROOT_DIR;
  let failOnError = true;
  let failOnWarning = false;
  const selectedRules = [];

  for (let i = 0; i < argv.length; i += 1) {
    const arg = argv[i];
    if (arg === '--json') {
      json = true;
    } else if (arg === '--fail-on-error') {
      failOnError = true;
    } else if (arg === '--no-fail-on-error') {
      failOnError = false;
    } else if (arg === '--fail-on-warning') {
      failOnWarning = true;
    } else if (arg === '--root') {
      const value = argv[i + 1];
      if (!value) throw new Error('--root 缺少目录路径参数');
      rootDir = resolve(process.cwd(), value);
      i += 1;
    } else if (arg.startsWith('--root=')) {
      const value = arg.slice('--root='.length);
      if (!value) throw new Error('--root 缺少目录路径参数');
      rootDir = resolve(process.cwd(), value);
    } else if (arg === '--rule') {
      const value = argv[i + 1];
      if (!value) throw new Error('--rule 缺少规则 ID');
      selectedRules.push(
        ...value
          .split(',')
          .map((s) => s.trim())
          .filter(Boolean),
      );
      i += 1;
    } else if (arg.startsWith('--rule=')) {
      selectedRules.push(
        ...arg
          .slice('--rule='.length)
          .split(',')
          .map((s) => s.trim())
          .filter(Boolean),
      );
    } else {
      throw new Error(`未知参数：${arg}`);
    }
  }

  for (const id of selectedRules) {
    if (!KNOWN_RULE_IDS.has(id)) {
      throw new Error(`未知规则 ID：${id}（可选：${[...KNOWN_RULE_IDS].join(', ')}）`);
    }
  }

  return {
    json,
    rootDir,
    failOnError,
    failOnWarning,
    ruleFilter: selectedRules.length > 0 ? new Set(selectedRules) : null,
  };
}

function printHumanReport(report) {
  const {
    errors,
    warnings,
    suppressed,
    clippyTooManyLinesAllows,
    clippyTooManyLinesLimit,
    rustFilesOverLimit,
    prodBlockOnCount,
  } = report.summary;
  const stats = `扫描 Rust ${report.scannedFiles.workspaceProdRust} 个生产文件 / Cargo ${report.scannedFiles.cargoManifests} 份，too_many_lines 豁免 ${clippyTooManyLinesAllows}/${clippyTooManyLinesLimit}，超 800 L 白名单 ${rustFilesOverLimit} 个，block_on ${prodBlockOnCount} 处，耗时 ${report.durationMs.toFixed(1)}ms`;

  if (errors === 0 && warnings === 0) {
    const supNote = suppressed > 0 ? `，白名单放行 ${suppressed} 处` : '';
    console.log(`✓ Rust 架构守门员校验通过（0 违规，0 警告${supNote}；${stats}）`);
    return;
  }

  const headerIcon = errors > 0 ? '✗' : '!';
  const out = errors > 0 ? console.error : console.log;
  out(`${headerIcon} Rust 架构守门员发现 ${errors} 项错误、${warnings} 项警告（${stats}）：`);

  for (const v of report.violations) {
    const tag = v.severity === 'error' ? 'ERROR' : 'WARN ';
    out(`\n  [${tag}] ${v.ruleId}  ${v.file}:${v.line}`);
    if (v.snippet) {
      out(`    代码: ${v.snippet}`);
    }
    out(`    原因: ${v.reason}`);
    out(`    修复: ${v.fixHint}`);
  }
}

function main() {
  let options;
  try {
    options = parseCliArgs(process.argv.slice(2));
  } catch (err) {
    console.error(err instanceof Error ? err.message : String(err));
    process.exit(2);
  }

  const report = runRustArchitectureAudit({
    rootDir: options.rootDir,
    ruleFilter: options.ruleFilter,
  });

  if (options.json) {
    console.log(JSON.stringify(report, null, 2));
  } else {
    printHumanReport(report);
  }

  const shouldFail =
    (options.failOnError && report.summary.errors > 0) ||
    (options.failOnWarning && report.summary.warnings > 0);

  process.exit(shouldFail ? 1 : 0);
}

const isEntrypoint =
  process.argv[1] && resolve(process.argv[1]) === resolve(fileURLToPath(import.meta.url));
if (isEntrypoint) {
  main();
}
