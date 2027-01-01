/**
 * UI 架构守门员解耦与性能红线模块。
 *
 * 覆盖 no-business-localstorage、no-direct-tauri-api-outside-transport、
 * no-raw-transport-in-ui-components、no-gl-sync-stall-in-render-loop、
 * no-svg-blur-filter-in-hot-chart、no-untracked-effect-reflow-loop、
 * no-unbounded-component-bloat。
 */

import { readFileSync } from 'node:fs';
import { extname, relative, resolve } from 'node:path';
import {
  extractSvelteScriptBlocks,
  extractSvelteTemplateExpressions,
  scanSourceCodeChunks,
  stripHtmlComments,
  stripJsCommentsAndLiterals,
} from './lexers.mjs';
import {
  collectFiles,
  findBalancedDelimiter,
  isTestOrFixturePath,
  lineNumberAt,
  lineSnippet,
  maskRangePreservingNewlines,
  parseSuppressions,
  toPosix,
} from './shared.mjs';

const BOOT_HINT_ALLOWLIST_PATH = 'apps/studio/src/lib/boot-hint.ts';
const WEB_STORAGE_ACCESS_PATTERN = /\b(localStorage|sessionStorage)\b/g;

export const COMPONENT_SCRIPT_ERROR_MAX_LINES = 320;
export const COMPONENT_SCRIPT_WARN_MAX_LINES = 220;

export const FRONTEND_FILE_ERROR_MAX_LINES = 800;

export const FRONTEND_FILE_RATCHET_LIMITS = new Map([
  ['apps/studio/src/lib/types.ts', 1904],
  ['apps/studio/src/lib/ui-engines/liquid-segment-controller.svelte.ts', 1704],
  ['apps/studio/src/lib/dev/tracing-transport.ts', 1613],
  ['apps/studio/src/lib/stores/eq-workbench.svelte.ts', 1354],
  ['apps/studio/src/lib/stores/community.svelte.ts', 1279],
  ['apps/studio/src/lib/transport.ts', 1275],
  ['apps/studio/src/lib/easter-eggs/prop-artwork.ts', 1233],
  ['apps/studio/src/lib/controllers/mascot-pet-controller.svelte.ts', 1164],
  ['apps/studio/src/lib/constants.ts', 1135],
  ['apps/studio/src/lib/mascot-pet-machine.ts', 1054],
  ['apps/studio/src/lib/peq-math.ts', 1017],
  ['apps/studio/src/components/eq/MobilePeqWorkbench.svelte', 1002],
  ['apps/studio/src/components/AmbientEffectsCanvas.svelte', 920],
  ['apps/studio/src/components/SettingsView.svelte', 901],
  ['apps/studio/src/components/LightSleepView.svelte', 892],
  ['apps/studio/src/components/FirmwareView.svelte', 888],
  ['apps/studio/src/lib/stores/mascot.svelte.ts', 888],
  ['apps/studio/src/lib/spring-physics.ts', 849],
  ['apps/studio/src/lib/stores/ambient.svelte.ts', 839],
  ['apps/studio/src/components/ConsoleView.svelte', 835],
  ['apps/studio/src/components/AcousticAssistantSlot.svelte', 825],
]);

export const COMPONENT_SCRIPT_RATCHET_LIMITS = new Map([
  ['apps/studio/src/components/AmbientEffectsCanvas.svelte', 550],
  ['apps/studio/src/components/ui/LiquidGlassDropletCanvas.svelte', 517],
  ['apps/studio/src/components/VuMeter.svelte', 389],
  ['apps/studio/src/components/eq/AutoEqApoModal.svelte', 321],
  ['apps/studio/src/components/eq/EqChannelStrip.svelte', 295],
  ['apps/studio/src/components/ui/MobileBottomSheet.svelte', 272],
  ['apps/studio/src/components/eq/EqFrequencyChart.svelte', 270],
  ['apps/studio/src/components/SettingsView.svelte', 236],
  ['apps/studio/src/components/eq/MobilePeqWorkbench.svelte', 232],
]);

