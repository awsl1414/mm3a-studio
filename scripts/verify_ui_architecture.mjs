#!/usr/bin/env node
/**
 * MM3A Studio 跨技术栈 UI 架构守门员（Agent-First 零依赖静态分析器）。
 *
 * 覆盖 Tailwind v4 / CSS / WKWebView / macOS 原生玻璃 / 主题与无障碍对比度架构红线：
 *   1. tw4-double-transform               (error)   Tailwind v4 独立变换属性与 CSS transform 同轴双重叠加
 *   2. no-transition-all                  (error)   禁止 transition-all / transition: all
 *   3. no-wkwebview-backdrop-svg-url      (error)   禁止 backdrop-filter: url(#...)（macOS 27 WKWebView 静默失效）
 *   4. no-hidden-svg-defs-opacity-zero    (error)   禁止承载 <defs>/<filter> 的 <svg> 设 opacity-0 / 0x0 / display:none
 *   5. no-whole-window-clear-glass        (error)   禁止将主窗/浮窗映射为 Clear 透字玻璃风格
 *   6. no-unconditional-set-theme-override (error)  禁止不检查 follow_system 直接调用 window.set_theme(Some(...))
 *   7. no-low-contrast-disabled-opacity   (error)   禁止交互控件使用 disabled:opacity-40/45/50 或文字容器滥用 opacity-40/45
 *   8. no-inline-color-scheme-override    (error)   禁止在 .svelte 组件内硬编码 color-scheme: 覆写三主题根配置
 *   9. no-process-task-id-in-comments     (error)   禁止源码注释泄漏临时开发批次、任务或工位标号
 *  10. no-svelte-deprecated-syntax        (error)   禁止已弃用的 Svelte 4 / Svelte 5.63 旧模板与脚本语法
 *  11. no-deprecated-web-node-api         (error)   禁止已弃用的 Web / Node.js / MediaQueryList 遗留 API
 *  12. no-deprecated-vite-config          (error)   禁止 Vite 8 已弃用的 rollupOptions / esbuildOptions / server.hmr 传输键
 *  13. no-business-localstorage               (error)   禁止 apps/studio/src 除 boot-hint.ts 外的生产源码访问 localStorage/sessionStorage
 *  14. no-legacy-svg-displacement-portal      (error)   禁止 apps/studio/src/components/ 重新引入 <feDisplacementMap 或 filter: url(#mm3a-lens-
 *  15. no-direct-tauri-api-outside-transport  (error)   禁止 transport 网关外直接引用 @tauri-apps/api/* 或 __TAURI_INTERNALS__
 *  16. no-raw-transport-in-ui-components      (error)   禁止 .svelte 视图层直调 .getTransport() 或从 transport 导入 normalizeCommandError
 *  17. no-gl-sync-stall-in-render-loop        (error)   禁止 WebGL 渲染热路径调用 gl.getError()/readPixels()/finish()
 *  18. no-svg-blur-filter-in-hot-chart        (error)   禁止高频图表/电平表组件使用 <feGaussianBlur / <feDropShadow
 *  19. no-untracked-effect-reflow-loop        (error)   禁止 $effect 内未包裹 untrack 的同步布局回流读写循环
 *  20. no-unbounded-component-bloat           (error)   限制 .svelte <script> 逻辑行数（>320L error / >220L warn，存量严格只减不增）
 *  21. no-descender-clip-leading-none         (error)   禁止同一 class 混用 truncate/overflow-hidden 与 leading-none（避免裁切字母下伸部）
 *  22. no-uncontrolled-focus-within-ring      (warning) 提示将 :focus-within 可见聚焦环收敛为 :has(:focus-visible)
 *  23. no-ungated-hover-transform             (warning) 提示将 CSS :hover 位移/缩放包裹于 @media (hover: hover)
 *
 * 显式白名单注释协议（必须给出明确规则 ID 与括号内非空理由，仅作用于同行或下一行）：
 *   CSS/JS/TS/Rust: /* arch-guard-ignore: <ruleId> (<reason>) *\/ 或 // arch-guard-ignore: <ruleId> (<reason>)
 *   Svelte HTML:    <!-- arch-guard-ignore: <ruleId> (<reason>) -->
 */

import { existsSync, readdirSync, readFileSync, statSync } from 'node:fs';
import { extname, join, relative, resolve, sep } from 'node:path';
import { performance } from 'node:perf_hooks';
import process from 'node:process';
import { fileURLToPath } from 'node:url';

const __filename = fileURLToPath(import.meta.url);
const __dirname = resolve(__filename, '..');
const DEFAULT_ROOT_DIR = resolve(__dirname, '..');

export const RULE_DEFINITIONS = [
  {
    id: 'tw4-double-transform',
    severity: 'error',
    summary: '禁止 Tailwind v4 translate/scale/rotate 工具类与手写 CSS transform 同轴双重叠加',
  },
  {
    id: 'no-transition-all',
    severity: 'error',
    summary: '禁止使用 transition-all 或 CSS transition: all',
  },
  {
    id: 'no-wkwebview-backdrop-svg-url',
    severity: 'error',
    summary: '禁止使用 backdrop-filter: url(#...)（macOS 27 WKWebView 静默忽略）',
  },
  {
    id: 'no-hidden-svg-defs-opacity-zero',
    severity: 'error',
    summary: '禁止对承载 <defs>/<filter> 的 <svg> 设置 opacity-0 / 0x0 / display:none',
  },
  {
    id: 'no-whole-window-clear-glass',
    severity: 'error',
    summary: '禁止在原生玻璃桥接中将整窗映射为 Clear 透字风格',
  },
  {
    id: 'no-unconditional-set-theme-override',
    severity: 'error',
    summary: '禁止不检查 follow_system 直接调用 set_theme(Some(...)) 污染 NSWindow.appearance',
  },
  {
    id: 'no-low-contrast-disabled-opacity',
    severity: 'error',
    summary: '禁止交互控件使用 disabled:opacity-40/45/50 或非装饰元素滥用 opacity-40/45',
  },
  {
    id: 'no-inline-color-scheme-override',
    severity: 'error',
    summary: '禁止在 .svelte 组件内硬编码 color-scheme: 覆写三主题根配置',
  },
  {
    id: 'no-process-task-id-in-comments',
    severity: 'error',
    summary: '禁止源码注释泄漏临时开发批次、任务或工位标号',
  },
  {
    id: 'no-svelte-deprecated-syntax',
    severity: 'error',
    summary:
      '禁止已弃用的 Svelte 4 与 Svelte 5.63 旧模板/脚本语法（{@const}、on:、class:、export let 等）',
  },
  {
    id: 'no-deprecated-web-node-api',
    severity: 'error',
    summary: '禁止已弃用的 Web / Node.js / MediaQueryList 遗留 API',
  },
  {
    id: 'no-deprecated-vite-config',
    severity: 'error',
    summary: '禁止 Vite 8 已弃用的 rollupOptions、esbuildOptions 与 server.hmr 网络键',
  },
  {
    id: 'no-business-localstorage',
    severity: 'error',
    summary:
      '禁止 apps/studio/src 生产源码（boot-hint.ts 除外）直接访问 localStorage 或 sessionStorage',
  },
  {
    id: 'no-legacy-svg-displacement-portal',
    severity: 'error',
    summary:
      '禁止 apps/studio/src/components/ 重新引入 <feDisplacementMap 或 filter: url(#mm3a-lens- 旧 SVG 折射滤镜',
  },
  {
    id: 'no-direct-tauri-api-outside-transport',
    severity: 'error',
    summary:
      '禁止 apps/studio/src 除 lib/transport*.ts、lib/dev/** 与测试外直接引用 @tauri-apps/api/* 或 __TAURI_INTERNALS__',
  },
  {
    id: 'no-raw-transport-in-ui-components',
    severity: 'error',
    summary: '禁止 .svelte UI 组件直调 .getTransport() 或从 transport 导入 normalizeCommandError',
  },
  {
    id: 'no-gl-sync-stall-in-render-loop',
    severity: 'error',
    summary: '禁止渲染热路径与 rAF 回调内调用 gl.getError()/gl.readPixels()/gl.finish() 同步屏障',
  },
  {
    id: 'no-svg-blur-filter-in-hot-chart',
    severity: 'error',
    summary:
      '禁止高频图表与电平表组件（EqFrequencyChart/VuMeter/MiniCurveSparkline）使用 <feGaussianBlur 或 <feDropShadow',
  },
  {
    id: 'no-untracked-effect-reflow-loop',
    severity: 'error',
    summary: '禁止在 .svelte $effect 块内未经 untrack 同步读取布局属性并写回状态触发回流循环',
  },
  {
    id: 'no-unbounded-component-bloat',
    severity: 'error',
    summary:
      '限制单个 .svelte 文件 <script> 行数（>320L error / >220L warn，存量按只减不增上限收敛）',
  },
  {
    id: 'no-descender-clip-leading-none',
    severity: 'error',
    summary:
      '禁止在同一 class 中混用 truncate / overflow-hidden 与 leading-none，避免裁切 g/p/q/y/j 等拉丁字母下伸部',
  },
  {
    id: 'no-uncontrolled-focus-within-ring',
    severity: 'warning',
    summary: '建议使用 :has(:focus-visible) 替代未受控的 :focus-within 可见聚焦边框',
  },
  {
    id: 'no-ungated-hover-transform',
    severity: 'warning',
    summary: '建议将 CSS :hover transform 动效门控于 @media (hover: hover) and (pointer: fine)',
  },
];

const KNOWN_RULE_IDS = new Set(RULE_DEFINITIONS.map((r) => r.id));

function toPosix(p) {
  return p.split(sep).join('/');
}

// 大文件内多次按偏移反查行号（CSS 规则、Svelte 标签、JS 词法扫描）若每次 O(N) 线性扫描，
// 在 1,900+ 行 TS/Svelte 上会退化为 O(N^2) 并击穿全仓扫描耗时门禁；用 4 槽 MRU 换行索引表 + 二分降至 O(log L)。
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

function collectFiles(
  dir,
  extensions,
  ignoreDirNames = new Set(['node_modules', 'dist', 'target']),
) {
  if (!existsSync(dir) || !statSync(dir).isDirectory()) return [];
  const results = [];
  const stack = [dir];
  while (stack.length > 0) {
    const current = stack.pop();
    for (const entry of readdirSync(current, { withFileTypes: true })) {
      if (entry.isDirectory()) {
        if (!ignoreDirNames.has(entry.name)) {
          stack.push(join(current, entry.name));
        }
      } else if (entry.isFile() && extensions.has(extname(entry.name).toLowerCase())) {
        results.push(join(current, entry.name));
      }
    }
  }
  return results.sort();
}

/**
 * 解析文件内全部合法的 `arch-guard-ignore: <ruleId> (<reason>)` 行号白名单。
 * 无理由或未知 ruleId 一律忽略，杜绝静默绕过。
 */
export function parseSuppressions(content) {
  const suppressions = new Map();
  if (!/arch-guard-ignore/i.test(content)) return suppressions;
  const pattern =
    /(?:\/\*|\/\/|<!--)\s*arch-guard-ignore:\s*([a-z0-9-]+)\s*\(([^)\n]+)\)\s*(?:\*\/|-->)?/gi;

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
      // 同时覆盖紧随其后的首个非空行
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

/** 行号保持的 CSS 注释剥离 */
export function stripCssComments(css) {
  return css.replace(/\/\*[\s\S]*?\*\//g, (m) => m.replace(/[^\n]/g, ' '));
}

/** 行号保持的 HTML/Svelte 注释剥离 */
function stripHtmlComments(src) {
  return src.replace(/<!--[\s\S]*?-->/g, (m) => m.replace(/[^\n]/g, ' '));
}

/** 行号保持的 Rust 注释剥离（支持嵌套块注释与字符串字面量） */
export function stripRustComments(src) {
  const out = [];
  const n = src.length;
  let i = 0;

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
          out.push(src[i] === '\n' ? '\n' : ' ');
          i += 1;
        }
      }
      continue;
    }

    // 原始字符串 r#"..."# / c"..." / br#"..."#
    if (
      (ch === 'r' || ch === 'b' || ch === 'c') &&
      (next === '"' || next === '#' || next === 'r')
    ) {
      const rawMatch = src.slice(i).match(/^(?:b?r|c)(#*)"/);
      if (rawMatch) {
        const prefixLen = rawMatch[0].length;
        const hashes = rawMatch[1];
        const closing = `"${hashes}`;
        for (let k = 0; k < prefixLen; k += 1) {
          out.push(src[i + k]);
        }
        i += prefixLen;
        while (i < n) {
          if (src.startsWith(closing, i)) {
            for (let k = 0; k < closing.length; k += 1) {
              out.push(src[i + k]);
            }
            i += closing.length;
            break;
          }
          out.push(src[i]);
          i += 1;
        }
        continue;
      }
    }

    // 普通字符串
    if (ch === '"') {
      out.push(ch);
      i += 1;
      while (i < n) {
        const c = src[i];
        out.push(c);
        i += 1;
        if (c === '\\' && i < n) {
          out.push(src[i]);
          i += 1;
        } else if (c === '"') {
          break;
        }
      }
      continue;
    }

    out.push(ch);
    i += 1;
  }

  return out.join('');
}

/**
 * 行号保持地将 Rust `#[cfg(test)]` 修饰的块（如 `mod tests { ... }` 或测试函数）替换为空白，
 * 确保仅对生产代码执行原生玻璃与主题红线门禁。
 */
