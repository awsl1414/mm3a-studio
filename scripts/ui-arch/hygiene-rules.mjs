/**
 * UI 架构守门员注释卫生与弃用 Web/Node API 检测模块。
 *
 * 覆盖 no-process-task-id-in-comments 与 no-deprecated-web-node-api。
 */

import { existsSync, readdirSync, readFileSync, statSync } from 'node:fs';
import { extname, join, relative, resolve } from 'node:path';
import { scanSourceCodeChunks, stripJsCommentsAndLiterals } from './lexers.mjs';
import {
  collectFiles,
  escapeRegExp,
  isTestFilePath,
  lineNumberAt,
  lineSnippet,
  parseSuppressions,
  toPosix,
} from './shared.mjs';

const PROCESS_TASK_ID_PATTERNS = [
  /(?!W3C\b)\bW[1-9]\d*(?:[A-Za-z]|-[A-Za-z0-9]+)?\b(?=\s*[:：]|.*\b(?:P[0-2]-\d|Pass-\d|D-\d{2})|.*(?:收口|对齐|新增|修复|负向|门禁|护栏|闭环|武装|对抗|重构|批次|工位|加固))/,
  /(?:对齐|遵循|参考|延续|含|见)\s*(?!W3C\b)W[1-9]\d*(?:[A-Za-z]|-[A-Za-z0-9]+)?\b/,
  /\bWave\s*[1-9]\d*\b/i,
  /\bREQ-\d+\b/,
  /整合工位/,
  /\bTask\s*W\d+(?:-[A-Za-z0-9]+)?\b/i,
  /\bBatch\s*\d+[A-Za-z]?\b/,
];

/**
 * 存量历史批次编号注释只减不增棘轮（待对应模块清理后移除条目，严禁新增任何批次编号注释）。
 */
export const LEGACY_WAVE_COMMENT_RATCHET = new Map([
  ['crates/mm3a-transport/src/mock/gaia.rs', 1],
  ['apps/studio/src-tauri/src/tests/device_ble.rs', 2],
  ['firmware/tools/unicorn_verify/checks_u07_matrices.py', 1],
]);

const COMMENT_AUDIT_ROOTS = [
  ['crates'],
  ['apps', 'studio', 'src'],
  ['apps', 'studio', 'src-tauri', 'src'],
  ['firmware', 'tools'],
  ['scripts'],
];

const COMMENT_AUDIT_EXTENSIONS = new Set(['.rs', '.ts', '.js', '.mjs', '.svelte', '.css', '.py']);
const COMMENT_AUDIT_SKIP_DIRS = new Set([
  'node_modules',
  'dist',
  'target',
  '__tests__',
  'fixtures',
  'docs',
  'reports',
  '__pycache__',
]);