const HOT_CHART_SVELTE_PATTERN = /(?:^|\/)(?:EqFrequencyChart|VuMeter|MiniCurveSparkline)\.svelte$/;

const JS_CONTROL_KEYWORDS = new Set([
  'if',
  'for',
  'while',
  'switch',
  'catch',
  'with',
  'return',
  'throw',
  'new',
  'typeof',
  'delete',
  'void',
  'else',
  'function',
  'class',
  'constructor',
  'super',
  'await',
  'case',
]);

export function auditFrontendFileLineLimits({
  rootDir,
  maxLines = FRONTEND_FILE_ERROR_MAX_LINES,
  ratchetLimits = FRONTEND_FILE_RATCHET_LIMITS,
  record,
}) {
  const studioSrc = resolve(rootDir, 'apps', 'studio', 'src');
  const candidates = collectFiles(studioSrc, new Set(['.ts', '.svelte'])).filter((fullPath) => {
    const rel = toPosix(relative(rootDir, fullPath));
    return (
      !rel.includes('/__tests__/') &&
      !rel.endsWith('/types.generated.ts') &&
      !rel.includes('/i18n/locales/')
    );
  });

  for (const fullPath of candidates) {
    const relFile = toPosix(relative(rootDir, fullPath));
    const source = readFileSync(fullPath, 'utf8');
    const lineCount = source.length === 0 ? 0 : source.replace(/\r?\n$/, '').split('\n').length;
    const ratchetLimit = ratchetLimits.get(relFile);

    if (ratchetLimit !== undefined) {
      if (lineCount > ratchetLimit) {
        record({
          ruleId: 'no-unbounded-file-bloat',
          severity: 'error',
          file: relFile,
          line: lineCount,
          snippet: `${lineCount} lines / ratchet max ${ratchetLimit} lines (hard limit ${maxLines})`,
          reason: `存量超限前端文件 \`${relFile}\` 增至 ${lineCount} 行，超出只减不增棘轮上限 ${ratchetLimit} 行`,
          fixHint:
            '请先按职责拆分模块减负，再追加功能；拆分后同步调低或移除 `FRONTEND_FILE_RATCHET_LIMITS`。',
          suppressions: new Map(),
        });
      }
    } else if (lineCount > maxLines) {
      record({
        ruleId: 'no-unbounded-file-bloat',
        severity: 'error',
        file: relFile,
        line: lineCount,
        snippet: `${lineCount} lines / max ${maxLines} lines`,
        reason: `前端生产文件 \`${relFile}\` 共 ${lineCount} 行，超出单文件硬红线 ${maxLines} 行`,
        fixHint: '按职责拆分为多个 < 600 L 模块，确保任何 Agent 单次 read_file 完整阅读。',
        suppressions: new Map(),
      });
    }
  }

  return candidates.length;
}

export function auditBusinessWebStorage({ rootDir, record }) {
  const studioSrc = resolve(rootDir, 'apps', 'studio', 'src');
  const candidates = collectFiles(studioSrc, new Set(['.ts', '.js', '.svelte'])).filter(
    (fullPath) => {
      const rel = toPosix(relative(rootDir, fullPath));
      return !isTestOrFixturePath(rel) && rel !== BOOT_HINT_ALLOWLIST_PATH;
    },
  );

  for (const fullPath of candidates) {
    const source = readFileSync(fullPath, 'utf8');
    if (!source.includes('localStorage') && !source.includes('sessionStorage')) continue;
    const relFile = toPosix(relative(rootDir, fullPath));
    const lines = source.split('\n');
    const suppressions = parseSuppressions(source);

    scanSourceCodeChunks(
      source,
      extname(fullPath).toLowerCase(),
      {},
      (rawChunk, baseLineOffset) => {
        const codeOnly = stripJsCommentsAndLiterals(rawChunk, { stripLiterals: true });
        WEB_STORAGE_ACCESS_PATTERN.lastIndex = 0;
        for (const m of codeOnly.matchAll(WEB_STORAGE_ACCESS_PATTERN)) {
          const line = baseLineOffset + lineNumberAt(codeOnly, m.index);
          record({
            ruleId: 'no-business-localstorage',
            file: relFile,
            line,
            snippet: lineSnippet(lines, line),
            reason: `禁止在生产前端模块直接访问浏览器 \`${m[1]}\` 持久化业务状态`,
            fixHint:
              '业务数据请统一接入宿主 `storage_*` 命令（L2 SQLite / L3 资产目录），首帧防闪烁提示统一收口至 `apps/studio/src/lib/boot-hint.ts`。',
            suppressions,
          });
        }
      },
    );
  }

  return candidates.length;
}