export function stripRustTestBlocks(commentStrippedRust) {
  const chars = [...commentStrippedRust];
  const re = /#\[cfg\(\s*test\s*\)\]/g;

  for (const match of commentStrippedRust.matchAll(re)) {
    let idx = match.index + match[0].length;
    const n = commentStrippedRust.length;
    // 跳过属性后的其他属性（如 #[allow(...)]）和空白
    while (idx < n) {
      while (idx < n && /\s/.test(commentStrippedRust[idx])) idx += 1;
      if (commentStrippedRust[idx] === '#' && commentStrippedRust[idx + 1] === '[') {
        let b = 0;
        while (idx < n) {
          if (commentStrippedRust[idx] === '[') b += 1;
          else if (commentStrippedRust[idx] === ']') {
            b -= 1;
            if (b === 0) {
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

    // 找到紧随其后的首个 `{` 或 `;`
    while (idx < n && commentStrippedRust[idx] !== '{' && commentStrippedRust[idx] !== ';') {
      idx += 1;
    }
    if (idx >= n) break;

    if (commentStrippedRust[idx] === ';') {
      for (let k = match.index; k <= idx; k += 1) {
        if (chars[k] !== '\n') chars[k] = ' ';
      }
      continue;
    }

    // 匹配花括号块
    let depth = 0;
    let end = idx;
    let inString = false;
    while (end < n) {
      const c = commentStrippedRust[end];
      if (inString) {
        if (c === '\\') {
          end += 2;
          continue;
        }
        if (c === '"') inString = false;
        end += 1;
        continue;
      }
      if (c === '"') {
        inString = true;
        end += 1;
        continue;
      }
      if (c === '{') depth += 1;
      else if (c === '}') {
        depth -= 1;
        if (depth === 0) {
          end += 1;
          break;
        }
      }
      end += 1;
    }

    for (let k = match.index; k < end; k += 1) {
      if (chars[k] !== '\n') chars[k] = ' ';
    }
  }

  return chars.join('');
}

/**
 * 解析 CSS 规则列表（支持嵌套 @media / @supports / @keyframes），保留精确行号与上下文。
 */
export function parseCssRules(cssText, baseLineOffset = 0) {
  const clean = stripCssComments(cssText);
  const rules = [];
  const keyframes = new Map();
  const n = clean.length;

  function parseBlock(startIndex, endIndex, context) {
    let i = startIndex;
    while (i < endIndex) {
      while (i < endIndex && /[\s;]/.test(clean[i])) i += 1;
      if (i >= endIndex) break;

      const headerStart = i;
      let braceIdx = -1;
      let semiIdx = -1;
      let quote = null;
      let parenDepth = 0;

      while (i < endIndex) {
        const ch = clean[i];
        if (quote) {
          if (ch === '\\') {
            i += 2;
            continue;
          }
          if (ch === quote) quote = null;
          i += 1;
          continue;
        }
        if (ch === '"' || ch === "'") {
          quote = ch;
          i += 1;
          continue;
        }
        if (ch === '(') parenDepth += 1;
        else if (ch === ')' && parenDepth > 0) parenDepth -= 1;
        else if (ch === '{' && parenDepth === 0) {
          braceIdx = i;
          break;
        } else if (ch === ';' && parenDepth === 0) {
          semiIdx = i;
          break;
        }
        i += 1;
      }

      if (semiIdx !== -1 && braceIdx === -1) {
        i = semiIdx + 1;
        continue;
      }
      if (braceIdx === -1) break;

      // 寻找匹配的 `}`
      let depth = 1;
      let j = braceIdx + 1;
      quote = null;
      while (j < endIndex && depth > 0) {
        const ch = clean[j];
        if (quote) {
          if (ch === '\\') {
            j += 2;
            continue;
          }
          if (ch === quote) quote = null;
          j += 1;
          continue;
        }
        if (ch === '"' || ch === "'") {
          quote = ch;
          j += 1;
          continue;
        }
        if (ch === '{') depth += 1;
        else if (ch === '}') depth -= 1;
        j += 1;
      }

      const bodyStart = braceIdx + 1;
      const bodyEnd = j - 1;
      const header = clean.slice(headerStart, braceIdx).trim();
      const headerLine = baseLineOffset + lineNumberAt(clean, headerStart);

      if (header.startsWith('@')) {
        const kfMatch = header.match(/^@(?:-webkit-)?keyframes\s+([a-zA-Z0-9_-]+)/i);
        if (kfMatch) {
          const kfName = kfMatch[1];
          const kfBody = clean.slice(bodyStart, bodyEnd);
          const ops = extractTransformOpsFromText(kfBody);
          keyframes.set(kfName, { ops, line: headerLine });
        } else if (/^@(?:media|supports|layer|container)\b/i.test(header)) {
          const nextCtx = {
            hoverMedia:
              context.hoverMedia ||
              (/^@media\b/i.test(header) && /\bhover\s*:\s*hover\b/i.test(header)),
            reducedMotion:
              context.reducedMotion ||
              (/^@media\b/i.test(header) &&
                /\bprefers-reduced-motion\s*:\s*reduce\b/i.test(header)),
          };
          parseBlock(bodyStart, bodyEnd, nextCtx);
        }
      } else {
        const bodyText = clean.slice(bodyStart, bodyEnd);
        const declarations = parseCssDeclarations(
          bodyText,
          baseLineOffset + lineNumberAt(clean, bodyStart) - 1,
        );
        rules.push({
          selector: header.replace(/\s+/g, ' ').trim(),
          line: headerLine,
          declarations,
          inHoverMedia: context.hoverMedia,
          inReducedMotion: context.reducedMotion,
        });
      }

      i = j;
    }
  }

  parseBlock(0, n, { hoverMedia: false, reducedMotion: false });
  return { rules, keyframes };
}

function parseCssDeclarations(bodyText, lineOffset) {
  const declarations = [];
  const n = bodyText.length;
  let i = 0;

  while (i < n) {
    while (i < n && /[\s;]/.test(bodyText[i])) i += 1;
    if (i >= n) break;

    const start = i;
    let quote = null;
    let parenDepth = 0;
    while (i < n) {
      const ch = bodyText[i];
      if (quote) {
        if (ch === '\\') {
          i += 2;
          continue;
        }
        if (ch === quote) quote = null;
        i += 1;
        continue;
      }
      if (ch === '"' || ch === "'") {
        quote = ch;
        i += 1;
        continue;
      }
      if (ch === '(') parenDepth += 1;
      else if (ch === ')' && parenDepth > 0) parenDepth -= 1;
      else if (ch === ';' && parenDepth === 0) break;
      i += 1;
    }

    const raw = bodyText.slice(start, i).trim();
    const colonIdx = raw.indexOf(':');
    if (colonIdx > 0) {
      const prop = raw.slice(0, colonIdx).trim().toLowerCase();
      const value = raw.slice(colonIdx + 1).trim();
      const line = lineOffset + lineNumberAt(bodyText, start);
      declarations.push({ prop, value, line, raw });
    }
    i += 1;
  }

  return declarations;
}

function extractTransformOpsFromText(val) {
  const ops = new Set();
  if (/\btranslate(?:3d|X|Y|Z)?\s*\(/i.test(val)) ops.add('translate');
  if (/\bscale(?:3d|X|Y|Z)?\s*\(/i.test(val)) ops.add('scale');
  if (/\brotate(?:3d|X|Y|Z)?\s*\(/i.test(val)) ops.add('rotate');
  return ops;
}

/**
 * 从 CSS 选择器列表提取每个选择器的目标（最右侧复合选择器）类名；
 * 跳过指向伪元素（如 `::-webkit-slider-thumb` / `::before`）的选择器，避免误伤宿主元素。
 */
function extractSubjectClasses(selectorList) {
  const classes = new Set();
  for (const part of selectorList.split(',')) {
    const trimmed = part.trim();
    if (!trimmed) continue;
    // 去掉 :global(...) 外壳保留内部
    const normalized = trimmed.replace(/:global\(([^)]+)\)/g, '$1');
    const segments = normalized.split(/[\s>+~]+/);
    const leaf = segments[segments.length - 1] ?? '';
    if (/::(?:before|after|-webkit-|-moz-|placeholder|backdrop)/i.test(leaf)) continue;
    for (const match of leaf.matchAll(/\.([a-zA-Z_-][a-zA-Z0-9_-]*)/g)) {
      classes.add(match[1]);
    }
  }
  return [...classes];
}

/**
 * 平衡括号与引号的 Svelte 模板开标签扫描器（正确处理嵌套 `{...}` 与模板字符串 `${...}`）。
 */
export function scanSvelteOpenTags(source) {
  const masked = stripHtmlComments(
    source
      .replace(/<script\b[^>]*>[\s\S]*?<\/script>/gi, (m) => m.replace(/[^\n]/g, ' '))
      .replace(/<style\b[^>]*>[\s\S]*?<\/style>/gi, (m) => m.replace(/[^\n]/g, ' ')),
  );

  const tags = [];
  const n = masked.length;
  let i = 0;

  while (i < n) {
    if (masked[i] === '<' && /[a-zA-Z]/.test(masked[i + 1] ?? '')) {
      const start = i;
      let j = i + 1;
      while (j < n && /[a-zA-Z0-9_.:-]/.test(masked[j])) j += 1;
      const tagName = masked.slice(i + 1, j);

      let braceDepth = 0;
      let quote = null;
      while (j < n) {
        const ch = masked[j];
        if (quote) {
          if (ch === '\\') {
            j += 2;
            continue;
          }
          if (quote === '`' && ch === '$' && masked[j + 1] === '{') {
            // 进入模板字面量插值，临时切出 quote 状态直到对应 `}`
            j += 2;
            let innerDepth = 1;
            let innerQuote = null;
            while (j < n && innerDepth > 0) {
              const ic = masked[j];
              if (innerQuote) {
                if (ic === '\\') {
                  j += 2;
                  continue;
                }
                if (ic === innerQuote) innerQuote = null;
                j += 1;
                continue;
              }
              if (ic === '"' || ic === "'" || ic === '`') {
                innerQuote = ic;
                j += 1;
                continue;
              }
              if (ic === '{') innerDepth += 1;
              else if (ic === '}') innerDepth -= 1;
              j += 1;
            }
            continue;
          }
          if (ch === quote) quote = null;
          j += 1;
          continue;
        }
        if (ch === '"' || ch === "'" || ch === '`') {
          quote = ch;
          j += 1;
          continue;
        }
        if (ch === '{') {
          braceDepth += 1;
          j += 1;
          continue;
        }
        if (ch === '}') {
          if (braceDepth > 0) braceDepth -= 1;
          j += 1;
          continue;
        }
        if (ch === '>' && braceDepth === 0) {
          const raw = masked.slice(start, j + 1);
          const attrs = masked.slice(start + 1 + tagName.length, j);
          const line = lineNumberAt(masked, start);
          tags.push({
            tagName,
            raw,
            attrs,
            line,
            start,
            end: j + 1,
            selfClosing: raw.endsWith('/>'),
          });
          j += 1;
          break;
        }
        j += 1;
      }
      i = j;
    } else {
      i += 1;
    }
  }

  return { tags, masked };
}

/** 从 Svelte 标签属性中提取 class 相关字符串（兼容 class="..." / class={`...`} / class={[...]} / class:name） */
function extractClassAttrText(attrs) {
  const chunks = [];
  const n = attrs.length;
  let i = 0;

  while (i < n) {
    // 匹配 class:foo=...
    const directiveMatch = attrs.slice(i).match(/^(?:^|\s)class:([a-zA-Z_-][a-zA-Z0-9_-]*)/);
    if (directiveMatch) {
      chunks.push(directiveMatch[1]);
      i += directiveMatch[0].length;
      continue;
    }

    // 匹配 class=
    const classMatch = attrs.slice(i).match(/^(?:^|\s)class\s*=\s*/);
    if (classMatch) {
      i += classMatch[0].length;
      const start = i;
      const ch = attrs[i];
      if (ch === '"' || ch === "'") {
        i += 1;
        while (i < n && attrs[i] !== ch) {
          if (attrs[i] === '\\') i += 2;
          else i += 1;
        }
        chunks.push(attrs.slice(start + 1, i));
        i += 1;
      } else if (ch === '{') {
        let depth = 0;
        let quote = null;
        while (i < n) {
          const c = attrs[i];
          if (quote) {
            if (c === '\\') {
              i += 2;
              continue;
            }
            if (c === quote) quote = null;
            i += 1;
            continue;
          }
          if (c === '"' || c === "'" || c === '`') {
            quote = c;
            i += 1;
            continue;
          }
          if (c === '{') depth += 1;
          else if (c === '}') {
            depth -= 1;
            if (depth === 0) {
              i += 1;
              break;
            }
          }
          i += 1;
        }
        chunks.push(attrs.slice(start, i));
      }
      continue;
    }

    i += 1;
  }

  return chunks.join(' ');
}

function extractTailwindTransformOps(classText) {
  const ops = new Set();
  if (/(?:^|[\s"'`:![])-?translate-(?:x|y|z|full|px|\d|\[)/i.test(classText)) {
    ops.add('translate');
  }
  if (/(?:^|[\s"'`:![])-?scale-(?:x|y|z|\d|\[)/i.test(classText)) {
    ops.add('scale');
  }
  if (/(?:^|[\s"'`:![])-?rotate-(?:x|y|z|\d|\[)/i.test(classText)) {
    ops.add('rotate');
  }
  return ops;
}

function extractSvelteStyleBlocks(source) {
  const blocks = [];
  const re = /<style\b[^>]*>([\s\S]*?)<\/style>/gi;
  for (const match of source.matchAll(re)) {
    const contentStart = match.index + match[0].indexOf('>') + 1;
    const baseLineOffset = lineNumberAt(source, contentStart) - 1;
    blocks.push({ content: match[1], baseLineOffset });
  }
  return blocks;
}

/**
 * 收集全部 CSS 规则的 transform 映射表与基础规则检查（Rules 1C, 2, 3, 8, 9, 10）。
 */
function auditCssRules({ rules, keyframes, relFile, lines, suppressions, isSvelteFile, record }) {
  const classTransformRules = new Map();

  for (const rule of rules) {
    const subjectClasses = extractSubjectClasses(rule.selector);
    const declOps = new Map();
    const standaloneProps = new Set();

    for (const decl of rule.declarations) {
      // Rule 2: no-transition-all
      if (
        (decl.prop === 'transition' || decl.prop === 'transition-property') &&
        /(?:^|[\s,])all(?=$|[\s,])/i.test(decl.value)
      ) {
        record({
          ruleId: 'no-transition-all',
          file: relFile,
          line: decl.line,
          snippet: lineSnippet(lines, decl.line),
          reason: `CSS 使用了 \`${decl.prop}: ${decl.value}\`，会触发隐式属性过渡、重排与闪烁`,
          fixHint:
            '显式列出需要过渡的属性（如 `transition-property: transform, opacity, background-color, border-color;`）。',
          suppressions,
        });
      }

      // Rule 3: no-wkwebview-backdrop-svg-url
      if (
        (decl.prop === 'backdrop-filter' || decl.prop === '-webkit-backdrop-filter') &&
        /\burl\s*\(/i.test(decl.value)
      ) {
        record({
          ruleId: 'no-wkwebview-backdrop-svg-url',
          file: relFile,
          line: decl.line,
          snippet: lineSnippet(lines, decl.line),
          reason: `CSS 在 \`${decl.prop}\` 中引用了 \`url(...)\`，macOS 27 WKWebView 会静默忽略 SVG backdrop-filter`,
          fixHint:
            '改用纯 CSS `backdrop-filter: blur(...) saturate(...)`，或配合 Portal-Mirror 层与标准 `filter: url(#...)`。',
          suppressions,
        });
      }

      // Rule 8: no-inline-color-scheme-override (仅限 .svelte 组件内部)
      if (isSvelteFile && decl.prop === 'color-scheme') {
        record({
          ruleId: 'no-inline-color-scheme-override',
          file: relFile,
          line: decl.line,
          snippet: lineSnippet(lines, decl.line),
          reason: '在组件 `<style>` 中硬编码 `color-scheme` 会破坏三主题根配置与跟随系统外观切换',
          fixHint:
            '删除组件级 `color-scheme` 覆写，统一交由 `apps/studio/src/app.css` 根主题令牌控制。',
          suppressions,
        });
      }

      // Rule 14: no-legacy-svg-displacement-portal（CSS filter: url(#mm3a-lens-...)）
      if (
        relFile.startsWith('apps/studio/src/components/') &&
        (decl.prop === 'filter' || decl.prop === '-webkit-filter') &&
        /url\(\s*['"]?#mm3a-lens-/i.test(decl.value)
      ) {
        record({
          ruleId: 'no-legacy-svg-displacement-portal',
          file: relFile,
          line: decl.line,
          snippet: lineSnippet(lines, decl.line),
          reason:
            '组件样式重新引用了已下线的 SVG 透镜位移滤镜 `filter: url(#mm3a-lens-...)`，在 WKWebView 中会产生空白光栅化退化',
          fixHint:
            '改用全端同源的 WebGL2 液态玻璃折射引擎（`LiquidGlassDropletCanvas` / `LiquidGlassGlEngine`）。',
          suppressions,
        });
      }

      // 收集独立变换属性与 transform 声明，用于 Rule 1A/1C
      if (decl.prop === 'translate' && decl.value !== 'none') standaloneProps.add('translate');
      if (decl.prop === 'scale' && decl.value !== 'none') standaloneProps.add('scale');
      if (decl.prop === 'rotate' && decl.value !== 'none') standaloneProps.add('rotate');

      if (decl.prop === 'transform' && decl.value !== 'none') {
        const ops = extractTransformOpsFromText(decl.value);
        for (const op of ops) {
          declOps.set(op, decl);
        }

        // Rule 10 (warning): no-ungated-hover-transform
        if (
          /:hover\b/.test(rule.selector) &&
          !rule.inHoverMedia &&
          !rule.inReducedMotion &&
          ops.size > 0
        ) {
          record({
            ruleId: 'no-ungated-hover-transform',
            file: relFile,
            line: decl.line,
            snippet: lineSnippet(lines, decl.line),
            reason: `CSS \`:hover\` 规则 \`${rule.selector}\` 在 \`@media (hover: hover)\` 外施加了 \`transform\` 位移/缩放，触控端会产生粘滞偏移`,
            fixHint:
              '将该 `:hover` 位移/缩放规则包裹在 `@media (hover: hover) and (pointer: fine) { ... }` 中。',
            suppressions,
          });
        }
      }

      // 追踪 animation 引用的 @keyframes 变换轴
      if (decl.prop === 'animation' || decl.prop === 'animation-name') {
        for (const token of decl.value.split(/[\s,]+/)) {
          const kf = keyframes.get(token);
          if (kf) {
            for (const op of kf.ops) {
              if (!declOps.has(op)) {
                declOps.set(op, { line: decl.line, value: `@keyframes ${token}` });
              }
            }
          }
        }
      }
    }

    // Rule 1C: 同一 CSS 规则内同时使用独立 translate/scale/rotate 属性与 transform 同轴函数
    for (const op of standaloneProps) {
      if (declOps.has(op)) {
        const decl = declOps.get(op);
        record({
          ruleId: 'tw4-double-transform',
          file: relFile,
          line: decl.line,
          snippet: lineSnippet(lines, decl.line),
          reason: `同一 CSS 规则 \`${rule.selector}\` 同时声明了独立属性 \`${op}\` 与 \`transform: ${decl.value}\`，会触发同轴双重叠加`,
          fixHint: `统一只使用独立属性 \`${op}\` 或只使用 \`transform\`，避免同一变换轴被重复计算。`,
          suppressions,
        });
      }
    }

    // Rule 9 (warning): no-uncontrolled-focus-within-ring
    if (/:focus-within\b/.test(rule.selector) && !/:focus-visible\b/.test(rule.selector)) {
      const ringDecl = rule.declarations.find(
        (d) =>
          (d.prop === 'outline' && !/^(?:none|0)$/i.test(d.value)) ||
          (d.prop === 'box-shadow' && !/^none$/i.test(d.value)),
      );
      if (ringDecl) {
        record({
          ruleId: 'no-uncontrolled-focus-within-ring',
          file: relFile,
          line: rule.line,
          snippet: lineSnippet(lines, rule.line),
          reason: `选择器 \`${rule.selector}\` 使用 \`:focus-within\` 绘制可见焦点环/阴影，鼠标点击时也会误触发静态边框`,
          fixHint:
            '改用 `:has(:focus-visible)`（或直接在交互控件上用 `.studio-focus-ring` / `:focus-visible`）。',
          suppressions,
        });
      }
    }

    // 记录供 Svelte 元素交叉比对（Rule 1A）
    if (declOps.size > 0 && subjectClasses.length > 0) {
      for (const cls of subjectClasses) {
        if (!classTransformRules.has(cls)) classTransformRules.set(cls, []);
        for (const [op, decl] of declOps.entries()) {
          classTransformRules.get(cls).push({
            op,
            file: relFile,
            line: decl.line,
            value: decl.value,
            selector: rule.selector,
            lines,
            suppressions,
          });
        }
      }
    }
  }

  return classTransformRules;
}

/**
 * 扫描全部 `.svelte` 文件，执行规则 1A/1B、2、3、4、7、8。
 */
function auditSvelteFile({ fullPath, relFile, globalClassTransformRules, record }) {
  const source = readFileSync(fullPath, 'utf8');
  const lines = source.split('\n');
  const suppressions = parseSuppressions(source);

  // 先审计组件内 <style> 块，并收集组件局部 CSS transform 类
  const localClassTransformRules = new Map();
  const styleBlocks = extractSvelteStyleBlocks(source);
  for (const blk of styleBlocks) {
    const { rules, keyframes } = parseCssRules(blk.content, blk.baseLineOffset);
    const localMap = auditCssRules({
      rules,
      keyframes,
      relFile,
      lines,
      suppressions,
      isSvelteFile: true,
      record,
    });
    for (const [cls, entries] of localMap.entries()) {
      if (!localClassTransformRules.has(cls)) localClassTransformRules.set(cls, []);
      localClassTransformRules.get(cls).push(...entries);
    }
  }

  // 解析模板标签
  const { tags, masked } = scanSvelteOpenTags(source);

  // 收集同文件 <style> 里对隐藏 SVG 滤镜有害的 CSS 类（opacity:0 / display:none / 0x0）
  const hiddenSvgClasses = new Set();
  for (const blk of styleBlocks) {
    const { rules } = parseCssRules(blk.content, blk.baseLineOffset);
    for (const rule of rules) {
      let hasZeroOpacity = false;
      let hasDisplayNone = false;
      let hasZeroW = false;
      let hasZeroH = false;
      for (const d of rule.declarations) {
        if (d.prop === 'opacity' && /^0(?:\.0+)?$/.test(d.value)) hasZeroOpacity = true;
        if (d.prop === 'display' && /^none$/i.test(d.value)) hasDisplayNone = true;
        if (d.prop === 'width' && /^0(?:px|rem|em|%)?$/.test(d.value)) hasZeroW = true;
        if (d.prop === 'height' && /^0(?:px|rem|em|%)?$/.test(d.value)) hasZeroH = true;
      }
      if (hasZeroOpacity || hasDisplayNone || hasZeroW || hasZeroH) {
        for (const cls of extractSubjectClasses(rule.selector)) {
          hiddenSvgClasses.add(cls);
        }
      }
    }
  }

  // 扫描 <svg> ... </svg> 区间，检测 Rule 4 (no-hidden-svg-defs-opacity-zero)
  for (const tag of tags) {
    if (tag.tagName.toLowerCase() !== 'svg' || tag.selfClosing) continue;
    const closeIdx = masked.indexOf('</svg>', tag.end);
    if (closeIdx === -1) continue;
    const inner = masked.slice(tag.end, closeIdx);
    if (!/<(?:defs|filter)\b/i.test(inner)) continue;

    const classText = extractClassAttrText(tag.attrs);
    const hasOpacityZeroClass = /(?:^|[\s"'`:!])opacity-0(?=$|[\s"'`\]])/.test(classText);
    const hasHiddenClass = /(?:^|[\s"'`:!])hidden(?=$|[\s"'`\]])/.test(classText);
    const hasZeroSizeClass =
      /(?:^|[\s"'`:!])w-0(?=$|[\s"'`\]])/.test(classText) ||
      /(?:^|[\s"'`:!])h-0(?=$|[\s"'`\]])/.test(classText);
    const hasZeroSizeAttr =
      /\bwidth\s*=\s*(?:"0"|'0'|\{\s*0\s*\})/.test(tag.attrs) ||
      /\bheight\s*=\s*(?:"0"|'0'|\{\s*0\s*\})/.test(tag.attrs);
    const hasInlineOpacityZero =
      /\bstyle:opacity\s*=\s*\{\s*0\s*\}/.test(tag.attrs) ||
      /\bstyle\s*=[\s\S]*?(?<![-\w])opacity\s*:\s*0(?:\.0+)?(?=[;\s"'`]|$)/.test(tag.attrs);
    const hasInlineDisplayNone = /\bstyle\s*=[\s\S]*?(?<![-\w])display\s*:\s*none\b/i.test(
      tag.attrs,
    );

    const classTokens = classText.match(/[a-zA-Z_-][a-zA-Z0-9_-]*/g) ?? [];
    const badStyleClass = classTokens.find((t) => hiddenSvgClasses.has(t));

    if (
      hasOpacityZeroClass ||
      hasHiddenClass ||
      hasZeroSizeClass ||
      hasZeroSizeAttr ||
      hasInlineOpacityZero ||
      hasInlineDisplayNone ||
      badStyleClass
    ) {
      record({
        ruleId: 'no-hidden-svg-defs-opacity-zero',
        file: relFile,
        line: tag.line,
        snippet: lineSnippet(lines, tag.line),
        reason:
          '承载 `<defs>`/`<filter>` 的 `<svg>` 设置了 `opacity: 0` / `0×0` / `display: none`，WKWebView 会跳过内部 `<feImage>` 解码导致滤镜失效',
        fixHint:
          '改为 `width="1" height="1"` 并通过 `position: fixed; left: -9999px; top: -9999px; pointer-events: none;` 屏幕外定位隐藏。',
        suppressions,
      });
    }
  }

  // 逐标签检查 Rules 1A, 1B, 2, 3, 7, 8 与 Svelte 弃用指令
  const reportedCssCrossConflicts = new Set();

  auditSvelteDeprecatedSyntax({ source, masked, tags, relFile, lines, suppressions, record });
  auditSvelteDecouplingAndPerf({ source, masked, tags, relFile, lines, suppressions, record });

  for (const tag of tags) {
    const classText = extractClassAttrText(tag.attrs);

    // Rule 2: Tailwind transition-all
    if (/(?:^|[\s"'`:![])(?:[a-z0-9-]+:)*transition-all(?=$|[\s"'`\]])/.test(classText)) {
      record({
        ruleId: 'no-transition-all',
        file: relFile,
        line: tag.line,
        snippet: lineSnippet(lines, tag.line),
        reason: `元素 \`<${tag.tagName}>\` 使用了 \`transition-all\`，会触发隐式全属性过渡导致重排与抖动`,
        fixHint:
          '改用精确过渡类（如 `transition-colors`、`transition-transform`、`transition-[transform,opacity]`）。',
        suppressions,
      });
    }

    // Rule 3: inline backdrop-filter: url(...)
    if (
      /(?:-webkit-)?backdrop-filter\s*:\s*[^;}"'`]*url\s*\(/i.test(tag.attrs) ||
      /style:(?:-webkit-)?backdrop-filter\s*=[\s\S]*?url\s*\(/i.test(tag.attrs)
    ) {
      record({
        ruleId: 'no-wkwebview-backdrop-svg-url',
        file: relFile,
        line: tag.line,
        snippet: lineSnippet(lines, tag.line),
        reason: `元素 \`<${tag.tagName}>\` 在内联 \`backdrop-filter\` 中使用了 \`url(...)\`，macOS 27 WKWebView 会静默忽略`,
        fixHint: '改用纯 CSS `backdrop-filter: blur(...) saturate(...)`，勿直接传入 SVG 滤镜 URL。',
        suppressions,
      });
    }

    // Rule 14: no-legacy-svg-displacement-portal（仅约束 apps/studio/src/components/）
    if (relFile.startsWith('apps/studio/src/components/')) {
      if (tag.tagName.toLowerCase() === 'fedisplacementmap') {
        record({
          ruleId: 'no-legacy-svg-displacement-portal',
          file: relFile,
          line: tag.line,
          snippet: lineSnippet(lines, tag.line),
          reason:
            '组件模板重新引入了已下线的 `<feDisplacementMap>` SVG 位移滤镜，会导致 WebKit/WKWebView 光学退化',
          fixHint:
            '改用全端同源的 WebGL2 液态玻璃折射引擎（`LiquidGlassDropletCanvas` / `LiquidGlassGlEngine`）。',
          suppressions,
        });
      }
      if (
        /(?<![-\w])(?:-webkit-)?filter\s*:\s*[^;}"']*url\(\s*['"]?#mm3a-lens-/i.test(tag.attrs) ||
        /style:(?:-webkit-)?filter\s*=[\s\S]*?url\(\s*['"]?#mm3a-lens-/i.test(tag.attrs)
      ) {
        record({
          ruleId: 'no-legacy-svg-displacement-portal',
          file: relFile,
          line: tag.line,
          snippet: lineSnippet(lines, tag.line),
          reason: `元素 \`<${tag.tagName}>\` 内联引用了已下线的 SVG 透镜位移滤镜 \`filter: url(#mm3a-lens-...)\``,
          fixHint:
            '改用全端同源的 WebGL2 液态玻璃折射引擎（`LiquidGlassDropletCanvas` / `LiquidGlassGlEngine`）。',
          suppressions,
        });
      }
    }

    // Rule 8: inline style color-scheme override
    if (
      /\bstyle:color-scheme\b/i.test(tag.attrs) ||
      /\bstyle\s*=[\s\S]*?(?<![-\w])color-scheme\s*:/i.test(tag.attrs)
    ) {
      record({
        ruleId: 'no-inline-color-scheme-override',
        file: relFile,
        line: tag.line,
        snippet: lineSnippet(lines, tag.line),
        reason: `元素 \`<${tag.tagName}>\` 内联硬编码了 \`color-scheme:\`，会覆写三主题根配置`,
        fixHint: '移除组件内联 `color-scheme`，统一由 `:root[data-theme=...]` 管理明暗配色方案。',
        suppressions,
      });
    }

    // Rule 7: no-low-contrast-disabled-opacity
    const disabledOpacityMatch = classText.match(
      /(?:^|[\s"'`:![])((?:[a-z0-9-]+:)*disabled:opacity-(?:[0-5]?\d|60))(?=$|[\s"'`\]])/,
    );
    if (disabledOpacityMatch) {
      record({
        ruleId: 'no-low-contrast-disabled-opacity',
        file: relFile,
        line: tag.line,
        snippet: lineSnippet(lines, tag.line),
        reason: `元素 \`<${tag.tagName}>\` 使用了低对比度禁用态 \`${disabledOpacityMatch[1]}\`，在液态玻璃与暗黑主题下文字难以辨认`,
        fixHint:
          '改用语义禁用原语 `.studio-disabled-surface` / `.studio-disabled-accent` / `.studio-disabled-input` 或 `text-studio-disabled`。',
        suppressions,
      });
    } else {
      const lowOpacityMatch = classText.match(
        /(?:^|[\s"'`:![])((?:[a-z0-9-]+:)*opacity-(?:40|45))(?=$|[\s"'`\]])/,
      );
      const isDecorative =
        /\baria-hidden\s*=\s*(?:"true"|'true'|\{\s*true\s*\})/.test(tag.attrs) ||
        /(?:^|[\s"'`:!])pointer-events-none(?=$|[\s"'`\]])/.test(classText) ||
        /(?:^|[\s"'`:!])blur-/.test(classText);
      if (lowOpacityMatch && !isDecorative) {
        record({
          ruleId: 'no-low-contrast-disabled-opacity',
          file: relFile,
          line: tag.line,
          snippet: lineSnippet(lines, tag.line),
          reason: `非装饰元素 \`<${tag.tagName}>\` 使用了低对比度 \`${lowOpacityMatch[1]}\`，会造成玻璃浮窗或暗色主题文字发灰不可读`,
          fixHint:
            '改用明确的高对比度语义色令牌（`text-studio-muted` / `text-studio-disabled` / `--lg-ink-disabled`），勿用半透明压暗整块文字。',
          suppressions,
        });
      }
    }

    // Rule 21: no-descender-clip-leading-none（避免 truncate/overflow-hidden + leading-none 裁切字母下伸部）
    const clipTokenMatch = classText.match(
      /(?:^|[\s"'`:![])((?:[a-z0-9-]+:)*(?:truncate|overflow-hidden))(?=$|[\s"'`\]])/,
    );
    const tightLeadingMatch = classText.match(
      /(?:^|[\s"'`:![])((?:[a-z0-9-]+:)*(?:leading-none|leading-\[1(?:\.0+)?\]))(?=$|[\s"'`\]])/,
    );
    if (clipTokenMatch && tightLeadingMatch) {
      record({
        ruleId: 'no-descender-clip-leading-none',
        file: relFile,
        line: tag.line,
        snippet: lineSnippet(lines, tag.line),
        reason: `元素 \`<${tag.tagName}>\` 同时使用了裁剪类 \`${clipTokenMatch[1]}\` 与紧行高 \`${tightLeadingMatch[1]}\`，会截断 g/p/q/y/j 等拉丁字母下伸部`,
        fixHint:
          '将 `leading-none`（或 `leading-[1]`）替换为 `leading-snug` 或 `leading-tight` / 显式足够行高（如 `leading-4`），保持外层胶囊高度不变。',
        suppressions,
      });
    }

    // Rule 1A & 1B: tw4-double-transform
    const twOps = extractTailwindTransformOps(classText);
    if (twOps.size > 0) {
      // 1B: 同元素内联 style:transform / style="...transform:..."
      const inlineTransformVal =
        tag.attrs.match(/\bstyle:transform\s*=\s*(\{[\s\S]*?\}|"[^"]*"|'[^']*')/)?.[1] ??
        tag.attrs.match(/\bstyle\s*=[\s\S]*?\btransform\s*:\s*([^;"'`]+)/)?.[1] ??
        null;

      if (inlineTransformVal) {
        const inlineOps = extractTransformOpsFromText(inlineTransformVal);
        const overlap = [...twOps].filter((op) => inlineOps.has(op));
        if (overlap.length > 0) {
          record({
            ruleId: 'tw4-double-transform',
            file: relFile,
            line: tag.line,
            snippet: lineSnippet(lines, tag.line),
            reason: `元素 \`<${tag.tagName}>\` 同时使用了 Tailwind v4 独立变换（${overlap.join('/')}）与内联 \`transform\`，会触发双倍叠加`,
            fixHint:
              '不要混用 Tailwind v4 `translate-*`/`scale-*`/`rotate-*` 与同轴 `transform:`；统一收敛到单一变换层或单一属性。',
            suppressions,
          });
        }
      }

      // 1A: 元素携带的自定义 CSS 类在全局 CSS 或同文件 <style> 中对同轴施加了 transform
      const classTokens = new Set(classText.match(/[a-zA-Z_-][a-zA-Z0-9_-]*/g) ?? []);
      for (const tok of classTokens) {
        const matchingRules = [
          ...(globalClassTransformRules.get(tok) ?? []),
          ...(localClassTransformRules.get(tok) ?? []),
        ];
        for (const cssRule of matchingRules) {
          if (!twOps.has(cssRule.op)) continue;
          const dedupKey = `${cssRule.file}:${cssRule.line}:${tok}:${cssRule.op}`;
          if (reportedCssCrossConflicts.has(dedupKey)) continue;
          reportedCssCrossConflicts.add(dedupKey);

          record({
            ruleId: 'tw4-double-transform',
            file: cssRule.file,
            line: cssRule.line,
            snippet: lineSnippet(cssRule.lines, cssRule.line),
            reason: `Tailwind v4 双重变换冲突：\`${relFile}:${tag.line}\` 的 \`.${tok}\` 使用了 Tailwind v4 \`${cssRule.op}-*\`（编译为独立 CSS 属性 \`${cssRule.op}\`），而 \`${cssRule.selector}\` 又施加了 \`transform: ${cssRule.value}\`，同轴叠加造成双倍偏移/缩放`,
            fixHint: `移除 \`${cssRule.file}:${cssRule.line}\` 中 \`transform\` 里的重复 \`${cssRule.op}(...)\`（例如仅保留 \`scale(...)\`），或移除模板中重复的 Tailwind \`${cssRule.op}-*\` 类。`,
            suppressions: cssRule.suppressions,
            extraSuppressions: [{ suppressions, line: tag.line }],
          });
        }
      }
    }
  }
}

/**
 * 扫描 Rust 原生玻璃与主题桥接文件，执行规则 5 & 6。
 */
function auditRustGlassAndTheme({ rootDir, record }) {
  const rustCandidates = [
    ...collectFiles(resolve(rootDir, 'apps', 'studio', 'src-tauri', 'src'), new Set(['.rs'])),
    ...collectFiles(
      resolve(rootDir, 'apps', 'studio', 'src-tauri', 'vendor', 'mm3a-macos-glass', 'src'),
      new Set(['.rs']),
    ),
  ];

  let scanned = 0;
  for (const fullPath of rustCandidates) {
    const relFile = toPosix(relative(rootDir, fullPath));
    const isGlassFile =
      relFile.endsWith('liquid_glass.rs') || relFile.includes('mm3a-macos-glass/');
    const isTauriSrc = relFile.startsWith('apps/studio/src-tauri/src/');
    if (!isGlassFile && !isTauriSrc) continue;

    scanned += 1;
    const raw = readFileSync(fullPath, 'utf8');
    const lines = raw.split('\n');
    const suppressions = parseSuppressions(raw);
    const prodCode = stripRustTestBlocks(stripRustComments(raw));
    const prodLines = prodCode.split('\n');

    // Rule 5: no-whole-window-clear-glass
    if (isGlassFile) {
      const isVendorBridge = relFile.includes('mm3a-macos-glass/');
      for (let i = 0; i < prodLines.length; i += 1) {
        const lineText = prodLines[i];
        const lineNum = i + 1;

        if (!isVendorBridge) {
          // liquid_glass.rs 中生产代码严禁出现任何 Clear 风格引用
          if (
            /\b(?:ResolvedGlassStyle|NativeGlassStyle)::Clear\b|\bNSGlassEffectViewStyleClear\b/.test(
              lineText,
            )
          ) {
            record({
              ruleId: 'no-whole-window-clear-glass',
              file: relFile,
              line: lineNum,
              snippet: lineSnippet(lines, lineNum),
              reason:
                '整窗映射使用了 `Clear` 透字玻璃风格，会导致 macOS 26/27 背后终端文字锐利直透干扰阅读',
              fixHint:
                '主窗与托盘浮窗全档位一律使用 `ResolvedGlassStyle::Regular` / `NativeGlassStyle::Regular` + 双层 `NSVisualEffectView` 基底。',
              suppressions,
            });
          }
        } else {
          // mm3a-macos-glass 中允许枚举定义与强制收敛到 Regular 的 match arm，严禁产出/设置 Clear
          const setsClearStyle =
            /=>\s*(?:NativeGlassStyle|Self)::Clear\b/.test(lineText) ||
            /\bstyle\s*:\s*NativeGlassStyle::Clear\b/.test(lineText) ||
            /\bsetStyle\s*:\s*1\b/.test(lineText) ||
            /\bNSGlassEffectViewStyleClear\b/.test(lineText) ||
            /\bconfig\.style\.as_raw\(\)/.test(lineText);
          if (setsClearStyle) {
            record({
              ruleId: 'no-whole-window-clear-glass',
              file: relFile,
              line: lineNum,
              snippet: lineSnippet(lines, lineNum),
              reason:
                'macOS 原生玻璃桥接层允许将 `Clear (1)` 透传给 `NSGlassEffectView`，会导致整窗背后文字直透',
              fixHint:
                '在 `apply_ns_glass_effect` 中强制将 `NativeGlassStyle::Regular | NativeGlassStyle::Clear` 收敛为 `NativeGlassStyle::Regular` (0)。',
              suppressions,
            });
          }
        }
      }
    }

    // Rule 6: no-unconditional-set-theme-override
    if (isTauriSrc) {
      const setThemeRe = /\.set_theme\s*\(\s*Some\s*\(/g;
      for (const match of prodCode.matchAll(setThemeRe)) {
        const lineNum = lineNumberAt(prodCode, match.index);
        // 仅在当前所属函数体内（绝不跨函数边界）检索是否存在对 follow_system 的 if/match 条件守卫
        const prefix = prodCode.slice(0, match.index);
        const fnMatches = [...prefix.matchAll(/\bfn\s+[a-zA-Z_][a-zA-Z0-9_]*/g)];
        const fnStartIdx = fnMatches.length > 0 ? fnMatches[fnMatches.length - 1].index : 0;
        const fnBodyBeforeCall = prefix.slice(fnStartIdx);
        const hasFollowSystemGuard = /\b(?:if|match)\b[^{;]*\bfollow_system\b/.test(
          fnBodyBeforeCall,
        );
        if (!hasFollowSystemGuard) {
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

  return scanned;
}

const PROCESS_TASK_ID_PATTERNS = [
  /(?!W3C\b)\bW(?:[1-9]|1[0-9])(?:[A-Za-z]|-[A-Za-z0-9]+)?\b(?=\s*[:：]|.*\b(?:P[0-2]-\d|Pass-\d|D-\d{2})|.*(?:收口|对齐|新增|修复|负向|门禁|护栏|闭环|武装|对抗|重构|批次|工位|加固))/,
  /(?:对齐|遵循|参考|延续|含|见)\s*(?!W3C\b)W(?:[1-9]|1[0-9])(?:[A-Za-z]|-[A-Za-z0-9]+)?\b/,
  /\bWave\s*[1-9]\d*\b/i,
  /\bREQ-\d+\b/,
  /整合工位/,
  /\bTask\s*W\d+(?:-[A-Za-z0-9]+)?\b/i,
  /\bBatch\s*\d+[A-Za-z]?\b/,
];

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

/**
 * 按源码语言提取全部注释行（保留精确 1-based 行号），跳过字符串字面量避免误伤代码常量。
 */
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
      // 三引号字符串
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
      // 单/双引号字符串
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
    // 1) HTML 模板中的 <!-- ... --> 注释
    const maskedForHtml = source
      .replace(/<script\b[^>]*>[\s\S]*?<\/script>/gi, (m) => m.replace(/[^\n]/g, ' '))
      .replace(/<style\b[^>]*>[\s\S]*?<\/style>/gi, (m) => m.replace(/[^\n]/g, ' '));
    for (const match of maskedForHtml.matchAll(/<!--[\s\S]*?-->/g)) {
      pushChunk(match.index, match[0]);
    }
    // 2) <script> 块内的 JS/TS 注释
    for (const match of source.matchAll(/<script\b[^>]*>([\s\S]*?)<\/script>/gi)) {
      const innerStart = match.index + match[0].indexOf('>') + 1;
      const baseLine = lineNumberAt(source, innerStart) - 1;
      for (const item of extractCommentLines(match[1], '.ts')) {
        comments.push({ line: baseLine + item.line, text: item.text });
      }
    }
    // 3) <style> 块内的 CSS 注释
    for (const match of source.matchAll(/<style\b[^>]*>([\s\S]*?)<\/style>/gi)) {
      const innerStart = match.index + match[0].indexOf('>') + 1;
      const baseLine = lineNumberAt(source, innerStart) - 1;
      for (const item of extractCommentLines(match[1], '.css')) {
        comments.push({ line: baseLine + item.line, text: item.text });
      }
    }
    return comments;
  }

  // .rs / .ts / .js / .mjs / .css
  const isRust = ext === '.rs';
  const isCss = ext === '.css';
  const n = source.length;
  let i = 0;

  while (i < n) {
    const ch = source[i];
    const next = source[i + 1];

    // Rust 原始字符串 r#"..."# / br#"..."# / c"..."
    if (
      isRust &&
      (ch === 'r' || ch === 'b' || ch === 'c') &&
      (next === '"' || next === '#' || next === 'r')
    ) {
      const rawMatch = source.slice(i).match(/^(?:b?r|c)(#*)"/);
      if (rawMatch) {
        const closing = `"${rawMatch[1]}`;
        i += rawMatch[0].length;
        const closeIdx = source.indexOf(closing, i);
        i = closeIdx === -1 ? n : closeIdx + closing.length;
        continue;
      }
    }

    // Rust 字符字面量（如 '"' / '\\' / 'a'），避免与生命周期 'a 混淆
    if (isRust && ch === "'") {
      if (next === '\\') {
        const endQuote = source.indexOf("'", i + 2);
        if (endQuote !== -1 && endQuote - i <= 8) {
          i = endQuote + 1;
          continue;
        }
      } else if (next && next !== '\n' && source[i + 2] === "'") {
        i += 3;
        continue;
      }
    }

    // 常规字符串（跳过内部伪注释文本）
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

    // 块注释 /* ... */（Rust 支持嵌套）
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

    // 行注释 // ...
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

/**
 * 匹配单行注释文本中的临时开发批次/任务标号（严守零误报：放行 ADR/Erratum/协议/标准缩写）。
 */
export function matchProcessTaskIdInComment(commentText) {
  if (/arch-guard-ignore:/i.test(commentText)) return null;
  for (const pattern of PROCESS_TASK_ID_PATTERNS) {
    const match = commentText.match(pattern);
    if (match) return match[0];
  }
  return null;
}

/**
 * 规则 9：扫描全仓源码注释，禁止泄漏临时开发批次、任务或工位标号。
 */
function auditProcessTaskIdComments({ rootDir, record }) {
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
    const ext = extname(fullPath).toLowerCase();
    const commentLines = extractCommentLines(source, ext);

    for (const entry of commentLines) {
      const hit = matchProcessTaskIdInComment(entry.text);
      if (!hit) continue;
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

const REGEX_PRECEDING_KEYWORDS = new Set([
  'return',
  'case',
  'throw',
  'in',
  'of',
  'typeof',
  'void',
  'delete',
  'new',
  'else',
  'do',
  'yield',
  'await',
]);

function canStartRegexLiteral(src, slashIdx) {
  let k = slashIdx - 1;
  while (k >= 0 && /\s/.test(src[k])) k -= 1;
  if (k < 0) return true;
  const prev = src[k];
  if ('(,=:[!&|?;{}~+-*%^<>'.includes(prev)) {
    return true;
  }
  if (/[a-zA-Z0-9_$]/.test(prev)) {
    let start = k;
    while (start > 0 && /[a-zA-Z0-9_$]/.test(src[start - 1])) start -= 1;
    const word = src.slice(start, k + 1);
    return REGEX_PRECEDING_KEYWORDS.has(word);
  }
  return false;
}

/**
 * 行号保持地剥离 JS/TS 注释；当 `stripLiterals` 为 true 时一并抹除字符串、正则与模板静态文本，
 * 同时保留模板 `${...}` 内部表达式代码，用于高精度无误报静态规则扫描。
 */
export function stripJsCommentsAndLiterals(src, { stripLiterals = true } = {}) {
  const out = [];
  const n = src.length;
  let i = 0;

  const pushBlank = (ch) => {
    out.push(ch === '\n' ? '\n' : ' ');
  };

  const scanTemplate = () => {
    if (stripLiterals) out.push(' ');
    else out.push('`');
    i += 1;
    while (i < n) {
      const c = src[i];
      if (c === '\\') {
        if (stripLiterals) {
          pushBlank(c);
          if (i + 1 < n) pushBlank(src[i + 1]);
        } else {
          out.push(c);
          if (i + 1 < n) out.push(src[i + 1]);
        }
        i += 2;
        continue;
      }
      if (c === '$' && src[i + 1] === '{') {
        if (stripLiterals) {
          out.push(' ', ' ');
        } else {
          out.push('$', '{');
        }
        i += 2;
        let depth = 1;
        while (i < n && depth > 0) {
          const ic = src[i];
          const inext = src[i + 1];
          if (ic === '/' && inext === '/') {
            while (i < n && src[i] !== '\n') {
              out.push(' ');
              i += 1;
            }
            continue;
          }
          if (ic === '/' && inext === '*') {
            out.push(' ', ' ');
            i += 2;
            while (i < n && !(src[i] === '*' && src[i + 1] === '/')) {
              pushBlank(src[i]);
              i += 1;
            }
            if (i < n) {
              out.push(' ', ' ');
              i += 2;
            }
            continue;
          }
          if (ic === '"' || ic === "'") {
            const q = ic;
            if (stripLiterals) out.push(' ');
            else out.push(ic);
            i += 1;
            while (i < n) {
              if (src[i] === '\\') {
                if (stripLiterals) {
                  pushBlank(src[i]);
                  if (i + 1 < n) pushBlank(src[i + 1]);
                } else {
                  out.push(src[i]);
                  if (i + 1 < n) out.push(src[i + 1]);
                }
                i += 2;
                continue;
              }
              const sc = src[i];
              if (stripLiterals) pushBlank(sc);
              else out.push(sc);
              i += 1;
              if (sc === q) break;
            }
            continue;
          }
          if (ic === '`') {
            scanTemplate();
            continue;
          }
          if (ic === '{') depth += 1;
          else if (ic === '}') {
            depth -= 1;
            if (depth === 0) {
              if (stripLiterals) out.push(' ');
              else out.push('}');
              i += 1;
              break;
            }
          }
          out.push(ic);
          i += 1;
        }
        continue;
      }
      if (c === '`') {
        if (stripLiterals) out.push(' ');
        else out.push('`');
        i += 1;
        break;
      }
      if (stripLiterals) pushBlank(c);
      else out.push(c);
      i += 1;
    }
  };

  while (i < n) {
    const ch = src[i];
    const next = src[i + 1];

    if (ch === '/' && next === '/') {
      while (i < n && src[i] !== '\n') {
        out.push(' ');
        i += 1;
      }
      continue;
    }

    if (ch === '/' && next === '*') {
      out.push(' ', ' ');
      i += 2;
      while (i < n && !(src[i] === '*' && src[i + 1] === '/')) {
        pushBlank(src[i]);
        i += 1;
      }
      if (i < n) {
        out.push(' ', ' ');
        i += 2;
      }
      continue;
    }

    if (ch === '"' || ch === "'") {
      const q = ch;
      if (stripLiterals) out.push(' ');
      else out.push(ch);
      i += 1;
      while (i < n) {
        if (src[i] === '\\') {
          if (stripLiterals) {
            pushBlank(src[i]);
            if (i + 1 < n) pushBlank(src[i + 1]);
          } else {
            out.push(src[i]);
            if (i + 1 < n) out.push(src[i + 1]);
          }
          i += 2;
          continue;
        }
        const sc = src[i];
        if (stripLiterals) pushBlank(sc);
        else out.push(sc);
        i += 1;
        if (sc === q) break;
      }
      continue;
    }

    if (ch === '`') {
      scanTemplate();
      continue;
    }

    if (ch === '/' && next !== '/' && next !== '*' && canStartRegexLiteral(src, i)) {
      if (stripLiterals) out.push(' ');
      else out.push('/');
      i += 1;
      let inClass = false;
      while (i < n && src[i] !== '\n') {
        const rc = src[i];
        if (rc === '\\') {
          if (stripLiterals) {
            pushBlank(rc);
            if (i + 1 < n) pushBlank(src[i + 1]);
          } else {
            out.push(rc);
            if (i + 1 < n) out.push(src[i + 1]);
          }
          i += 2;
          continue;
        }
        if (rc === '[') inClass = true;
        else if (rc === ']') inClass = false;
        else if (rc === '/' && !inClass) {
          if (stripLiterals) out.push(' ');
          else out.push('/');
          i += 1;
          while (i < n && /[a-z]/i.test(src[i])) {
            if (stripLiterals) out.push(' ');
            else out.push(src[i]);
            i += 1;
          }
          break;
        }
        if (stripLiterals) pushBlank(rc);
        else out.push(rc);
        i += 1;
      }
      continue;
    }

    out.push(ch);
    i += 1;
  }

  return out.join('');
}

/**
 * 从 Svelte 开标签属性段中提取真实属性名/指令名（跳过引号值与 `{...}` 表达式，避免文案误报）。
 */
function extractSvelteTagAttributeNames(attrs) {
  const results = [];
  const n = attrs.length;
  let i = 0;

  while (i < n) {
    while (i < n && /\s/.test(attrs[i])) i += 1;
    if (i >= n) break;

    if (attrs[i] === '/' && i + 1 >= n) break;

    if (attrs[i] === '{') {
      let depth = 0;
      let quote = null;
      while (i < n) {
        const c = attrs[i];
        if (quote) {
          if (c === '\\') {
            i += 2;
            continue;
          }
          if (c === quote) quote = null;
          i += 1;
          continue;
        }
        if (c === '"' || c === "'" || c === '`') {
          quote = c;
          i += 1;
          continue;
        }
        if (c === '{') depth += 1;
        else if (c === '}') {
          depth -= 1;
          if (depth === 0) {
            i += 1;
            break;
          }
        }
        i += 1;
      }
      continue;
    }

    const nameStart = i;
    while (i < n && !/[\s=/>{]/.test(attrs[i])) i += 1;
    const name = attrs.slice(nameStart, i);
    if (name) {
      results.push({ name, offset: nameStart });
    }

    while (i < n && /\s/.test(attrs[i])) i += 1;
    if (i < n && attrs[i] === '=') {
      i += 1;
      while (i < n && /\s/.test(attrs[i])) i += 1;
      if (i < n && (attrs[i] === '"' || attrs[i] === "'")) {
        const q = attrs[i];
        i += 1;
        while (i < n && attrs[i] !== q) {
          if (attrs[i] === '\\') i += 2;
          else i += 1;
        }
        if (i < n) i += 1;
      } else if (i < n && attrs[i] === '{') {
        let depth = 0;
        let quote = null;
        while (i < n) {
          const c = attrs[i];
          if (quote) {
            if (c === '\\') {
              i += 2;
              continue;
            }
            if (c === quote) quote = null;
            i += 1;
            continue;
          }
          if (c === '"' || c === "'" || c === '`') {
            quote = c;
            i += 1;
            continue;
          }
          if (c === '{') depth += 1;
          else if (c === '}') {
            depth -= 1;
            if (depth === 0) {
              i += 1;
              break;
            }
          }
          i += 1;
        }
      } else {
        while (i < n && !/[\s/>]/.test(attrs[i])) i += 1;
      }
    }
  }

  return results;
}

function extractSvelteScriptBlocks(source) {
  const blocks = [];
  const re = /<script\b([^>]*)>([\s\S]*?)<\/script>/gi;
  for (const match of source.matchAll(re)) {
    const attrs = match[1] ?? '';
    const contentStart = match.index + match[0].indexOf('>') + 1;
    const tagLine = lineNumberAt(source, match.index);
    const baseLineOffset = lineNumberAt(source, contentStart) - 1;
    blocks.push({
      attrs,
      content: match[2],
      tagLine,
      baseLineOffset,
      isModule: /\bmodule\b/.test(attrs) || /\bcontext\s*=\s*["']module["']/.test(attrs),
    });
  }
  return blocks;
}

/**
 * 规则 10：禁止在 .svelte 组件中使用已弃用的 Svelte 4 / Svelte 5.63 旧语法。
 */
function auditSvelteDeprecatedSyntax({
  source,
  masked,
  tags,
  relFile,
  lines,
  suppressions,
  record,
}) {
  const report = (line, reason, fixHint) => {
    record({
      ruleId: 'no-svelte-deprecated-syntax',
      file: relFile,
      line,
      snippet: lineSnippet(lines, line),
      reason,
      fixHint,
      suppressions,
    });
  };

  // 1) 模板标签：{@const} / {@debug} / $$props / $$restProps / $$slots
  for (const m of masked.matchAll(/\{@const\b/g)) {
    report(
      lineNumberAt(masked, m.index),
      '使用了 Svelte 5.63 runes 模式下已弃用的 `{@const ...}` 模板标签',
      '改用 `{const x = $derived(...)}` 声明标签或 `<script>` 中的纯派生/辅助函数。',
    );
  }
  for (const m of masked.matchAll(/\{@debug\b/g)) {
    report(
      lineNumberAt(masked, m.index),
      '使用了已弃用的 `{@debug ...}` 模板标签',
      '改用 Svelte 5 `$inspect(...)` 调试或移除临时调试标签。',
    );
  }
  for (const m of masked.matchAll(/\$\$(props|restProps|slots)\b/g)) {
    report(
      lineNumberAt(masked, m.index),
      `模板使用了已弃用的 Svelte 4 魔法变量 \`$$${m[1]}\``,
      '改用 `let { ...rest } = $props()` 或 snippet props。',
    );
  }

  // 2) 模板特殊元素与旧指令（on: / class: / use: / let:），绝不扫描 <script> 内的 $props() 解构别名
  const deprecatedTagHints = {
    'svelte:component': '直接渲染动态组件变量 `<Component {...props} />`。',
    'svelte:self': '直接导入当前组件自身并渲染，取代 `<svelte:self>`。',
    'svelte:fragment': '改用 `{#snippet ...}` 与 `{@render ...}`。',
    slot: '改用 `{#snippet ...}` / `{@render children?.()}`。',
  };

  for (const tag of tags) {
    const lowerTag = tag.tagName.toLowerCase();
    if (Object.hasOwn(deprecatedTagHints, lowerTag)) {
      report(
        tag.line,
        `使用了已弃用的 Svelte 模板元素 \`<${tag.tagName}>\``,
        deprecatedTagHints[lowerTag],
      );
    }

    const attrsBase = tag.start + 1 + tag.tagName.length;
    for (const attr of extractSvelteTagAttributeNames(tag.attrs)) {
      const attrLine = lineNumberAt(masked, attrsBase + attr.offset);
      if (/^on:[a-zA-Z][a-zA-Z0-9_-]*(?:\|[a-zA-Z0-9_-]+)*$/.test(attr.name)) {
        report(
          attrLine,
          `元素 \`<${tag.tagName}>\` 使用了已弃用的事件指令 \`${attr.name}\``,
          '改用标准事件属性写法（如 `onclick={...}`、`onkeydown={...}`）。',
        );
      } else if (/^class:[a-zA-Z_-][a-zA-Z0-9_-]*$/.test(attr.name)) {
        report(
          attrLine,
          `元素 \`<${tag.tagName}>\` 使用了已弃用的 \`${attr.name}\` 类指令`,
          '改用 Svelte 5 原生 `class={[base, { active: cond }]}` 数组/对象语法。',
        );
      } else if (/^use:[a-zA-Z_$][a-zA-Z0-9_$.]*$/.test(attr.name)) {
        report(
          attrLine,
          `元素 \`<${tag.tagName}>\` 使用了已弃用的 \`${attr.name}\` action 指令`,
          '改用 Svelte 5 `{@attach ...}` 或标准生命周期钩子。',
        );
      } else if (/^let:[a-zA-Z_$][a-zA-Z0-9_$]*$/.test(attr.name)) {
        report(
          attrLine,
          `元素 \`<${tag.tagName}>\` 使用了已弃用的 \`${attr.name}\` slot 绑定指令`,
          '改用带参数的 `{#snippet item(data)}` 传递数据。',
        );
      }
    }
  }

  // 3) <script> 块级检测
  const scriptBlocks = extractSvelteScriptBlocks(stripHtmlComments(source));
  for (const blk of scriptBlocks) {
    if (/\bcontext\s*=\s*["']module["']/.test(blk.attrs)) {
      report(
        blk.tagLine,
        '使用了已弃用的 `<script context="module">` 属性',
        '改用 Svelte 5 标准 `<script module>` 语法。',
      );
    }

    if (blk.content.includes('svelte/legacy')) {
      const noComments = stripJsCommentsAndLiterals(blk.content, { stripLiterals: false });
      for (const m of noComments.matchAll(
        /(?:\bfrom\s+|\bimport\s*\(\s*)['"]svelte\/legacy['"]/g,
      )) {
        report(
          blk.baseLineOffset + lineNumberAt(noComments, m.index),
          '禁止导入已弃用的 `svelte/legacy` 兼容层',
          '直接迁移到 Svelte 5 Runes 原生写法。',
        );
      }
    }

    if (
      /(?:\bcreateEventDispatcher\b|\bexport\s+let\b|\$\$(?:props|restProps|slots)\b)/.test(
        blk.content,
      )
    ) {
      const codeOnly = stripJsCommentsAndLiterals(blk.content, { stripLiterals: true });
      for (const m of codeOnly.matchAll(/\bcreateEventDispatcher\b/g)) {
        report(
          blk.baseLineOffset + lineNumberAt(codeOnly, m.index),
          '使用了已弃用的 `createEventDispatcher`',
          '改用 `$props()` 声明回调属性（如 `onChange?: (...) => void`）。',
        );
      }
      if (!blk.isModule) {
        for (const m of codeOnly.matchAll(/\bexport\s+let\b/g)) {
          report(
            blk.baseLineOffset + lineNumberAt(codeOnly, m.index),
            '使用了已弃用的 Svelte 4 `export let` 组件属性声明',
            '改用 `let { ... } = $props()` 声明组件属性。',
          );
        }
      }
      for (const m of codeOnly.matchAll(/\$\$(props|restProps|slots)\b/g)) {
        report(
          blk.baseLineOffset + lineNumberAt(codeOnly, m.index),
          `脚本使用了已弃用的 Svelte 4 魔法变量 \`$$${m[1]}\``,
          '改用 `$props()` 替代。',
        );
      }
    }
  }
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

function escapeRegExp(str) {
  return str.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
}

const DEPRECATED_WEB_NODE_API_PRECHECK =
  /punycode|navigator\.platform|document\.execCommand|\.substr\s*\(|\.(?:keyCode|charCode|which)\b|window\.event|document\.write|url\.parse|\bnew\s+Buffer\s*\(|\bfs\.exists\s*\(|\.(?:addListener|removeListener)\s*\(/;

function scanCodeChunkForDeprecatedApis({
  rawChunk,
  baseLineOffset,
  relFile,
  lines,
  suppressions,
  record,
}) {
  if (!DEPRECATED_WEB_NODE_API_PRECHECK.test(rawChunk)) return;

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

  // MediaQueryList.addListener / removeListener（精准识别 matchMedia 链式调用与常见/绑定变量，避免误伤 Node EventEmitter）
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
}

function extractSvelteTemplateExpressions(masked) {
  const exprs = [];
  const n = masked.length;
  let i = 0;
  while (i < n) {
    if (masked[i] === '{') {
      const start = i + 1;
      let depth = 1;
      let quote = null;
      i += 1;
      while (i < n && depth > 0) {
        const ch = masked[i];
        if (quote) {
          if (ch === '\\') {
            i += 2;
            continue;
          }
          if (ch === quote) quote = null;
          i += 1;
          continue;
        }
        if (ch === '"' || ch === "'" || ch === '`') {
          quote = ch;
          i += 1;
          continue;
        }
        if (ch === '{') depth += 1;
        else if (ch === '}') {
          depth -= 1;
          if (depth === 0) break;
        }
        i += 1;
      }
      const content = masked.slice(start, i);
      const baseLineOffset = lineNumberAt(masked, start) - 1;
      exprs.push({ content, baseLineOffset });
    }
    i += 1;
  }
  return exprs;
}
function isTestFilePath(posixRelPath) {
  return (
    posixRelPath.includes('/__tests__/') ||
    posixRelPath.startsWith('__tests__/') ||
    /\.test\.[a-z0-9]+$/i.test(posixRelPath)
  );
}

/**
 * 规则 11：扫描前端源码、Vite 配置与脚本中的已弃用 Web / Node.js / MediaQueryList API。
 */
function auditDeprecatedWebNodeApis({ rootDir, record }) {
  const studioDir = resolve(rootDir, 'apps', 'studio');
  const studioSrc = resolve(studioDir, 'src');
  const scriptsDir = resolve(rootDir, 'scripts');

  const candidates = [];
  for (const fullPath of collectFiles(studioSrc, new Set(['.ts', '.js', '.svelte']))) {
    const rel = toPosix(relative(rootDir, fullPath));
    if (!isTestFilePath(rel)) candidates.push(fullPath);
  }
  if (existsSync(studioDir) && statSync(studioDir).isDirectory()) {
    for (const entry of readdirSync(studioDir, { withFileTypes: true })) {
      if (entry.isFile() && /^vite.*\.ts$/.test(entry.name)) {
        candidates.push(join(studioDir, entry.name));
      }
    }
  }
  for (const fullPath of collectFiles(scriptsDir, new Set(['.mjs']))) {
    const rel = toPosix(relative(rootDir, fullPath));
    if (!isTestFilePath(rel)) candidates.push(fullPath);
  }

  for (const fullPath of candidates) {
    const source = readFileSync(fullPath, 'utf8');
    if (!DEPRECATED_WEB_NODE_API_PRECHECK.test(source)) continue;
    const relFile = toPosix(relative(rootDir, fullPath));
    const lines = source.split('\n');
    const suppressions = parseSuppressions(source);
    const ext = extname(fullPath).toLowerCase();

    if (ext === '.svelte') {
      const scriptBlocks = extractSvelteScriptBlocks(stripHtmlComments(source));
      for (const blk of scriptBlocks) {
        scanCodeChunkForDeprecatedApis({
          rawChunk: blk.content,
          baseLineOffset: blk.baseLineOffset,
          relFile,
          lines,
          suppressions,
          record,
        });
      }
      // 同时覆盖模板 `{...}` 内联表达式中的弃用调用（仅扫描真实 JS 表达式，不扫描 HTML 文本）
      const { masked } = scanSvelteOpenTags(source);
      for (const expr of extractSvelteTemplateExpressions(masked)) {
        scanCodeChunkForDeprecatedApis({
          rawChunk: expr.content,
          baseLineOffset: expr.baseLineOffset,
          relFile,
          lines,
          suppressions,
          record,
        });
      }
    } else {
      scanCodeChunkForDeprecatedApis({
        rawChunk: source,
        baseLineOffset: 0,
        relFile,
        lines,
        suppressions,
        record,
      });
    }
  }

  return candidates.length;
}

/**
 * 规则 12：扫描 `apps/studio/vite*.ts`，禁止 Vite 8 已弃用的配置键。
 */
function auditDeprecatedViteConfigs({ rootDir, record }) {
  const studioDir = resolve(rootDir, 'apps', 'studio');
  if (!existsSync(studioDir) || !statSync(studioDir).isDirectory()) return 0;

  const viteFiles = readdirSync(studioDir, { withFileTypes: true })
    .filter((entry) => entry.isFile() && /^vite.*\.ts$/.test(entry.name))
    .map((entry) => join(studioDir, entry.name))
    .sort();

  for (const fullPath of viteFiles) {
    const relFile = toPosix(relative(rootDir, fullPath));
    const source = readFileSync(fullPath, 'utf8');
    const lines = source.split('\n');
    const suppressions = parseSuppressions(source);
    const codeOnly = stripJsCommentsAndLiterals(source, { stripLiterals: true });

    const report = (line, reason, fixHint) => {
      record({
        ruleId: 'no-deprecated-vite-config',
        file: relFile,
        line,
        snippet: lineSnippet(lines, line),
        reason,
        fixHint,
        suppressions,
      });
    };

    for (const m of codeOnly.matchAll(/\brollupOptions\s*:/g)) {
      report(
        lineNumberAt(codeOnly, m.index),
        'Vite 配置使用了 Vite 8 已弃用的 `rollupOptions` 键',
        '迁移为官方 `build.rolldownOptions`（分包使用 `output.codeSplitting`）。',
      );
    }

    for (const m of codeOnly.matchAll(/\besbuildOptions\s*:/g)) {
      report(
        lineNumberAt(codeOnly, m.index),
        'Vite 配置使用了 Vite 8 已弃用的 `esbuildOptions` 键',
        '迁移为 Vite 8 / Oxc 或 Rolldown 对应配置项。',
      );
    }

    // 匹配 hmr: { ... } 或 hmr: cond ? { ... } : undefined 等表达式中的已弃用网络传输键
    for (const m of codeOnly.matchAll(/\bhmr\s*:/g)) {
      let cursor = m.index + m[0].length;
      let braceDepth = 0;
      let parenDepth = 0;
      let bracketDepth = 0;
      const objectSpans = [];
      let currentObjStart = -1;

      while (cursor < codeOnly.length) {
        const ch = codeOnly[cursor];
        if (ch === '{') {
          if (braceDepth === 0) currentObjStart = cursor;
          braceDepth += 1;
        } else if (ch === '}') {
          if (braceDepth === 0) break;
          braceDepth -= 1;
          if (braceDepth === 0 && currentObjStart !== -1) {
            objectSpans.push({ start: currentObjStart, end: cursor });
            currentObjStart = -1;
          }
        } else if (ch === '(') {
          parenDepth += 1;
        } else if (ch === ')') {
          if (parenDepth === 0) break;
          parenDepth -= 1;
        } else if (ch === '[') {
          bracketDepth += 1;
        } else if (ch === ']') {
          if (bracketDepth === 0) break;
          bracketDepth -= 1;
        } else if (
          (ch === ',' || ch === ';') &&
          braceDepth === 0 &&
          parenDepth === 0 &&
          bracketDepth === 0
        ) {
          break;
        }
        cursor += 1;
      }

      for (const span of objectSpans) {
        const body = codeOnly.slice(span.start, span.end + 1);
        for (const km of body.matchAll(
          /(?:^|[{,])\s*(protocol|host|port|clientPort|path|timeout)(?=\s*(?::|,|\}))/g,
        )) {
          const keyName = km[1];
          const keyRelOffset = km.index + km[0].indexOf(keyName);
          report(
            lineNumberAt(codeOnly, span.start + keyRelOffset),
            `Vite 配置在 \`server.hmr\` 中使用了 Vite 8 已弃用的 \`${keyName}\` 键`,
            `迁移至 \`server.ws.${keyName}\`。`,
          );
        }
      }
    }
  }

  return viteFiles.length;
}

const BOOT_HINT_ALLOWLIST_PATH = 'apps/studio/src/lib/boot-hint.ts';
const WEB_STORAGE_ACCESS_PATTERN = /\b(localStorage|sessionStorage)\b/g;

function isTestOrFixturePath(posixRelPath) {
  return (
    isTestFilePath(posixRelPath) ||
    posixRelPath.includes('/__fixtures__/') ||
    posixRelPath.startsWith('__fixtures__/') ||
    /\.spec\.[a-z0-9]+$/i.test(posixRelPath)
  );
}

function scanCodeChunkForBusinessWebStorage({
  rawChunk,
  baseLineOffset,
  relFile,
  lines,
  suppressions,
  record,
}) {
  const codeOnly = stripJsCommentsAndLiterals(rawChunk, { stripLiterals: true });
  WEB_STORAGE_ACCESS_PATTERN.lastIndex = 0;
  for (const m of codeOnly.matchAll(WEB_STORAGE_ACCESS_PATTERN)) {
    const apiName = m[1];
    const line = baseLineOffset + lineNumberAt(codeOnly, m.index);
    record({
      ruleId: 'no-business-localstorage',
      file: relFile,
      line,
      snippet: lineSnippet(lines, line),
      reason: `禁止在生产前端模块直接访问浏览器 \`${apiName}\` 持久化业务状态`,
      fixHint:
        '业务数据请统一接入宿主 `storage_*` 命令（L2 SQLite / L3 资产目录），首帧防闪烁提示统一收口至 `apps/studio/src/lib/boot-hint.ts`。',
      suppressions,
    });
  }
}

/**
 * 规则 13：永久封堵前端业务状态回流浏览器存储（除 `apps/studio/src/lib/boot-hint.ts` 与测试/夹具外严禁访问 `localStorage` / `sessionStorage`）。
 */
function auditBusinessWebStorage({ rootDir, record }) {
  const studioSrc = resolve(rootDir, 'apps', 'studio', 'src');
  const candidates = [];
  for (const fullPath of collectFiles(studioSrc, new Set(['.ts', '.js', '.svelte']))) {
    const rel = toPosix(relative(rootDir, fullPath));
    if (isTestOrFixturePath(rel) || rel === BOOT_HINT_ALLOWLIST_PATH) {
      continue;
    }
    candidates.push(fullPath);
  }

  for (const fullPath of candidates) {
    const source = readFileSync(fullPath, 'utf8');
    if (!source.includes('localStorage') && !source.includes('sessionStorage')) continue;
    const relFile = toPosix(relative(rootDir, fullPath));
    const lines = source.split('\n');
    const suppressions = parseSuppressions(source);
    const ext = extname(fullPath).toLowerCase();

    if (ext === '.svelte') {
      const scriptBlocks = extractSvelteScriptBlocks(stripHtmlComments(source));
      for (const blk of scriptBlocks) {
        scanCodeChunkForBusinessWebStorage({
          rawChunk: blk.content,
          baseLineOffset: blk.baseLineOffset,
          relFile,
          lines,
          suppressions,
          record,
        });
      }
      const { masked } = scanSvelteOpenTags(source);
      for (const expr of extractSvelteTemplateExpressions(masked)) {
        scanCodeChunkForBusinessWebStorage({
          rawChunk: expr.content,
          baseLineOffset: expr.baseLineOffset,
          relFile,
          lines,
          suppressions,
          record,
        });
      }
    } else {
      scanCodeChunkForBusinessWebStorage({
        rawChunk: source,
        baseLineOffset: 0,
        relFile,
        lines,
        suppressions,
        record,
      });
    }
  }

  return candidates.length;
}

export const COMPONENT_SCRIPT_ERROR_MAX_LINES = 320;
export const COMPONENT_SCRIPT_WARN_MAX_LINES = 220;

// 存量高复杂度画布/模态组件的 <script> 只减不增收口上限：
// 禁止任何增量膨胀，后续拆分瘦身后同步下调或移出清单。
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

function findBalancedDelimiter(src, openIdx, openCh, closeCh) {
  let depth = 0;
  for (let i = openIdx; i < src.length; i += 1) {
    const ch = src[i];
    if (ch === openCh) depth += 1;
    else if (ch === closeCh) {
      depth -= 1;
      if (depth === 0) return i;
    }
  }
  return -1;
}

function maskRangePreservingNewlines(chars, start, end) {
  const bound = Math.min(end, chars.length);
  for (let i = Math.max(0, start); i < bound; i += 1) {
    if (chars[i] !== '\n') chars[i] = ' ';
  }
}

function isTauriApiAllowlistedPath(posixRelPath) {
  return (
    isTestOrFixturePath(posixRelPath) ||
    /^apps\/studio\/src\/lib\/transport[^/]*\.ts$/.test(posixRelPath) ||
    posixRelPath.startsWith('apps/studio/src/lib/dev/')
  );
}

function scanChunkForDirectTauriApi({
  rawChunk,
  baseLineOffset,
  relFile,
  lines,
  suppressions,
  record,
}) {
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
}

/**
 * 规则 15：禁止除 `lib/transport*.ts`、`lib/dev/**` 与测试外的源码直接引用 `@tauri-apps/api/*` 或 `__TAURI_INTERNALS__`。
 */
function auditDirectTauriApiUsage({ rootDir, record }) {
  const studioSrc = resolve(rootDir, 'apps', 'studio', 'src');
  const candidates = [];
  for (const fullPath of collectFiles(studioSrc, new Set(['.ts', '.svelte']))) {
    const rel = toPosix(relative(rootDir, fullPath));
    if (isTauriApiAllowlistedPath(rel)) continue;
    candidates.push(fullPath);
  }

  for (const fullPath of candidates) {
    const source = readFileSync(fullPath, 'utf8');
    if (!source.includes('@tauri-apps/api') && !source.includes('__TAURI_INTERNALS__')) continue;
    const relFile = toPosix(relative(rootDir, fullPath));
    const lines = source.split('\n');
    const suppressions = parseSuppressions(source);
    const ext = extname(fullPath).toLowerCase();

    if (ext === '.svelte') {
      const scriptBlocks = extractSvelteScriptBlocks(stripHtmlComments(source));
      for (const blk of scriptBlocks) {
        scanChunkForDirectTauriApi({
          rawChunk: blk.content,
          baseLineOffset: blk.baseLineOffset,
          relFile,
          lines,
          suppressions,
          record,
        });
      }
      const { masked } = scanSvelteOpenTags(source);
      for (const expr of extractSvelteTemplateExpressions(masked)) {
        scanChunkForDirectTauriApi({
          rawChunk: expr.content,
          baseLineOffset: expr.baseLineOffset,
          relFile,
          lines,
          suppressions,
          record,
        });
      }
    } else {
      scanChunkForDirectTauriApi({
        rawChunk: source,
        baseLineOffset: 0,
        relFile,
        lines,
        suppressions,
        record,
      });
    }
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
      if (codeOnly[i - 1] !== '=' && angleDepth > 0) {
        angleDepth -= 1;
      }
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

  // 1) requestAnimationFrame(...) 回调区间
  for (const m of codeOnly.matchAll(/\brequestAnimationFrame\s*\(/g)) {
    const openParen = m.index + m[0].length - 1;
    const closeParen = findBalancedDelimiter(codeOnly, openParen, '(', ')');
    if (closeParen !== -1) {
      ranges.push({ start: openParen, end: closeParen + 1, label: 'requestAnimationFrame' });
    }
  }

  // 2) 具名函数声明：function foo(...) { ... }
  for (const m of codeOnly.matchAll(
    /\bfunction\s+([a-zA-Z_$][a-zA-Z0-9_$]*)\s*(?:<[^>]*>)?\s*\(/g,
  )) {
    const name = m[1];
    const openParen = m.index + m[0].length - 1;
    const closeParen = findBalancedDelimiter(codeOnly, openParen, '(', ')');
    if (closeParen === -1) continue;
    const openBrace = findOpeningBraceAfterSignature(codeOnly, closeParen + 1);
    if (openBrace === -1) continue;
    const closeBrace = findBalancedDelimiter(codeOnly, openBrace, '{', '}');
    if (closeBrace === -1) continue;
    const body = codeOnly.slice(openBrace, closeBrace + 1);
    if (HOT_RENDER_FN_NAME_PATTERN.test(name) || GL_DRAW_CALL_PATTERN.test(body)) {
      ranges.push({ start: openBrace, end: closeBrace + 1, label: name });
    }
  }

  // 3) 变量绑定的箭头函数：const renderFrame = (...) => { ... }
  for (const m of codeOnly.matchAll(
    /\b(?:const|let|var)\s+([a-zA-Z_$][a-zA-Z0-9_$]*)\s*(?::[^=;\n]+)?=\s*(?:async\s+)?(?:\([^)]*\)|[a-zA-Z_$][a-zA-Z0-9_$]*)\s*(?::[^{=;\n]+)?=>\s*\{/g,
  )) {
    const name = m[1];
    const openBrace = m.index + m[0].length - 1;
    const closeBrace = findBalancedDelimiter(codeOnly, openBrace, '{', '}');
    if (closeBrace === -1) continue;
    const body = codeOnly.slice(openBrace, closeBrace + 1);
    if (HOT_RENDER_FN_NAME_PATTERN.test(name) || GL_DRAW_CALL_PATTERN.test(body)) {
      ranges.push({ start: openBrace, end: closeBrace + 1, label: name });
    }
  }

  // 4) 类或对象方法：renderFrame(...) { ... }
  for (const m of codeOnly.matchAll(
    /(?:^|[\n;{,])\s*(?:(?:public|private|protected|readonly|static|async)\s+)*([a-zA-Z_$][a-zA-Z0-9_$]*)\s*(?:<[^>]*>)?\s*\(/gm,
  )) {
    const name = m[1];
    if (JS_CONTROL_KEYWORDS.has(name)) continue;
    const openParen = m.index + m[0].length - 1;
    const closeParen = findBalancedDelimiter(codeOnly, openParen, '(', ')');
    if (closeParen === -1) continue;
    const openBrace = findOpeningBraceAfterSignature(codeOnly, closeParen + 1);
    if (openBrace === -1) continue;
    const closeBrace = findBalancedDelimiter(codeOnly, openBrace, '{', '}');
    if (closeBrace === -1) continue;
    const body = codeOnly.slice(openBrace, closeBrace + 1);
    if (HOT_RENDER_FN_NAME_PATTERN.test(name) || GL_DRAW_CALL_PATTERN.test(body)) {
      ranges.push({ start: openBrace, end: closeBrace + 1, label: name });
    }
  }

  return ranges;
}

function scanChunkForGlSyncStalls({
  rawChunk,
  baseLineOffset,
  relFile,
  lines,
  suppressions,
  record,
}) {
  const codeOnly = stripJsCommentsAndLiterals(rawChunk, { stripLiterals: true });
  GL_SYNC_STALL_PATTERN.lastIndex = 0;
  const matches = [...codeOnly.matchAll(GL_SYNC_STALL_PATTERN)];
  if (matches.length === 0) return;

  const hotRanges = findGlHotRenderRanges(codeOnly);
  if (hotRanges.length === 0) return;

  for (const m of matches) {
    const hitRange = hotRanges.find((r) => m.index >= r.start && m.index < r.end);
    if (!hitRange) continue;
    const apiName = m[1];
    const line = baseLineOffset + lineNumberAt(codeOnly, m.index);
    record({
      ruleId: 'no-gl-sync-stall-in-render-loop',
      file: relFile,
      line,
      snippet: lineSnippet(lines, line),
      reason: `渲染热路径 \`${hitRange.label}\` 内调用了 \`gl.${apiName}()\`，会在 ANGLE/Metal/WKWebView 中强制触发同步 CPU-GPU 管线屏障`,
      fixHint:
        '移除每帧渲染路径中的 `gl.getError()` / `gl.readPixels()` / `gl.finish()`；仅在初始化或诊断测试阶段检查错误。',
      suppressions,
    });
  }
}

/**
 * 规则 17：禁止在渲染热路径与 rAF 回调内调用 WebGL 同步屏障 API。
 */
function auditGlSyncStalls({ rootDir, record }) {
  const studioSrc = resolve(rootDir, 'apps', 'studio', 'src');
  const candidates = [];
  for (const fullPath of collectFiles(studioSrc, new Set(['.ts', '.js', '.svelte']))) {
    const rel = toPosix(relative(rootDir, fullPath));
    if (isTestOrFixturePath(rel)) continue;
    candidates.push(fullPath);
  }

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
    const ext = extname(fullPath).toLowerCase();

    if (ext === '.svelte') {
      const scriptBlocks = extractSvelteScriptBlocks(stripHtmlComments(source));
      for (const blk of scriptBlocks) {
        scanChunkForGlSyncStalls({
          rawChunk: blk.content,
          baseLineOffset: blk.baseLineOffset,
          relFile,
          lines,
          suppressions,
          record,
        });
      }
    } else {
      scanChunkForGlSyncStalls({
        rawChunk: source,
        baseLineOffset: 0,
        relFile,
        lines,
        suppressions,
        record,
      });
    }
  }

  return candidates.length;
}

const LAYOUT_FORCING_READ_PATTERN =
  /(?:\.\s*(getBoundingClientRect)\s*\(|\b(getComputedStyle)\s*\(|\.\s*(offsetWidth|scrollWidth)\b)/g;

function maskSafeSubregionsInsideEffect(body) {
  const chars = [...body];

  // 1) untrack(...) 调用体
  for (const m of body.matchAll(/\buntrack\s*\(/g)) {
    const openParen = m.index + m[0].length - 1;
    const closeParen = findBalancedDelimiter(body, openParen, '(', ')');
    if (closeParen !== -1) {
      maskRangePreservingNewlines(chars, m.index, closeParen + 1);
    }
  }

  // 2) 异步调度或 Observer/事件监听回调注册（并非 $effect 同步回流）
  for (const m of body.matchAll(
    /(?:\b(?:requestAnimationFrame|queueMicrotask|setTimeout|setInterval|addEventListener)\s*\(|\bnew\s+(?:ResizeObserver|IntersectionObserver|MutationObserver)\s*\()/g,
  )) {
    const openParen = m.index + m[0].length - 1;
    const closeParen = findBalancedDelimiter(body, openParen, '(', ')');
    if (closeParen !== -1) {
      maskRangePreservingNewlines(chars, openParen, closeParen + 1);
    }
  }

  // 3) 清理函数返回：return () => { ... } / return () => expr; / return function(...) { ... }
  for (const m of body.matchAll(
    /\breturn\s+(?:async\s+)?(?:\([^)]*\)\s*(?::[^{=;\n]+)?=>|[a-zA-Z_$][a-zA-Z0-9_$]*\s*=>|function\b[^{]*\{)/g,
  )) {
    const matched = m[0];
    if (matched.endsWith('{')) {
      const openBrace = m.index + matched.length - 1;
      const closeBrace = findBalancedDelimiter(body, openBrace, '{', '}');
      if (closeBrace !== -1) {
        maskRangePreservingNewlines(chars, m.index, closeBrace + 1);
      }
      continue;
    }
    let cursor = m.index + matched.length;
    while (cursor < body.length && /\s/.test(body[cursor])) cursor += 1;
    if (body[cursor] === '{') {
      const closeBrace = findBalancedDelimiter(body, cursor, '{', '}');
      if (closeBrace !== -1) {
        maskRangePreservingNewlines(chars, m.index, closeBrace + 1);
      }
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
  // 抹除局部变量声明初始化 `const/let/var x[: T] =`，保留真正的状态回写与属性赋值
  const withoutDeclInit = maskedEffectBody.replace(
    /\b(?:const|let|var)\s+(?:[a-zA-Z_$][a-zA-Z0-9_$]*|\{[^}]*\}|\[[^\]]*\])(?:\s*:\s*[^=;\n]+)?\s*=/g,
    (m) => m.replace(/[^\n]/g, ' '),
  );
  if (/\.style\.(?:setProperty|removeProperty)\s*\(/.test(withoutDeclInit)) return true;
  if (/(?:\+=|-=|\*=|\/=|%=|\?\?=|\|\|=|&&=)/.test(withoutDeclInit)) return true;
  return /(?<![=!<>+\-*/%&|^])=(?![=>])/.test(withoutDeclInit);
}

/**
 * 规则 16、18、19、20：单个 `.svelte` 文件的解耦与性能守门员。
 */
function auditSvelteDecouplingAndPerf({
  source,
  masked,
  tags,
  relFile,
  lines,
  suppressions,
  record,
}) {
  // 规则 18：no-svg-blur-filter-in-hot-chart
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

  // 规则 20：no-unbounded-component-bloat
  let totalScriptLines = 0;
  for (const blk of scriptBlocks) {
    const trimmed = blk.content.replace(/^\r?\n/, '').replace(/\r?\n$/, '');
    if (trimmed.length > 0) {
      totalScriptLines += trimmed.split('\n').length;
    }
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

  // 规则 16：no-raw-transport-in-ui-components（模板表达式中的 .getTransport()）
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

    // 规则 16A：.getTransport()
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

    // 规则 16B：从 transport 模块导入 normalizeCommandError
    for (const m of noComments.matchAll(
      /\bimport\s+(?:type\s+)?\{[\s\S]*?\bnormalizeCommandError\b[\s\S]*?\}\s+from\s+['"][^'"]*transport[^'"]*['"]/g,
    )) {
      const tokenOffset = m.index + m[0].indexOf('normalizeCommandError');
      const line = blk.baseLineOffset + lineNumberAt(noComments, tokenOffset);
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

    // 规则 19：no-untracked-effect-reflow-loop
    for (const m of codeOnly.matchAll(/\$effect(?:\.pre)?\s*\(/g)) {
      const openParen = m.index + m[0].length - 1;
      const closeParen = findBalancedDelimiter(codeOnly, openParen, '(', ')');
      if (closeParen === -1) continue;
      const callInner = codeOnly.slice(openParen + 1, closeParen);
      const braceRel = callInner.indexOf('{');
      if (braceRel === -1) continue;
      const openBrace = openParen + 1 + braceRel;
      const closeBrace = findBalancedDelimiter(codeOnly, openBrace, '{', '}');
      if (closeBrace === -1 || closeBrace > closeParen) continue;

      const effectBody = codeOnly.slice(openBrace + 1, closeBrace);
      const maskedBody = maskSafeSubregionsInsideEffect(effectBody);
      LAYOUT_FORCING_READ_PATTERN.lastIndex = 0;
      const layoutHits = [...maskedBody.matchAll(LAYOUT_FORCING_READ_PATTERN)];
      if (layoutHits.length === 0) continue;
      if (!hasSyncStateOrDomWrite(maskedBody)) continue;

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

/**
 * 执行全仓 UI 架构静态审计。
 */
export function runArchitectureAudit({ rootDir = DEFAULT_ROOT_DIR, ruleFilter = null } = {}) {
  const start = performance.now();
  const absRoot = resolve(rootDir);
  const studioSrc = resolve(absRoot, 'apps', 'studio', 'src');

  const violations = [];
  let suppressedCount = 0;

  const record = ({
    ruleId,
    severity,
    file,
    line,
    snippet,
    reason,
    fixHint,
    suppressions,
    extraSuppressions = [],
  }) => {
    if (ruleFilter && !ruleFilter.has(ruleId)) return;
    const suppressed =
      isSuppressed(suppressions, line, ruleId) ||
      extraSuppressions.some((item) => isSuppressed(item.suppressions, item.line, ruleId));
    if (suppressed) {
      suppressedCount += 1;
      return;
    }
    const def = RULE_DEFINITIONS.find((r) => r.id === ruleId);
    violations.push({
      ruleId,
      severity: severity ?? def?.severity ?? 'error',
      file,
      line,
      snippet,
      reason,
      fixHint,
    });
  };

  // 1. 扫描全局 CSS 文件（apps/studio/src/**/*.css）
  const cssFiles = collectFiles(studioSrc, new Set(['.css']));
  const globalClassTransformRules = new Map();

  for (const fullPath of cssFiles) {
    const relFile = toPosix(relative(absRoot, fullPath));
    const source = readFileSync(fullPath, 'utf8');
    const lines = source.split('\n');
    const suppressions = parseSuppressions(source);
    const { rules, keyframes } = parseCssRules(source, 0);
    const classMap = auditCssRules({
      rules,
      keyframes,
      relFile,
      lines,
      suppressions,
      isSvelteFile: false,
      record,
    });
    for (const [cls, entries] of classMap.entries()) {
      if (!globalClassTransformRules.has(cls)) globalClassTransformRules.set(cls, []);
      globalClassTransformRules.get(cls).push(...entries);
    }
  }

  // 2. 扫描全部 Svelte 组件（排除 __tests__）
  const svelteFiles = collectFiles(studioSrc, new Set(['.svelte'])).filter(
    (p) => !toPosix(p).includes('/__tests__/'),
  );
  for (const fullPath of svelteFiles) {
    const relFile = toPosix(relative(absRoot, fullPath));
    auditSvelteFile({ fullPath, relFile, globalClassTransformRules, record });
  }

  // 3. 扫描 Rust 原生玻璃与主题桥接文件
  const scannedRust = auditRustGlassAndTheme({ rootDir: absRoot, record });

  // 4. 扫描全仓源码注释（规则 9：禁止泄漏临时批次/任务标号）
  const scannedComments = auditProcessTaskIdComments({ rootDir: absRoot, record });

  // 5. 扫描已弃用 Web / Node.js / MediaQueryList API（规则 11）
  const scannedWebNodeApi = auditDeprecatedWebNodeApis({ rootDir: absRoot, record });

  // 6. 扫描 apps/studio/vite*.ts 已弃用配置键（规则 12）
  const scannedViteConfig = auditDeprecatedViteConfigs({ rootDir: absRoot, record });

  // 7. 扫描 apps/studio/src 生产源码禁止私存 localStorage/sessionStorage（规则 13）
  const scannedBusinessWebStorage = auditBusinessWebStorage({ rootDir: absRoot, record });

  // 8. 扫描传输网关外直接引用 @tauri-apps/api/* 或 __TAURI_INTERNALS__（规则 15）
  const scannedDirectTauriApi = auditDirectTauriApiUsage({ rootDir: absRoot, record });

  // 9. 扫描 WebGL 渲染热路径同步屏障（规则 17）
  const scannedGlSyncStalls = auditGlSyncStalls({ rootDir: absRoot, record });

  // 按严重级别 -> 文件路径 -> 行号稳定排序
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
      css: cssFiles.length,
      svelte: svelteFiles.length,
      rust: scannedRust,
      comments: scannedComments,
      webNodeApi: scannedWebNodeApi,
      viteConfig: scannedViteConfig,
      businessWebStorage: scannedBusinessWebStorage,
      directTauriApi: scannedDirectTauriApi,
      glSyncStalls: scannedGlSyncStalls,
      total:
        cssFiles.length +
        svelteFiles.length +
        scannedRust +
        scannedComments +
        scannedWebNodeApi +
        scannedViteConfig +
        scannedBusinessWebStorage +
        scannedDirectTauriApi +
        scannedGlSyncStalls,
    },
    durationMs,
    rules: RULE_DEFINITIONS,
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
  const stats = `扫描 CSS ${report.scannedFiles.css} / Svelte ${report.scannedFiles.svelte} / Rust ${report.scannedFiles.rust} / 全仓注释 ${report.scannedFiles.comments} 个文件，耗时 ${report.durationMs.toFixed(1)}ms`;

  if (errors === 0 && warnings === 0) {
    const supNote = suppressed > 0 ? `，白名单放行 ${suppressed} 处` : '';
    console.log(`✓ UI 架构守门员校验通过（0 违规，0 警告${supNote}；${stats}）`);
    return;
  }

  const headerIcon = errors > 0 ? '✗' : '!';
  const out = errors > 0 ? console.error : console.log;
  out(`${headerIcon} UI 架构守门员发现 ${errors} 项错误、${warnings} 项警告（${stats}）：`);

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

  const report = runArchitectureAudit({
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
