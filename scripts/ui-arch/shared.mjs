/**
 * UI 架构守门员共享常量、路径/行号工具、豁免协议与 `.svelte` 代码块调度辅助。
 */

import { existsSync, readdirSync, statSync } from 'node:fs';
import { extname, join, sep } from 'node:path';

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
    id: 'no-deprecated-web-node-api',
    severity: 'error',
    summary: '禁止已弃用的 Web / Node.js / MediaQueryList 遗留 API',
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
    id: 'no-unbounded-file-bloat',
    severity: 'error',
    summary: '限制前端生产 .ts/.svelte 单文件行数不得超过 800 L（存量按只减不增棘轮上限收敛）',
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

export const KNOWN_RULE_IDS = new Set(RULE_DEFINITIONS.map((r) => r.id));

export function toPosix(p) {
  return p.split(sep).join('/');
}

export function escapeRegExp(str) {
  return str.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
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

export function lineNumberAt(text, index) {
  const target = Math.min(index, text.length);
  if (target <= 0) return 1;
  const offsets = getNewlineOffsets(text);
  let lo = 0;
  let hi = offsets.length;
  while (lo < hi) {
    const mid = (lo + hi) >>> 1;
    if (offsets[mid] < target) lo = mid + 1;
    else hi = mid;
  }
  return lo + 1;
}

export function lineSnippet(lines, lineNum) {
  const trimmed = (lines[lineNum - 1] ?? '').trim();
  return trimmed.length > 160 ? `${trimmed.slice(0, 157)}...` : trimmed;
}

export function collectFiles(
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

export function parseSuppressions(content) {
  const suppressions = new Map();
  if (!/arch-guard-ignore/i.test(content)) return suppressions;
  const pattern =
    /(?:\/\*|\/\/|<!--)\s*arch-guard-ignore:\s*([a-z0-9-]+)\s*\(([^)\n]+)\)\s*(?:\*\/|-->)?/gi;

  const lines = content.split('\n');
  for (let idx = 0; idx < lines.length; idx += 1) {
    const lineNum = idx + 1;
    for (const match of lines[idx].matchAll(pattern)) {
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

export function isSuppressed(suppressions, line, ruleId) {
  const set = suppressions.get(line);
  return set ? set.has(ruleId) : false;
}

export function isTestFilePath(posixRelPath) {
  return (
    posixRelPath.includes('/__tests__/') ||
    posixRelPath.startsWith('__tests__/') ||
    /\.test\.[a-z0-9]+$/i.test(posixRelPath)
  );
}

export function isTestOrFixturePath(posixRelPath) {
  return (
    isTestFilePath(posixRelPath) ||
    posixRelPath.includes('/__fixtures__/') ||
    posixRelPath.startsWith('__fixtures__/') ||
    /\.spec\.[a-z0-9]+$/i.test(posixRelPath)
  );
}

export function findBalancedDelimiter(src, openIdx, openCh, closeCh) {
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

export function maskRangePreservingNewlines(chars, start, end) {
  const bound = Math.min(end, chars.length);
  for (let i = Math.max(0, start); i < bound; i += 1) {
    if (chars[i] !== '\n') chars[i] = ' ';
  }
}