function isTauriApiAllowlistedPath(posixRelPath) {
  return (
    isTestOrFixturePath(posixRelPath) ||
    /^apps\/studio\/src\/lib\/transport[^/]*\.ts$/.test(posixRelPath) ||
    posixRelPath.startsWith('apps/studio/src/lib/dev/')
  );
}

export function auditDirectTauriApiUsage({ rootDir, record }) {
  const studioSrc = resolve(rootDir, 'apps', 'studio', 'src');
  const candidates = collectFiles(studioSrc, new Set(['.ts', '.svelte'])).filter(
    (fullPath) => !isTauriApiAllowlistedPath(toPosix(relative(rootDir, fullPath))),
  );

  for (const fullPath of candidates) {
    const source = readFileSync(fullPath, 'utf8');
    if (!source.includes('@tauri-apps/api') && !source.includes('__TAURI_INTERNALS__')) continue;
    const relFile = toPosix(relative(rootDir, fullPath));
    const lines = source.split('\n');
    const suppressions = parseSuppressions(source);

    scanSourceCodeChunks(
      source,
      extname(fullPath).toLowerCase(),
      {},
      (rawChunk, baseLineOffset) => {
        const noComments = stripJsCommentsAndLiterals(rawChunk, { stripLiterals: false });
        for (const m of noComments.matchAll(
          /(?:\b(?:from|import)\s+|\b(?:import|require)\s*\(\s*)['"](@tauri-apps\/api(?:\/[^'"]*)?)['"]/g,
        )) {
          const line = baseLineOffset + lineNumberAt(noComments, m.index);
          record({
            ruleId: 'no-direct-tauri-api-outside-transport',
            file: relFile,
            line,
            snippet: lineSnippet(lines, line),
            reason: `禁止在传输网关外直接导入 \`${m[1]}\``,
            fixHint:
              '所有 Tauri IPC 与事件订阅必须统一收口到 `apps/studio/src/lib/transport*.ts`，经领域 Store 或 Controller 暴露给上层。',
            suppressions,
          });
        }

        for (const m of noComments.matchAll(/['"]__TAURI_INTERNALS__['"]\s*(?:in\b|\])/g)) {
          const line = baseLineOffset + lineNumberAt(noComments, m.index);
          record({
            ruleId: 'no-direct-tauri-api-outside-transport',
            file: relFile,
            line,
            snippet: lineSnippet(lines, line),
            reason: '禁止在传输网关外直接探测 `__TAURI_INTERNALS__` 运行时内部标记',
            fixHint:
              '通过 `apps/studio/src/lib/transport.ts` 导出的环境检测能力或领域 Store 消费宿主态。',
            suppressions,
          });
        }

        const codeOnly = stripJsCommentsAndLiterals(rawChunk, { stripLiterals: true });
        for (const m of codeOnly.matchAll(/\b__TAURI_INTERNALS__\b/g)) {
          const line = baseLineOffset + lineNumberAt(codeOnly, m.index);
          record({
            ruleId: 'no-direct-tauri-api-outside-transport',
            file: relFile,
            line,
            snippet: lineSnippet(lines, line),
            reason: '禁止在传输网关外直接访问 `__TAURI_INTERNALS__`',
            fixHint: '将运行时探测统一收口至 `apps/studio/src/lib/transport.ts`。',
            suppressions,
          });
        }
      },
    );
  }

  return candidates.length;
}

const HOT_RENDER_FN_NAME_PATTERN =
  /^(?:render|renderFrame|drawFrame|tickFrame|stepFrame|drawScene|paintFrame)$|(?:renderFrame|drawFrame|tickFrame|stepFrame)/i;
const GL_DRAW_CALL_PATTERN =
  /\.(?:drawArrays|drawArraysInstanced|drawElements|drawElementsInstanced)\s*\(/;
const GL_SYNC_STALL_PATTERN =
  /\b(?:[a-zA-Z_$][a-zA-Z0-9_$]*\.)*_?(?:gl|webgl|gl2|glCtx)\s*(?:\?\.)?\.\s*(getError|readPixels|finish)\s*\(/g;

function findOpeningBraceAfterSignature(codeOnly, startIdx) {
  let angleDepth = 0;
  let parenDepth = 0;
  let bracketDepth = 0;
  for (let i = startIdx; i < codeOnly.length; i += 1) {
    const ch = codeOnly[i];
    if (ch === '(') parenDepth += 1;
    else if (ch === ')') {
      if (parenDepth === 0) return -1;
      parenDepth -= 1;
    } else if (ch === '[') bracketDepth += 1;
    else if (ch === ']') {
      if (bracketDepth === 0) return -1;
      bracketDepth -= 1;
    } else if (ch === '<') angleDepth += 1;
    else if (ch === '>') {
      if (codeOnly[i - 1] !== '=' && angleDepth > 0) angleDepth -= 1;
    } else if (ch === '{' && parenDepth === 0 && bracketDepth === 0 && angleDepth === 0) {
      return i;
    } else if (
      (ch === ';' || ch === '}') &&
      parenDepth === 0 &&
      bracketDepth === 0 &&
      angleDepth === 0
    ) {
      return -1;
    }
  }
  return -1;
}

function findGlHotRenderRanges(codeOnly) {
  const ranges = [];

  for (const m of codeOnly.matchAll(/\brequestAnimationFrame\s*\(/g)) {
    const openParen = m.index + m[0].length - 1;
    const closeParen = findBalancedDelimiter(codeOnly, openParen, '(', ')');
    if (closeParen !== -1) {
      ranges.push({ start: openParen, end: closeParen + 1, label: 'requestAnimationFrame' });
    }
  }

  for (const m of codeOnly.matchAll(
    /\bfunction\s+([a-zA-Z_$][a-zA-Z0-9_$]*)\s*(?:<[^>]*>)?\s*\(/g,
  )) {
    const openParen = m.index + m[0].length - 1;
    const closeParen = findBalancedDelimiter(codeOnly, openParen, '(', ')');
    if (closeParen === -1) continue;
    const openBrace = findOpeningBraceAfterSignature(codeOnly, closeParen + 1);
    if (openBrace === -1) continue;
    const closeBrace = findBalancedDelimiter(codeOnly, openBrace, '{', '}');
    if (closeBrace === -1) continue;
    if (
      HOT_RENDER_FN_NAME_PATTERN.test(m[1]) ||
      GL_DRAW_CALL_PATTERN.test(codeOnly.slice(openBrace, closeBrace + 1))
    ) {
      ranges.push({ start: openBrace, end: closeBrace + 1, label: m[1] });
    }
  }

  for (const m of codeOnly.matchAll(
    /\b(?:const|let|var)\s+([a-zA-Z_$][a-zA-Z0-9_$]*)\s*(?::[^=;\n]+)?=\s*(?:async\s+)?(?:\([^)]*\)|[a-zA-Z_$][a-zA-Z0-9_$]*)\s*(?::[^{=;\n]+)?=>\s*\{/g,
  )) {
    const openBrace = m.index + m[0].length - 1;
    const closeBrace = findBalancedDelimiter(codeOnly, openBrace, '{', '}');
    if (closeBrace === -1) continue;
    if (
      HOT_RENDER_FN_NAME_PATTERN.test(m[1]) ||
      GL_DRAW_CALL_PATTERN.test(codeOnly.slice(openBrace, closeBrace + 1))
    ) {
      ranges.push({ start: openBrace, end: closeBrace + 1, label: m[1] });
    }
  }

  for (const m of codeOnly.matchAll(
    /(?:^|[\n;{,])\s*(?:(?:public|private|protected|readonly|static|async)\s+)*([a-zA-Z_$][a-zA-Z0-9_$]*)\s*(?:<[^>]*>)?\s*\(/gm,
  )) {
    if (JS_CONTROL_KEYWORDS.has(m[1])) continue;
    const openParen = m.index + m[0].length - 1;
    const closeParen = findBalancedDelimiter(codeOnly, openParen, '(', ')');
    if (closeParen === -1) continue;
    const openBrace = findOpeningBraceAfterSignature(codeOnly, closeParen + 1);
    if (openBrace === -1) continue;
    const closeBrace = findBalancedDelimiter(codeOnly, openBrace, '{', '}');
    if (closeBrace === -1) continue;
    if (
      HOT_RENDER_FN_NAME_PATTERN.test(m[1]) ||
      GL_DRAW_CALL_PATTERN.test(codeOnly.slice(openBrace, closeBrace + 1))
    ) {
      ranges.push({ start: openBrace, end: closeBrace + 1, label: m[1] });
    }
  }

  return ranges;
}

export function auditGlSyncStalls({ rootDir, record }) {
  const studioSrc = resolve(rootDir, 'apps', 'studio', 'src');
  const candidates = collectFiles(studioSrc, new Set(['.ts', '.js', '.svelte'])).filter(
    (fullPath) => !isTestOrFixturePath(toPosix(relative(rootDir, fullPath))),
  );

  for (const fullPath of candidates) {
    const source = readFileSync(fullPath, 'utf8');
    if (
      !source.includes('getError') &&
      !source.includes('readPixels') &&
      !source.includes('finish')
    ) {
      continue;
    }
    const relFile = toPosix(relative(rootDir, fullPath));
    const lines = source.split('\n');
    const suppressions = parseSuppressions(source);

    scanSourceCodeChunks(
      source,
      extname(fullPath).toLowerCase(),
      { includeTemplateExprs: false },
      (rawChunk, baseLineOffset) => {
        const codeOnly = stripJsCommentsAndLiterals(rawChunk, { stripLiterals: true });
        GL_SYNC_STALL_PATTERN.lastIndex = 0;
        const matches = [...codeOnly.matchAll(GL_SYNC_STALL_PATTERN)];
        if (matches.length === 0) return;
        const hotRanges = findGlHotRenderRanges(codeOnly);
        if (hotRanges.length === 0) return;

        for (const m of matches) {
          const hitRange = hotRanges.find((r) => m.index >= r.start && m.index < r.end);
          if (!hitRange) continue;
          const line = baseLineOffset + lineNumberAt(codeOnly, m.index);
          record({
            ruleId: 'no-gl-sync-stall-in-render-loop',
            file: relFile,
            line,
            snippet: lineSnippet(lines, line),
            reason: `渲染热路径 \`${hitRange.label}\` 内调用了 \`gl.${m[1]}()\`，会在 ANGLE/Metal/WKWebView 中强制触发同步 CPU-GPU 管线屏障`,
            fixHint:
              '移除每帧渲染路径中的 `gl.getError()` / `gl.readPixels()` / `gl.finish()`；仅在初始化或诊断测试阶段检查错误。',
            suppressions,
          });
        }
      },
    );
  }

  return candidates.length;
}

const LAYOUT_FORCING_READ_PATTERN =
  /(?:\.\s*(getBoundingClientRect)\s*\(|\b(getComputedStyle)\s*\(|\.\s*(offsetWidth|scrollWidth)\b)/g;

function maskSafeSubregionsInsideEffect(body) {
  const chars = [...body];

  for (const m of body.matchAll(/\buntrack\s*\(/g)) {
    const closeParen = findBalancedDelimiter(body, m.index + m[0].length - 1, '(', ')');
    if (closeParen !== -1) maskRangePreservingNewlines(chars, m.index, closeParen + 1);
  }

  for (const m of body.matchAll(
    /(?:\b(?:requestAnimationFrame|queueMicrotask|setTimeout|setInterval|addEventListener)\s*\(|\bnew\s+(?:ResizeObserver|IntersectionObserver|MutationObserver)\s*\()/g,
  )) {
    const openParen = m.index + m[0].length - 1;
    const closeParen = findBalancedDelimiter(body, openParen, '(', ')');
    if (closeParen !== -1) maskRangePreservingNewlines(chars, openParen, closeParen + 1);
  }

  for (const m of body.matchAll(
    /\breturn\s+(?:async\s+)?(?:\([^)]*\)\s*(?::[^{=;\n]+)?=>|[a-zA-Z_$][a-zA-Z0-9_$]*\s*=>|function\b[^{]*\{)/g,
  )) {
    const matched = m[0];
    if (matched.endsWith('{')) {
      const closeBrace = findBalancedDelimiter(body, m.index + matched.length - 1, '{', '}');
      if (closeBrace !== -1) maskRangePreservingNewlines(chars, m.index, closeBrace + 1);
      continue;
    }
    let cursor = m.index + matched.length;
    while (cursor < body.length && /\s/.test(body[cursor])) cursor += 1;
    if (body[cursor] === '{') {
      const closeBrace = findBalancedDelimiter(body, cursor, '{', '}');
      if (closeBrace !== -1) maskRangePreservingNewlines(chars, m.index, closeBrace + 1);
    } else {
      let end = cursor;
      let parenDepth = 0;
      let braceDepth = 0;
      while (end < body.length) {
        const ch = body[end];
        if (ch === '(') parenDepth += 1;
        else if (ch === ')' && parenDepth > 0) parenDepth -= 1;
        else if (ch === '{') braceDepth += 1;
        else if (ch === '}' && braceDepth > 0) braceDepth -= 1;
        else if ((ch === ';' || ch === '\n') && parenDepth === 0 && braceDepth === 0) break;
        end += 1;
      }
      maskRangePreservingNewlines(chars, m.index, end + 1);
    }
  }

  return chars.join('');
}

function hasSyncStateOrDomWrite(maskedEffectBody) {
  const withoutDeclInit = maskedEffectBody.replace(
    /\b(?:const|let|var)\s+(?:[a-zA-Z_$][a-zA-Z0-9_$]*|\{[^}]*\}|\[[^\]]*\])(?:\s*:\s*[^=;\n]+)?\s*=/g,
    (m) => m.replace(/[^\n]/g, ' '),
  );
  return (
    /\.style\.(?:setProperty|removeProperty)\s*\(/.test(withoutDeclInit) ||
    /(?:\+=|-=|\*=|\/=|%=|\?\?=|\|\|=|&&=)/.test(withoutDeclInit) ||
    /(?<![=!<>+\-*/%&|^])=(?![=>])/.test(withoutDeclInit)
  );
}

export function auditSvelteDecouplingAndPerf({
  source,
  masked,
  tags,
  relFile,
  lines,
  suppressions,
  record,
}) {
  if (HOT_CHART_SVELTE_PATTERN.test(relFile)) {
    for (const tag of tags) {
      const lowerTag = tag.tagName.toLowerCase();
      if (lowerTag === 'fegaussianblur' || lowerTag === 'fedropshadow') {
        record({
          ruleId: 'no-svg-blur-filter-in-hot-chart',
          file: relFile,
          line: tag.line,
          snippet: lineSnippet(lines, tag.line),
          reason: `高频交互图表组件使用了 \`<${tag.tagName}>\`，会迫使 WebKit/WKWebView 在每帧执行 CPU 离屏高斯模糊重光栅化`,
          fixHint:
            '移除高频图表内的 SVG 模糊滤镜，改用 GPU Canvas2D/WebGL2 双线宽半透明描边或预烘焙光晕替代。',
          suppressions,
        });
      }
    }
  }

  const scriptBlocks = extractSvelteScriptBlocks(stripHtmlComments(source));
  let totalScriptLines = 0;
  for (const blk of scriptBlocks) {
    const trimmed = blk.content.replace(/^\r?\n/, '').replace(/\r?\n$/, '');
    if (trimmed.length > 0) totalScriptLines += trimmed.split('\n').length;
  }
  if (scriptBlocks.length > 0) {
    const reportLine = scriptBlocks[0].tagLine;
    const ratchetLimit = COMPONENT_SCRIPT_RATCHET_LIMITS.get(relFile);
    if (ratchetLimit !== undefined) {
      if (totalScriptLines > ratchetLimit) {
        record({
          ruleId: 'no-unbounded-component-bloat',
          severity: 'error',
          file: relFile,
          line: reportLine,
          snippet: lineSnippet(lines, reportLine),
          reason: `组件 \`<script>\` 共 ${totalScriptLines} 行，超出存量只减不增上限 ${ratchetLimit} 行（硬上限 ${COMPONENT_SCRIPT_ERROR_MAX_LINES} 行）`,
          fixHint:
            '请勿继续向该组件 `<script>` 堆叠状态与逻辑；将业务逻辑、状态机或渲染控制抽离至 `lib/controllers/*.svelte.ts` / `lib/ui-engines/`。',
          suppressions,
        });
      }
    } else if (totalScriptLines > COMPONENT_SCRIPT_ERROR_MAX_LINES) {
      record({
        ruleId: 'no-unbounded-component-bloat',
        severity: 'error',
        file: relFile,
        line: reportLine,
        snippet: lineSnippet(lines, reportLine),
        reason: `组件 \`<script>\` 共 ${totalScriptLines} 行，超出硬上限 ${COMPONENT_SCRIPT_ERROR_MAX_LINES} 行`,
        fixHint:
          '将非视图状态编排、表单校验或手势/动画引擎下沉至 `lib/controllers/*.svelte.ts`、领域 Store 或纯 TS Service。',
        suppressions,
      });
    } else if (totalScriptLines > COMPONENT_SCRIPT_WARN_MAX_LINES) {
      record({
        ruleId: 'no-unbounded-component-bloat',
        severity: 'warning',
        file: relFile,
        line: reportLine,
        snippet: lineSnippet(lines, reportLine),
        reason: `组件 \`<script>\` 共 ${totalScriptLines} 行，超出建议阈值 ${COMPONENT_SCRIPT_WARN_MAX_LINES} 行（硬上限 ${COMPONENT_SCRIPT_ERROR_MAX_LINES} 行）`,
        fixHint: '尽早将非渲染逻辑抽离至 Controller 或领域 Store，避免组件继续膨胀。',
        suppressions,
      });
    }
  }

  for (const expr of extractSvelteTemplateExpressions(masked)) {
    const codeOnly = stripJsCommentsAndLiterals(expr.content, { stripLiterals: true });
    for (const m of codeOnly.matchAll(/(?:\?\.|\.)getTransport\s*\(/g)) {
      const line = expr.baseLineOffset + lineNumberAt(codeOnly, m.index);
      record({
        ruleId: 'no-raw-transport-in-ui-components',
        file: relFile,
        line,
        snippet: lineSnippet(lines, line),
        reason: '禁止在 `.svelte` 模板中穿透调用 `.getTransport()` 直连底层传输层',
        fixHint: '在对应领域 Store 或 Controller 中封装动作方法供视图调用。',
        suppressions,
      });
    }
  }

  for (const blk of scriptBlocks) {
    const noComments = stripJsCommentsAndLiterals(blk.content, { stripLiterals: false });
    const codeOnly = stripJsCommentsAndLiterals(blk.content, { stripLiterals: true });

    for (const m of codeOnly.matchAll(/(?:\?\.|\.)getTransport\s*\(/g)) {
      const line = blk.baseLineOffset + lineNumberAt(codeOnly, m.index);
      record({
        ruleId: 'no-raw-transport-in-ui-components',
        file: relFile,
        line,
        snippet: lineSnippet(lines, line),
        reason: '禁止在 `.svelte` 视图组件中调用 `.getTransport()` 穿透访问底层 IPC 网关',
        fixHint:
          '将该操作收敛到领域 Store 或 `lib/controllers/*.svelte.ts`，保持 UI 与通信层解耦。',
        suppressions,
      });
    }

    for (const m of noComments.matchAll(
      /\bimport\s+(?:type\s+)?\{[\s\S]*?\bnormalizeCommandError\b[\s\S]*?\}\s+from\s+['"][^'"]*transport[^'"]*['"]/g,
    )) {
      const line =
        blk.baseLineOffset +
        lineNumberAt(noComments, m.index + m[0].indexOf('normalizeCommandError'));
      record({
        ruleId: 'no-raw-transport-in-ui-components',
        file: relFile,
        line,
        snippet: lineSnippet(lines, line),
        reason: '禁止在 `.svelte` 视图组件中直接从 transport 模块导入 `normalizeCommandError`',
        fixHint: '在领域 Store / Controller 层完成错误归一化并暴露结构化错误态给组件渲染。',
        suppressions,
      });
    }

    for (const m of codeOnly.matchAll(/\$effect(?:\.pre)?\s*\(/g)) {
      const openParen = m.index + m[0].length - 1;
      const closeParen = findBalancedDelimiter(codeOnly, openParen, '(', ')');
      if (closeParen === -1) continue;
      const braceRel = codeOnly.slice(openParen + 1, closeParen).indexOf('{');
      if (braceRel === -1) continue;
      const openBrace = openParen + 1 + braceRel;
      const closeBrace = findBalancedDelimiter(codeOnly, openBrace, '{', '}');
      if (closeBrace === -1 || closeBrace > closeParen) continue;

      const maskedBody = maskSafeSubregionsInsideEffect(codeOnly.slice(openBrace + 1, closeBrace));
      LAYOUT_FORCING_READ_PATTERN.lastIndex = 0;
      const layoutHits = [...maskedBody.matchAll(LAYOUT_FORCING_READ_PATTERN)];
      if (layoutHits.length === 0 || !hasSyncStateOrDomWrite(maskedBody)) continue;

      const bodyBaseLineOffset = blk.baseLineOffset + lineNumberAt(codeOnly, openBrace + 1) - 1;
      for (const hit of layoutHits) {
        const apiName = hit[1] ?? hit[2] ?? hit[3] ?? 'layout-read';
        const line = bodyBaseLineOffset + lineNumberAt(maskedBody, hit.index);
        record({
          ruleId: 'no-untracked-effect-reflow-loop',
          file: relFile,
          line,
          snippet: lineSnippet(lines, line),
          reason: `在 \`$effect\` 块内未经 \`untrack()\` 同步读取 \`${apiName}\` 并写回状态/样式，易触发同步强制回流循环`,
          fixHint:
            '将布局测量移至 `ResizeObserver` / `onMount` / `requestAnimationFrame`，或显式用 `untrack(() => { ... })` 隔离响应式读写依赖。',
          suppressions,
        });
      }
    }
  }
}