export function extractCommentLines(source, ext) {
  const comments = [];
  let cursorIdx = 0;
  let cursorLine = 1;

  const lineAtAscending = (targetIdx) => {
    if (targetIdx < cursorIdx) {
      cursorIdx = 0;
      cursorLine = 1;
    }
    while (cursorIdx < targetIdx && cursorIdx < source.length) {
      if (source.charCodeAt(cursorIdx) === 10) cursorLine += 1;
      cursorIdx += 1;
    }
    return cursorLine;
  };

  const pushChunk = (startIdx, chunk) => {
    const startLine = lineAtAscending(startIdx);
    const chunkLines = chunk.split('\n');
    for (let offset = 0; offset < chunkLines.length; offset += 1) {
      comments.push({ line: startLine + offset, text: chunkLines[offset] });
    }
  };

  if (ext === '.py') {
    const n = source.length;
    let i = 0;
    while (i < n) {
      const ch = source[i];
      if (
        (ch === '"' && source[i + 1] === '"' && source[i + 2] === '"') ||
        (ch === "'" && source[i + 1] === "'" && source[i + 2] === "'")
      ) {
        const delim = source.slice(i, i + 3);
        i += 3;
        while (i < n) {
          if (source[i] === '\\') {
            i += 2;
            continue;
          }
          if (source.startsWith(delim, i)) {
            i += 3;
            break;
          }
          i += 1;
        }
        continue;
      }
      if (ch === '"' || ch === "'") {
        i += 1;
        while (i < n && source[i] !== '\n') {
          if (source[i] === '\\') {
            i += 2;
            continue;
          }
          if (source[i] === ch) {
            i += 1;
            break;
          }
          i += 1;
        }
        continue;
      }
      if (ch === '#') {
        const nl = source.indexOf('\n', i);
        const end = nl === -1 ? n : nl;
        pushChunk(i, source.slice(i, end));
        i = end;
        continue;
      }
      i += 1;
    }
    return comments;
  }

  if (ext === '.svelte') {
    const maskedForHtml = source
      .replace(/<script\b[^>]*>[\s\S]*?<\/script>/gi, (m) => m.replace(/[^\n]/g, ' '))
      .replace(/<style\b[^>]*>[\s\S]*?<\/style>/gi, (m) => m.replace(/[^\n]/g, ' '));
    for (const match of maskedForHtml.matchAll(/<!--[\s\S]*?-->/g)) {
      pushChunk(match.index, match[0]);
    }
    for (const match of source.matchAll(/<script\b[^>]*>([\s\S]*?)<\/script>/gi)) {
      const baseLine = lineNumberAt(source, match.index + match[0].indexOf('>') + 1) - 1;
      for (const item of extractCommentLines(match[1], '.ts')) {
        comments.push({ line: baseLine + item.line, text: item.text });
      }
    }
    for (const match of source.matchAll(/<style\b[^>]*>([\s\S]*?)<\/style>/gi)) {
      const baseLine = lineNumberAt(source, match.index + match[0].indexOf('>') + 1) - 1;
      for (const item of extractCommentLines(match[1], '.css')) {
        comments.push({ line: baseLine + item.line, text: item.text });
      }
    }
    return comments;
  }

  const isRust = ext === '.rs';
  const isCss = ext === '.css';
  const n = source.length;
  let i = 0;

  while (i < n) {
    const ch = source[i];
    const next = source[i + 1];

    const prevIsIdent = i > 0 && /[A-Za-z0-9_]/.test(source[i - 1]);
    if (
      isRust &&
      !prevIsIdent &&
      (ch === 'r' || ch === 'b' || ch === 'c') &&
      (next === '"' || next === '#' || next === 'r')
    ) {
      const rawMatch = source.slice(i).match(/^(?:[bc]?r)(#*)"/);
      if (rawMatch) {
        const closing = `"${rawMatch[1]}`;
        i += rawMatch[0].length;
        const closeIdx = source.indexOf(closing, i);
        i = closeIdx === -1 ? n : closeIdx + closing.length;
        continue;
      }
      if ((ch === 'b' || ch === 'c') && next === '"') {
        i += 2;
        while (i < n) {
          if (source[i] === '\\' && i + 1 < n) {
            i += 2;
            continue;
          }
          if (source[i] === '"') {
            i += 1;
            break;
          }
          i += 1;
        }
        continue;
      }
    }

    if (isRust && ch === "'") {
      if (next === '\\' && i + 2 < n) {
        const endQuote = source.indexOf("'", i + 3);
        if (endQuote !== -1 && endQuote - i <= 12 && !source.slice(i, endQuote).includes('\n')) {
          i = endQuote + 1;
          continue;
        }
      } else if (next && next !== '\n' && next !== "'" && source[i + 2] === "'") {
        i += 3;
        continue;
      }
    }

    if (ch === '"' || (!isRust && (ch === "'" || (!isCss && ch === '`')))) {
      const quote = ch;
      i += 1;
      while (i < n) {
        if (source[i] === '\\') {
          i += 2;
          continue;
        }
        if (source[i] === quote) {
          i += 1;
          break;
        }
        i += 1;
      }
      continue;
    }

    if (ch === '/' && next === '*') {
      const start = i;
      i += 2;
      let depth = 1;
      while (i < n && depth > 0) {
        if (isRust && source[i] === '/' && source[i + 1] === '*') {
          depth += 1;
          i += 2;
        } else if (source[i] === '*' && source[i + 1] === '/') {
          depth -= 1;
          i += 2;
        } else {
          i += 1;
        }
      }
      pushChunk(start, source.slice(start, i));
      continue;
    }

    if (!isCss && ch === '/' && next === '/') {
      const nl = source.indexOf('\n', i);
      const end = nl === -1 ? n : nl;
      pushChunk(i, source.slice(i, end));
      i = end;
      continue;
    }
    i += 1;
  }

  return comments;
}

export function matchProcessTaskIdInComment(commentText) {
  if (/arch-guard-ignore:/i.test(commentText)) return null;
  for (const pattern of PROCESS_TASK_ID_PATTERNS) {
    const match = commentText.match(pattern);
    if (match) return match[0];
  }
  return null;
}

export function auditProcessTaskIdComments({ rootDir, record }) {
  const seen = new Set();
  const candidates = [];

  for (const parts of COMMENT_AUDIT_ROOTS) {
    const dir = resolve(rootDir, ...parts);
    for (const fullPath of collectFiles(dir, COMMENT_AUDIT_EXTENSIONS, COMMENT_AUDIT_SKIP_DIRS)) {
      if (seen.has(fullPath)) continue;
      seen.add(fullPath);
      candidates.push(fullPath);
    }
  }

  for (const fullPath of candidates) {
    const relFile = toPosix(relative(rootDir, fullPath));
    const source = readFileSync(fullPath, 'utf8');
    const lines = source.split('\n');
    const suppressions = parseSuppressions(source);
    const commentLines = extractCommentLines(source, extname(fullPath).toLowerCase());
    const fileHits = [];

    for (const entry of commentLines) {
      const hit = matchProcessTaskIdInComment(entry.text);
      if (!hit) continue;
      fileHits.push({ entry, hit });
    }

    const legacyCap = LEGACY_WAVE_COMMENT_RATCHET.get(relFile) ?? 0;
    if (fileHits.length <= legacyCap) continue;

    for (const { entry, hit } of fileHits) {
      record({
        ruleId: 'no-process-task-id-in-comments',
        file: relFile,
        line: entry.line,
        snippet: lineSnippet(lines, entry.line),
        reason: `源码注释中混入了临时开发批次/任务标号 \`${hit}\`，属于一次性过程信息而非持久技术契约`,
        fixHint:
          '改为直接描述业务不变量、硬件约束或永久规范引用（如 `ADR-xxx`、`E-xx`、具体寄存器/协议命令），删除临时工位与批次编号。',
        suppressions,
      });
    }
  }

  return candidates.length;
}

const DEPRECATED_WEB_NODE_API_PATTERNS = [
  {
    pattern: /\bnavigator\.platform\b/g,
    label: 'navigator.platform',
    fixHint: '改用宿主下发的 `platform` 字段或 `navigator.userAgentData` 能力探测。',
  },
  {
    pattern: /\bdocument\.execCommand\b/g,
    label: 'document.execCommand',
    fixHint: '改用标准异步 Clipboard API（`navigator.clipboard`）。',
  },
  {
    pattern: /\.substr\s*\(/g,
    label: 'String.prototype.substr()',
    fixHint: '改用标准 `.slice(start, end)` 或 `.substring(start, end)`。',
  },
  {
    pattern: /\.(keyCode|charCode|which)\b/g,
    label: 'KeyboardEvent/UIEvent 遗留按键码',
    fixHint: '改用标准 `event.key` 或 `event.code`。',
  },
  {
    pattern: /\bwindow\.event\b/g,
    label: 'window.event',
    fixHint: '直接消费事件处理函数的显式 `event` 参数。',
  },
  {
    pattern: /\bdocument\.write(?:ln)?\s*\(/g,
    label: 'document.write()',
    fixHint: '改用 Svelte 声明式模板或标准 DOM 节点操作。',
  },
  {
    pattern: /\burl\.parse\s*\(/g,
    label: 'url.parse()',
    fixHint: '改用标准 WHATWG `new URL(input)`。',
  },
  {
    pattern: /\bnew\s+Buffer\s*\(/g,
    label: 'new Buffer()',
    fixHint: '改用 `Buffer.from(...)` 或 `Buffer.alloc(...)`。',
  },
  {
    pattern: /\bfs\.exists\s*\(/g,
    label: 'fs.exists()',
    fixHint: '改用 `fs.existsSync()`、`fs.accessSync()` 或 `fs/promises.access()`。',
  },
];

const MEDIA_QUERY_LIST_DEFAULT_NAMES = new Set([
  'darkMedia',
  'lightMedia',
  'mediaQuery',
  'mediaQueryList',
  'mq',
  'mql',
]);

const DEPRECATED_WEB_NODE_API_PRECHECK =
  /punycode|navigator\.platform|document\.execCommand|\.substr\s*\(|\.(?:keyCode|charCode|which)\b|window\.event|document\.write|url\.parse|\bnew\s+Buffer\s*\(|\bfs\.exists\s*\(|\.(?:addListener|removeListener)\s*\(/;

export function auditDeprecatedWebNodeApis({ rootDir, record }) {
  const studioDir = resolve(rootDir, 'apps', 'studio');
  const studioSrc = resolve(studioDir, 'src');
  const scriptsDir = resolve(rootDir, 'scripts');

  const candidates = [
    ...collectFiles(studioSrc, new Set(['.ts', '.js', '.svelte'])).filter(
      (p) => !isTestFilePath(toPosix(relative(rootDir, p))),
    ),
    ...(existsSync(studioDir) && statSync(studioDir).isDirectory()
      ? readdirSync(studioDir, { withFileTypes: true })
          .filter((entry) => entry.isFile() && /^vite.*\.ts$/.test(entry.name))
          .map((entry) => join(studioDir, entry.name))
      : []),
    ...collectFiles(scriptsDir, new Set(['.mjs'])).filter(
      (p) => !isTestFilePath(toPosix(relative(rootDir, p))),
    ),
  ];

  for (const fullPath of candidates) {
    const source = readFileSync(fullPath, 'utf8');
    if (!DEPRECATED_WEB_NODE_API_PRECHECK.test(source)) continue;
    const relFile = toPosix(relative(rootDir, fullPath));
    const lines = source.split('\n');
    const suppressions = parseSuppressions(source);

    const report = (line, label, fixHint) => {
      record({
        ruleId: 'no-deprecated-web-node-api',
        file: relFile,
        line,
        snippet: lineSnippet(lines, line),
        reason: `使用了已弃用的 Web / Node.js API \`${label}\``,
        fixHint,
        suppressions,
      });
    };

    scanSourceCodeChunks(
      source,
      extname(fullPath).toLowerCase(),
      {},
      (rawChunk, baseLineOffset) => {
        if (!DEPRECATED_WEB_NODE_API_PRECHECK.test(rawChunk)) return;

        if (rawChunk.includes('punycode')) {
          const noComments = stripJsCommentsAndLiterals(rawChunk, { stripLiterals: false });
          for (const m of noComments.matchAll(
            /(?:\bfrom\s+|\b(?:import|require)\s*\(\s*)['"](?:node:)?punycode['"]/g,
          )) {
            report(
              baseLineOffset + lineNumberAt(noComments, m.index),
              'punycode',
              'Node.js 内置 `punycode` 已弃用，改用标准 `new URL()` 或用户态实现。',
            );
          }
        }

        const codeOnly = stripJsCommentsAndLiterals(rawChunk, { stripLiterals: true });
        for (const spec of DEPRECATED_WEB_NODE_API_PATTERNS) {
          spec.pattern.lastIndex = 0;
          for (const m of codeOnly.matchAll(spec.pattern)) {
            const label = spec.label.includes('遗留按键码') ? `.${m[1]}` : spec.label;
            report(baseLineOffset + lineNumberAt(codeOnly, m.index), label, spec.fixHint);
          }
        }

        for (const m of codeOnly.matchAll(
          /\bmatchMedia\s*\([^)]*\)\s*(?:\?\.)?\.(addListener|removeListener)\s*\(/g,
        )) {
          report(
            baseLineOffset + lineNumberAt(codeOnly, m.index),
            `MediaQueryList.${m[1]}()`,
            "改用标准 `addEventListener('change', handler)` 与 `removeEventListener('change', handler)`。",
          );
        }

        const mqVarNames = new Set(MEDIA_QUERY_LIST_DEFAULT_NAMES);
        for (const m of codeOnly.matchAll(
          /\b(?:(?:const|let|var)\s+)?([a-zA-Z_$][a-zA-Z0-9_$]*)\s*=\s*(?:window\s*\.\s*)?matchMedia\s*\(/g,
        )) {
          mqVarNames.add(m[1]);
        }
        const mqVarPattern = new RegExp(
          `\\b(?:${[...mqVarNames].map(escapeRegExp).join('|')})\\s*(?:\\?\\.)?\\.(addListener|removeListener)\\s*\\(`,
          'g',
        );
        for (const m of codeOnly.matchAll(mqVarPattern)) {
          report(
            baseLineOffset + lineNumberAt(codeOnly, m.index),
            `MediaQueryList.${m[1]}()`,
            "改用标准 `addEventListener('change', handler)` 与 `removeEventListener('change', handler)`。",
          );
        }
      },
    );
  }

  return candidates.length;
}
