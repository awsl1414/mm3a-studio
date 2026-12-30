#!/usr/bin/env node
/**
 * MM3A Studio Rust 后端 Async-First 与锁粒度静态架构守门员（零依赖静态分析器）。
 *
 * 覆盖 Tauri 2 Rust 后端两条高危阻塞红线：
 *   1. no-blocking-sync-tauri-command (error) 禁止非 async #[tauri::command] 调用阻塞 I/O 或重计算
 *   2. no-lock-across-blocking-io     (error) 禁止持有 std::sync::MutexGuard 跨越磁盘/Keyring 阻塞 I/O
 *
 * 显式白名单注释协议（必须给出明确规则 ID 与括号内非空理由，仅作用于同行或下一行）：
 *   Rust: // arch-guard-ignore: <ruleId> (<reason>) 或 /* arch-guard-ignore: <ruleId> (<reason>) *\/
 */

import { existsSync, readdirSync, readFileSync, statSync } from 'node:fs';
import { extname, join, relative, resolve, sep } from 'node:path';
import { performance } from 'node:perf_hooks';
import process from 'node:process';
import { fileURLToPath } from 'node:url';

const __filename = fileURLToPath(import.meta.url);
const __dirname = resolve(__filename, '..');
const DEFAULT_ROOT_DIR = resolve(__dirname, '..');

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
];

const KNOWN_RULE_IDS = new Set(RUST_RULE_DEFINITIONS.map((r) => r.id));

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

