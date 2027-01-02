/**
 * UI 架构守门员 CSS 与 Svelte 模板样式规则模块。
 *
 * 覆盖 tw4-double-transform、no-transition-all、no-wkwebview-backdrop-svg-url、
 * no-hidden-svg-defs-opacity-zero、no-low-contrast-disabled-opacity、
 * no-inline-color-scheme-override、no-legacy-svg-displacement-portal、
 * no-descender-clip-leading-none、no-uncontrolled-focus-within-ring、
 * no-ungated-hover-transform。
 */

import {
  extractClassAttrText,
  extractSvelteStyleBlocks,
  scanSvelteOpenTags,
  stripCssComments,
} from './lexers.mjs';
import { lineNumberAt, lineSnippet, parseSuppressions } from './shared.mjs';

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
      declarations.push({
        prop: raw.slice(0, colonIdx).trim().toLowerCase(),
        value: raw.slice(colonIdx + 1).trim(),
        line: lineOffset + lineNumberAt(bodyText, start),
        raw,
      });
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

function extractSubjectClasses(selectorList) {
  const classes = new Set();
  for (const part of selectorList.split(',')) {
    const trimmed = part.trim();
    if (!trimmed) continue;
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

function extractTailwindTransformOps(classText) {
  const ops = new Set();
  if (/(?:^|[\s"'`:![])-?translate-(?:x|y|z|full|px|\d|\[)/i.test(classText)) ops.add('translate');
  if (/(?:^|[\s"'`:![])-?scale-(?:x|y|z|\d|\[)/i.test(classText)) ops.add('scale');
  if (/(?:^|[\s"'`:![])-?rotate-(?:x|y|z|\d|\[)/i.test(classText)) ops.add('rotate');
  return ops;
}

export function parseCssRules(cssText, baseLineOffset = 0) {
  const clean = stripCssComments(cssText);
  const rules = [];
  const keyframes = new Map();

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
          keyframes.set(kfMatch[1], {
            ops: extractTransformOpsFromText(clean.slice(bodyStart, bodyEnd)),
            line: headerLine,
          });
        } else if (/^@(?:media|supports|layer|container)\b/i.test(header)) {
          parseBlock(bodyStart, bodyEnd, {
            hoverMedia:
              context.hoverMedia ||
              (/^@media\b/i.test(header) && /\bhover\s*:\s*hover\b/i.test(header)),
            reducedMotion:
              context.reducedMotion ||
              (/^@media\b/i.test(header) &&
                /\bprefers-reduced-motion\s*:\s*reduce\b/i.test(header)),
          });
        }
      } else {
        rules.push({
          selector: header.replace(/\s+/g, ' ').trim(),
          line: headerLine,
          declarations: parseCssDeclarations(
            clean.slice(bodyStart, bodyEnd),
            baseLineOffset + lineNumberAt(clean, bodyStart) - 1,
          ),
          inHoverMedia: context.hoverMedia,
          inReducedMotion: context.reducedMotion,
        });
      }
      i = j;
    }
  }

  parseBlock(0, clean.length, { hoverMedia: false, reducedMotion: false });
  return { rules, keyframes };
}

export function auditCssRules({
  rules,
  keyframes,
  relFile,
  lines,
  suppressions,
  isSvelteFile,
  record,
}) {
  const classTransformRules = new Map();

  for (const rule of rules) {
    const subjectClasses = extractSubjectClasses(rule.selector);
    const declOps = new Map();
    const standaloneProps = new Set();

    for (const decl of rule.declarations) {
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

      if (decl.prop === 'translate' && decl.value !== 'none') standaloneProps.add('translate');
      if (decl.prop === 'scale' && decl.value !== 'none') standaloneProps.add('scale');
      if (decl.prop === 'rotate' && decl.value !== 'none') standaloneProps.add('rotate');

      if (decl.prop === 'transform' && decl.value !== 'none') {
        const ops = extractTransformOpsFromText(decl.value);
        for (const op of ops) declOps.set(op, decl);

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

export function auditSvelteTemplateAndCss({
  source,
  relFile,
  globalClassTransformRules,
  auditDecouplingAndPerf,
  record,
}) {
  const lines = source.split('\n');
  const suppressions = parseSuppressions(source);

  const localClassTransformRules = new Map();
  const styleBlocks = extractSvelteStyleBlocks(source);
  const parsedStyleRules = [];
  for (const blk of styleBlocks) {
    const { rules, keyframes } = parseCssRules(blk.content, blk.baseLineOffset);
    parsedStyleRules.push(rules);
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

  const { tags, masked } = scanSvelteOpenTags(source);

  const hiddenSvgClasses = new Set();
  for (const rules of parsedStyleRules) {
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

  for (const tag of tags) {
    if (tag.tagName.toLowerCase() !== 'svg' || tag.selfClosing) continue;
    const closeIdx = masked.indexOf('</svg>', tag.end);
    if (closeIdx === -1) continue;
    if (!/<(?:defs|filter)\b/i.test(masked.slice(tag.end, closeIdx))) continue;

    const classText = extractClassAttrText(tag.attrs);
    const badStyleClass = (classText.match(/[a-zA-Z_-][a-zA-Z0-9_-]*/g) ?? []).find((t) =>
      hiddenSvgClasses.has(t),
    );
    const hidden =
      /(?:^|[\s"'`:!])opacity-0(?=$|[\s"'`\]])/.test(classText) ||
      /(?:^|[\s"'`:!])hidden(?=$|[\s"'`\]])/.test(classText) ||
      /(?:^|[\s"'`:!])[wh]-0(?=$|[\s"'`\]])/.test(classText) ||
      /\b(?:width|height)\s*=\s*(?:"0"|'0'|\{\s*0\s*\})/.test(tag.attrs) ||
      /\bstyle:opacity\s*=\s*\{\s*0\s*\}/.test(tag.attrs) ||
      /\bstyle\s*=[\s\S]*?(?<![-\w])opacity\s*:\s*0(?:\.0+)?(?=[;\s"'`]|$)/.test(tag.attrs) ||
      /\bstyle\s*=[\s\S]*?(?<![-\w])display\s*:\s*none\b/i.test(tag.attrs) ||
      Boolean(badStyleClass);

    if (hidden) {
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

  auditDecouplingAndPerf({ source, masked, tags, relFile, lines, suppressions, record });

  const reportedCssCrossConflicts = new Set();
  for (const tag of tags) {
    const classText = extractClassAttrText(tag.attrs);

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

    const twOps = extractTailwindTransformOps(classText);
    if (twOps.size > 0) {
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