function collectRustFiles(dir) {
  if (!existsSync(dir) || !statSync(dir).isDirectory()) return [];
  const results = [];
  const stack = [dir];
  const ignoreDirs = new Set(['target', 'node_modules', 'tests']);
  while (stack.length > 0) {
    const current = stack.pop();
    for (const entry of readdirSync(current, { withFileTypes: true })) {
      if (entry.isDirectory()) {
        if (!ignoreDirs.has(entry.name)) {
          stack.push(join(current, entry.name));
        }
      } else if (entry.isFile() && extname(entry.name).toLowerCase() === '.rs') {
        if (
          entry.name === 'tests.rs' ||
          entry.name.endsWith('_test.rs') ||
          entry.name.endsWith('_tests.rs')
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
      if (!KNOWN_RULE_IDS.has(ruleId)) continue;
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

/**
 * 行号保持的 Rust 词法清理器：剥离行注释与嵌套块注释；
 * 当 `stripLiterals` 为 true 时同步抹除原始字符串、普通字符串与字符字面量（保留生命周期 `'a`）。
 */
export function stripRustCommentsAndLiterals(src, { stripLiterals = true } = {}) {
  const out = [];
  const n = src.length;
  let i = 0;

  const pushBlank = (ch) => {
    out.push(ch === '\n' ? '\n' : ' ');
  };

  while (i < n) {
    const ch = src[i];
    const next = src[i + 1];

    // 行注释
    if (ch === '/' && next === '/') {
      while (i < n && src[i] !== '\n') {
        out.push(' ');
        i += 1;
      }
      continue;
    }

    // 嵌套块注释
    if (ch === '/' && next === '*') {
      let depth = 1;
      out.push(' ', ' ');
      i += 2;
      while (i < n && depth > 0) {
        if (src[i] === '/' && src[i + 1] === '*') {
          depth += 1;
          out.push(' ', ' ');
          i += 2;
        } else if (src[i] === '*' && src[i + 1] === '/') {
          depth -= 1;
          out.push(' ', ' ');
          i += 2;
        } else {
          pushBlank(src[i]);
          i += 1;
        }
      }
      continue;
    }

    // 原始字符串 r#"..."# / br#"..."# / c"..." / cr#"..."#
    if (
      (ch === 'r' || ch === 'b' || ch === 'c') &&
      (next === '"' || next === '#' || next === 'r')
    ) {
      const rawMatch = src.slice(i).match(/^(?:[bc]?r|b|c)(#*)"/);
      if (rawMatch) {
        const prefixLen = rawMatch[0].length;
        const closing = `"${rawMatch[1]}`;
        for (let k = 0; k < prefixLen; k += 1) {
          if (stripLiterals) pushBlank(src[i + k]);
          else out.push(src[i + k]);
        }
        i += prefixLen;
        while (i < n) {
          if (src.startsWith(closing, i)) {
            for (let k = 0; k < closing.length; k += 1) {
              if (stripLiterals) pushBlank(src[i + k]);
              else out.push(src[i + k]);
            }
            i += closing.length;
            break;
          }
          if (stripLiterals) pushBlank(src[i]);
          else out.push(src[i]);
          i += 1;
        }
        continue;
      }
    }

    // 普通字符串
    if (ch === '"') {
      if (stripLiterals) out.push(' ');
      else out.push(ch);
      i += 1;
      while (i < n) {
        const c = src[i];
        if (c === '\\' && i + 1 < n) {
          if (stripLiterals) {
            pushBlank(c);
            pushBlank(src[i + 1]);
          } else {
            out.push(c, src[i + 1]);
          }
          i += 2;
          continue;
        }
        if (stripLiterals) pushBlank(c);
        else out.push(c);
        i += 1;
        if (c === '"') break;
      }
      continue;
    }

    // 字符字面量（如 '{', '}', '"', '\\', '\x7f', '\u{1F600}'），跳过生命周期 'a / 'static
    if (ch === "'") {
      if (next === '\\') {
        const endQuote = src.indexOf("'", i + 2);
        if (endQuote !== -1 && endQuote - i <= 12 && !src.slice(i, endQuote).includes('\n')) {
          for (let k = i; k <= endQuote; k += 1) {
            if (stripLiterals) pushBlank(src[k]);
            else out.push(src[k]);
          }
          i = endQuote + 1;
          continue;
        }
      } else if (next && next !== '\n' && next !== "'" && src[i + 2] === "'") {
        if (stripLiterals) out.push(' ', ' ', ' ');
        else out.push(ch, next, "'");
        i += 3;
        continue;
      }
    }

    out.push(ch);
    i += 1;
  }

  return out.join('');
}

function findBalancedBrace(codeOnly, openBraceIdx) {
  let depth = 0;
  for (let i = openBraceIdx; i < codeOnly.length; i += 1) {
    const ch = codeOnly[i];
    if (ch === '{') depth += 1;
    else if (ch === '}') {
      depth -= 1;
      if (depth === 0) return i;
    }
  }
  return -1;
}

/**
 * 行号保持地抹除 `#[cfg(test)]` 修饰的模块、函数与声明（输入已剥离注释与字面量）。
 */
export function stripRustTestItems(codeOnly) {
  const chars = [...codeOnly];
  const re = /#\[cfg\(\s*test\s*\)\]/g;
  const n = codeOnly.length;

  for (const match of codeOnly.matchAll(re)) {
    let idx = match.index + match[0].length;
    while (idx < n) {
      while (idx < n && /\s/.test(codeOnly[idx])) idx += 1;
      if (codeOnly[idx] === '#' && codeOnly[idx + 1] === '[') {
        let depth = 0;
        while (idx < n) {
          if (codeOnly[idx] === '[') depth += 1;
          else if (codeOnly[idx] === ']') {
            depth -= 1;
            if (depth === 0) {
              idx += 1;
              break;
            }
          }
          idx += 1;
        }
      } else {
        break;
      }
    }

    while (idx < n && codeOnly[idx] !== '{' && codeOnly[idx] !== ';') {
      idx += 1;
    }
    if (idx >= n) break;

    if (codeOnly[idx] === ';') {
      for (let k = match.index; k <= idx; k += 1) {
        if (chars[k] !== '\n') chars[k] = ' ';
      }
      continue;
    }

    const endBrace = findBalancedBrace(codeOnly, idx);
    const end = endBrace === -1 ? n : endBrace + 1;
    for (let k = match.index; k < end; k += 1) {
      if (chars[k] !== '\n') chars[k] = ' ';
    }
  }

  return chars.join('');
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

function skipRustAttributes(code, startIdx) {
  let idx = startIdx;
  const n = code.length;
  while (idx < n) {
    while (idx < n && /\s/.test(code[idx])) idx += 1;
    if (code[idx] === '#' && code[idx + 1] === '[') {
      let depth = 0;
      while (idx < n) {
        if (code[idx] === '[') depth += 1;
        else if (code[idx] === ']') {
          depth -= 1;
          if (depth === 0) {
            idx += 1;
            break;
          }
        }
        idx += 1;
      }
    } else {
      break;
    }
  }
  return idx;
}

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
 * 执行 Tauri Rust 后端静态架构审计。
 */
export function runRustArchitectureAudit({ rootDir = DEFAULT_ROOT_DIR, ruleFilter = null } = {}) {
  const start = performance.now();
  const absRoot = resolve(rootDir);
  const tauriSrcDir = resolve(absRoot, 'apps', 'studio', 'src-tauri', 'src');
  const rustFiles = collectRustFiles(tauriSrcDir);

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

    auditBlockingSyncTauriCommands({ prodCode, relFile, lines, suppressions, record });
    auditLockAcrossBlockingIo({ prodCode, relFile, lines, suppressions, record });
  }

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
      total: rustFiles.length,
    },
    durationMs,
    rules: RUST_RULE_DEFINITIONS,
    summary: {
      errors: errorCount,
      warnings: warningCount,
      suppressed: suppressedCount,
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
  const { errors, warnings, suppressed } = report.summary;
  const stats = `扫描 Rust ${report.scannedFiles.rust} 个文件，耗时 ${report.durationMs.toFixed(1)}ms`;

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
