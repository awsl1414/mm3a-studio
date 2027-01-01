#!/usr/bin/env node
import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import test from 'node:test';
import { fileURLToPath } from 'node:url';
import {
  COMPONENT_SCRIPT_ERROR_MAX_LINES,
  COMPONENT_SCRIPT_RATCHET_LIMITS,
  COMPONENT_SCRIPT_WARN_MAX_LINES,
  extractCommentLines,
  matchProcessTaskIdInComment,
  parseSuppressions,
  RULE_DEFINITIONS,
  runArchitectureAudit,
} from '../verify_ui_architecture.mjs';

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const REPO_ROOT = path.resolve(__dirname, '..', '..');
const CLI_PATH = path.resolve(__dirname, '..', 'verify_ui_architecture.mjs');

/**
 * 创建隔离的临时项目目录并写入指定文件，测试完成后自动清理。
 */
function withTempProject(files, fn) {
  const dir = mkdtempSync(path.join(os.tmpdir(), 'mm3a-ui-arch-guard-'));
  try {
    for (const [relPath, content] of Object.entries(files)) {
      const fullPath = path.join(dir, relPath);
      mkdirSync(path.dirname(fullPath), { recursive: true });
      writeFileSync(fullPath, content, 'utf8');
    }
    return fn(dir);
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
}

test('RULE_DEFINITIONS 包含全部 21 条 error 架构红线与 2 条 warning 护栏', () => {
  const ids = new Set(RULE_DEFINITIONS.map((r) => r.id));
  const requiredErrors = [
    'tw4-double-transform',
    'no-transition-all',
    'no-wkwebview-backdrop-svg-url',
    'no-hidden-svg-defs-opacity-zero',
    'no-whole-window-clear-glass',
    'no-unconditional-set-theme-override',
    'no-low-contrast-disabled-opacity',
    'no-inline-color-scheme-override',
    'no-process-task-id-in-comments',
    'no-svelte-deprecated-syntax',
    'no-deprecated-web-node-api',
    'no-deprecated-vite-config',
    'no-business-localstorage',
    'no-legacy-svg-displacement-portal',
    'no-direct-tauri-api-outside-transport',
    'no-raw-transport-in-ui-components',
    'no-gl-sync-stall-in-render-loop',
    'no-svg-blur-filter-in-hot-chart',
    'no-untracked-effect-reflow-loop',
    'no-unbounded-component-bloat',
    'no-descender-clip-leading-none',
  ];
  for (const id of requiredErrors) {
    const def = RULE_DEFINITIONS.find((r) => r.id === id);
    assert.ok(def, `缺少核心规则 ${id}`);
    assert.equal(def.severity, 'error');
  }
  assert.ok(ids.has('no-uncontrolled-focus-within-ring'));
  assert.ok(ids.has('no-ungated-hover-transform'));
});

// ============================================================================
// Rule 1: tw4-double-transform
// ============================================================================

test('tw4-double-transform: 精确拦截 .eq-fader-cap 类 Tailwind v4 translate 与 CSS transform 双重叠加', () => {
  withTempProject(
    {
      'apps/studio/src/app.css': `
.eq-fader-slot:hover .eq-fader-cap {
  transform: translate(-50%, -50%) scale(1.08);
}
`,
      'apps/studio/src/components/EqStrip.svelte': `
<span
  class="eq-fader-cap absolute left-1/2 -translate-x-1/2 -translate-y-1/2"
  style={\`top:\${pct}%;\`}
></span>
`,
    },
    (rootDir) => {
      const report = runArchitectureAudit({ rootDir });
      const hits = report.violations.filter((v) => v.ruleId === 'tw4-double-transform');
      assert.equal(hits.length, 1);
      assert.equal(hits[0].file, 'apps/studio/src/app.css');
      assert.equal(hits[0].line, 3);
      assert.match(hits[0].reason, /EqStrip\.svelte:2/);
    },
  );
});

test('tw4-double-transform: 拦截同元素内联 style:transform 与 Tailwind scale/rotate 双重叠加', () => {
  withTempProject(
    {
      'apps/studio/src/components/BadInline.svelte': `
<div class="scale-105 rotate-6" style:transform={\`scale(\${s}) rotate(12deg)\`}></div>
`,
    },
    (rootDir) => {
      const report = runArchitectureAudit({ rootDir });
      const hits = report.violations.filter((v) => v.ruleId === 'tw4-double-transform');
      assert.equal(hits.length, 1);
      assert.equal(hits[0].file, 'apps/studio/src/components/BadInline.svelte');
      assert.equal(hits[0].line, 2);
    },
  );
});

test('tw4-double-transform: 拦截同一 CSS 规则混用独立 translate 属性与 transform: translate(...)', () => {
  withTempProject(
    {
      'apps/studio/src/app.css': `
.bad-box {
  translate: -50% -50%;
  transform: translate(-50%, -50%) scale(1.05);
}
`,
    },
    (rootDir) => {
      const report = runArchitectureAudit({ rootDir });
      const hits = report.violations.filter((v) => v.ruleId === 'tw4-double-transform');
      assert.equal(hits.length, 1);
      assert.equal(hits[0].line, 4);
    },
  );
});

test('tw4-double-transform: 正例放行正交变换（Tailwind translate + CSS transform: scale）', () => {
  withTempProject(
    {
      'apps/studio/src/app.css': `
@media (hover: hover) and (pointer: fine) {
  .eq-fader-slot:hover .eq-fader-cap {
    transform: scale(1.08);
  }
}
@keyframes modal-in {
  from { transform: scale(0.95); }
  to { transform: scale(1); }
}
.modal-panel {
  animation: modal-in 200ms ease both;
}
`,
      'apps/studio/src/components/GoodModal.svelte': `
<span class="eq-fader-cap absolute left-1/2 -translate-x-1/2 -translate-y-1/2"></span>
<div class="modal-panel fixed top-1/2 left-1/2 -translate-x-1/2 -translate-y-1/2"></div>
`,
    },
    (rootDir) => {
      const report = runArchitectureAudit({ rootDir });
      assert.equal(report.summary.errors, 0);
      assert.equal(report.summary.warnings, 0);
    },
  );
});

// ============================================================================
// Rule 2: no-transition-all
// ============================================================================

test('no-transition-all: 拦截 Tailwind transition-all 与 CSS transition: all，放行注释与精确过渡', () => {
  withTempProject(
    {
      'apps/studio/src/app.css': `
/* 严禁 transition: all */
.good-btn {
  transition-property: transform, opacity, background-color;
  transition-duration: 140ms;
}
.bad-btn {
  transition: all 200ms ease;
}
`,
      'apps/studio/src/components/Btn.svelte': `
<button class="transition-colors duration-150">OK</button>
<button class="hover:bg-red-500 transition-all duration-200">Bad</button>
`,
    },
    (rootDir) => {
      const report = runArchitectureAudit({ rootDir });
      const hits = report.violations.filter((v) => v.ruleId === 'no-transition-all');
      assert.equal(hits.length, 2);
      assert.equal(hits[0].file, 'apps/studio/src/app.css');
      assert.equal(hits[0].line, 8);
      assert.equal(hits[1].file, 'apps/studio/src/components/Btn.svelte');
      assert.equal(hits[1].line, 3);
    },
  );
});

// ============================================================================
// Rule 3: no-wkwebview-backdrop-svg-url
// ============================================================================

test('no-wkwebview-backdrop-svg-url: 拦截 backdrop-filter: url(#...) 并放行常规 blur 与 filter: url(#...)', () => {
  withTempProject(
    {
      'apps/studio/src/lib/liquid-glass.css': `
.good-glass {
  -webkit-backdrop-filter: blur(20px) saturate(185%);
  backdrop-filter: blur(20px) saturate(185%);
}
.good-rim {
  filter: url(#mm3a-liquid-refract);
}
.bad-glass {
  backdrop-filter: url(#mm3a-lens-capsule) blur(4px);
}
`,
      'apps/studio/src/components/Card.svelte': `
<div style="backdrop-filter: url(#lens);"></div>
`,
    },
    (rootDir) => {
      const report = runArchitectureAudit({ rootDir });
      const hits = report.violations.filter((v) => v.ruleId === 'no-wkwebview-backdrop-svg-url');
      assert.equal(hits.length, 2);
      assert.equal(hits[0].file, 'apps/studio/src/components/Card.svelte');
      assert.equal(hits[1].file, 'apps/studio/src/lib/liquid-glass.css');
      assert.equal(hits[1].line, 10);
    },
  );
});

// ============================================================================
// Rule 4: no-hidden-svg-defs-opacity-zero
// ============================================================================

test('no-hidden-svg-defs-opacity-zero: 拦截承载 <defs>/<filter> 的 <svg> 设 opacity-0 或 0x0，放行 1x1 屏幕外定位', () => {
  withTempProject(
    {
      'apps/studio/src/components/GoodDefs.svelte': `
<svg class="lg-defs-svg" width="1" height="1" aria-hidden="true">
  <defs><filter id="ok"><feGaussianBlur stdDeviation="2" /></filter></defs>
</svg>
<style>
  .lg-defs-svg { position: fixed; left: -9999px; width: 1px; height: 1px; }
</style>
`,
      'apps/studio/src/components/BadDefsOpacity.svelte': `
<svg class="opacity-0 pointer-events-none" width="1" height="1">
  <defs><filter id="bad1"></filter></defs>
</svg>
`,
      'apps/studio/src/components/BadDefsZeroSize.svelte': `
<svg class="w-0 h-0" aria-hidden="true">
  <defs><filter id="bad2"></filter></defs>
</svg>
`,
      'apps/studio/src/components/BadDefsCssOpacity.svelte': `
<svg class="hidden-defs" width="1" height="1">
  <defs><filter id="bad3"></filter></defs>
</svg>
<style>
  .hidden-defs { opacity: 0; }
</style>
`,
    },
    (rootDir) => {
      const report = runArchitectureAudit({ rootDir });
      const hits = report.violations.filter((v) => v.ruleId === 'no-hidden-svg-defs-opacity-zero');
      assert.equal(hits.length, 3);
      assert.deepEqual(
        hits.map((h) => h.file),
        [
          'apps/studio/src/components/BadDefsCssOpacity.svelte',
          'apps/studio/src/components/BadDefsOpacity.svelte',
          'apps/studio/src/components/BadDefsZeroSize.svelte',
        ],
      );
    },
  );
});

// ============================================================================
// Rule 5: no-whole-window-clear-glass
// ============================================================================

test('no-whole-window-clear-glass: 拦截 liquid_glass.rs 与 mm3a-macos-glass 中启用 Clear 风格，放行 Regular 与测试代码', () => {
  withTempProject(
    {
      'apps/studio/src-tauri/src/liquid_glass.rs': `
// 注释里提到 ResolvedGlassStyle::Clear 不应误报
fn resolve_native_optics() -> ResolvedGlassStyle {
    ResolvedGlassStyle::Clear
}

#[cfg(test)]
mod tests {
    #[test]
    fn test_never_clear() {
        let _ = ResolvedGlassStyle::Clear;
    }
}
`,
      'apps/studio/src-tauri/vendor/mm3a-macos-glass/src/lib.rs': `
pub enum NativeGlassStyle {
    Regular,
    Clear,
}
fn apply_good(style: NativeGlassStyle) -> NativeGlassStyle {
    match style {
        NativeGlassStyle::Regular | NativeGlassStyle::Clear => NativeGlassStyle::Regular,
    }
}
fn apply_bad(config: &NativeGlassConfig) -> isize {
    config.style.as_raw()
}
`,
    },
    (rootDir) => {
      const report = runArchitectureAudit({ rootDir });
      const hits = report.violations.filter((v) => v.ruleId === 'no-whole-window-clear-glass');
      assert.equal(hits.length, 2);
      assert.equal(hits[0].file, 'apps/studio/src-tauri/src/liquid_glass.rs');
      assert.equal(hits[0].line, 4);
      assert.equal(hits[1].file, 'apps/studio/src-tauri/vendor/mm3a-macos-glass/src/lib.rs');
      assert.equal(hits[1].line, 12);
    },
  );
});

// ============================================================================
// Rule 6: no-unconditional-set-theme-override
// ============================================================================

test('no-unconditional-set-theme-override: 拦截无 follow_system 检查直接 set_theme(Some(...))，放行经 follow_system 解析的调用', () => {
  withTempProject(
    {
      'apps/studio/src-tauri/src/liquid_glass.rs': `
fn apply_good(window: &WebviewWindow, params: &Params) {
    let _ = window.set_theme(params.window_theme);
}

fn apply_guarded(window: &WebviewWindow, follow_system: bool) {
    if !follow_system {
        let _ = window.set_theme(Some(tauri::Theme::Dark));
    }
}

fn apply_bad(window: &WebviewWindow) {
    let _ = window.set_theme(Some(tauri::Theme::Dark));
}

fn apply_bad_unused_flag(window: &WebviewWindow, follow_system: bool) {
    let _ = follow_system;
    let _ = window.set_theme(Some(tauri::Theme::Light));
}
`,
    },
    (rootDir) => {
      const report = runArchitectureAudit({ rootDir });
      const hits = report.violations.filter(
        (v) => v.ruleId === 'no-unconditional-set-theme-override',
      );
      assert.equal(hits.length, 2);
      assert.equal(hits[0].file, 'apps/studio/src-tauri/src/liquid_glass.rs');
      assert.equal(hits[0].line, 13);
      assert.equal(hits[1].line, 18);
    },
  );
});

// ============================================================================
// Rule 7: no-low-contrast-disabled-opacity
// ============================================================================

test('no-low-contrast-disabled-opacity: 拦截 disabled:opacity-40/45/50 与文本容器 opacity-45，放行装饰性光晕', () => {
  withTempProject(
    {
      'apps/studio/src/components/Controls.svelte': `
<button class="studio-disabled-surface">Good</button>
<div aria-hidden="true" class="pointer-events-none opacity-40 blur-2xl">Decorative Glow</div>
<button class="disabled:opacity-45 text-studio-ink">Bad Disabled</button>
<span class="opacity-45 text-xs">Bad Dim Label</span>
`,
    },
    (rootDir) => {
      const report = runArchitectureAudit({ rootDir });
      const hits = report.violations.filter((v) => v.ruleId === 'no-low-contrast-disabled-opacity');
      assert.equal(hits.length, 2);
      assert.equal(hits[0].line, 4);
      assert.equal(hits[1].line, 5);
    },
  );
});

// ============================================================================
// Rule 8: no-inline-color-scheme-override
// ============================================================================

test('no-inline-color-scheme-override: 拦截 .svelte 内 color-scheme 硬编码，放行 app.css 根主题与 prefers-color-scheme', () => {
  withTempProject(
    {
      'apps/studio/src/app.css': `
:root { color-scheme: dark; }
:root[data-theme="sakura-sky"] { color-scheme: light; }
`,
      'apps/studio/src/components/ThemeGood.svelte': `
<script>
  const mq = window.matchMedia('(prefers-color-scheme: dark)');
</script>
<div class="text-studio-ink">OK</div>
`,
      'apps/studio/src/components/ThemeBad.svelte': `
<div style="color-scheme: dark;">Inline Bad</div>
<style>
  .box { color-scheme: light; }
</style>
`,
    },
    (rootDir) => {
      const report = runArchitectureAudit({ rootDir });
      const hits = report.violations.filter((v) => v.ruleId === 'no-inline-color-scheme-override');
      assert.equal(hits.length, 2);
      assert.equal(hits[0].file, 'apps/studio/src/components/ThemeBad.svelte');
      assert.equal(hits[0].line, 2);
      assert.equal(hits[1].line, 4);
    },
  );
});

// ============================================================================
// Rule 9: no-process-task-id-in-comments
// ============================================================================

test('no-process-task-id-in-comments: 精准拦截 5 类源码注释中的临时任务/批次标号，跳过测试夹具与 docs/reports', () => {
  withTempProject(
    {
      'crates/mm3a-core/src/guard.rs': `
// W11: LedMode::VuRhythm 编码校验
/// 永久封锁 reg == 0x00（W7 P0-1）
/* 对齐 W2 Guard v2 拦截规则 */
const MSG: &str = "W11: 字符串字面量不是注释，不应误报";
`,
      'apps/studio/src/lib/store.ts': `
/** 供 Wave 3 整合工位一行引用的默认共享单例。 */
// REQ-42: 临时跟踪单号
export const tag = 'Wave 3 string literal is not a comment';
`,
      'apps/studio/src/components/Demo.svelte': `
<!-- Task W8-F 临时注释 -->
<div>Hello</div>
`,
      'firmware/tools/check.py': `
# W10 P1-2 负向拒收：非法长度直接返回
MSG = "# W10 P1-2 字符串内井号不是注释"
`,
      'scripts/helper.mjs': `
// Batch 2A 临时过渡兼容
export const ok = true;
`,
      'apps/studio/src/lib/__tests__/fixture.test.ts': `
// W11: 测试目录 __tests__ 应自动跳过
`,
      'docs/notes.md': `
<!-- Wave 3 文档目录应跳过 -->
`,
      'reports/summary.ts': `
// W10 P0-1 reports 目录应跳过
`,
    },
    (rootDir) => {
      const report = runArchitectureAudit({
        rootDir,
        ruleFilter: new Set(['no-process-task-id-in-comments']),
      });
      assert.equal(report.summary.errors, 8);
      assert.deepEqual(
        report.violations.map((v) => `${v.file}:${v.line}`),
        [
          'apps/studio/src/components/Demo.svelte:2',
          'apps/studio/src/lib/store.ts:2',
          'apps/studio/src/lib/store.ts:3',
          'crates/mm3a-core/src/guard.rs:2',
          'crates/mm3a-core/src/guard.rs:3',
          'crates/mm3a-core/src/guard.rs:4',
          'firmware/tools/check.py:2',
          'scripts/helper.mjs:2',
        ],
      );
    },
  );
});

test('no-process-task-id-in-comments: 严格零误报放行永久协议、硬件勘误、标准缩写与物理单位', () => {
  const safeComments = [
    '// ADR-002 / ADR-005 / ADR-007 永久架构决策记录',
    '// 勘误 E-01..E-16：HID 0x23 PRE_GAIN 写入会触发 SPI NOR 擦写',
    '// 洞位 C10 与 C15 仅在 v2-debug 启用，GAIA F0..F31 协议保持向后兼容',
    '// 严格遵循 W3C ARIA 1.2 radiogroup 键盘焦点规范（W3C: tabindex 要求）',
    '// macOS 27 WKWebView 与 WS2812B RGB 灯珠驱动说明',
    '// UTF-8 编码与 Windows Named Pipe 权限隔离',
    '// 额定输出功率 20W + 20W（峰值 30 W），ACM8625S 寄存器 P04:0x20..0x2F',
    '// 批处理 EQ 更新：Batch EQ update 需 8 段完整参数',
    '// Winbond W25Q16 16 Mbit SPI NOR Flash',
    '// arch-guard-ignore: no-process-task-id-in-comments (允许显式豁免示例)',
  ];
  for (const comment of safeComments) {
    assert.equal(
      matchProcessTaskIdInComment(comment),
      null,
      `合法技术注释不应触发误报：${comment}`,
    );
  }

  // 验证 Rust 字符字面量 '"' 与原始字符串不会破坏后续注释行号提取
  const rustSample = [
    'fn parse(c: char) -> bool {',
    "    let q = '\"';",
    '    let raw = r#"// W11: 原始字符串内部非注释"#;',
    '    // W11: 真正注释位于第 4 行',
    '    c == q && !raw.is_empty()',
    '}',
  ].join('\n');
  const extracted = extractCommentLines(rustSample, '.rs');
  assert.equal(extracted.length, 1);
  assert.equal(extracted[0].line, 4);
  assert.equal(matchProcessTaskIdInComment(extracted[0].text), 'W11');
});

// ============================================================================
// Rules 10, 11, 12 (error): Svelte 5 / Web & Node / Vite 8 弃用红线
// ============================================================================

test('no-svelte-deprecated-syntax: 正向拦截全部 Svelte 4 / 5.63 已弃用语法，负向放行 Svelte 5 Runes 与 $props class 解构别名', () => {
  withTempProject(
    {
      'apps/studio/src/components/GoodRunes.svelte': `
<script module lang="ts">
  export const MODULE_TAG = 'ok';
</script>
<script lang="ts">
  import type { Snippet } from 'svelte';
  let {
    class: className = '',
    active = false,
    children,
  }: { class?: string; active?: boolean; children?: Snippet } = $props();
  const items = [1, 2];
</script>
<div
  class={['box', className, { active }]}
  style:opacity={active ? 1 : 0.8}
  title="on:click class:foo use:bar let:baz"
>
  {#each items as item (item)}
    {const doubled = $derived(item * 2)}
    <button type="button" onclick={() => console.log(doubled)}>{doubled}</button>
  {/each}
  {@render children?.()}
</div>
`,
      'apps/studio/src/components/BadLegacy.svelte': `
<script context="module">
  export const legacy = true;
</script>
<script lang="ts">
  import { createEventDispatcher } from 'svelte';
  import { handlers } from 'svelte/legacy';
  export let label = 'bad';
  const dispatch = createEventDispatcher();
  const rest = $$restProps;
</script>
{#each [1] as n}
  {@const v = n + 1}
  {@debug v}
  <button on:click={() => dispatch('tap', v)} class:active={v > 1} use:tooltip let:item>
    {label} {$$props.id} {$$slots.default}
  </button>
  <svelte:component this={Comp} />
  <svelte:self />
  <svelte:fragment slot="footer" />
  <slot />
{/each}
`,
    },
    (rootDir) => {
      const report = runArchitectureAudit({
        rootDir,
        ruleFilter: new Set(['no-svelte-deprecated-syntax']),
      });
      const goodHits = report.violations.filter((v) => v.file.endsWith('GoodRunes.svelte'));
      assert.deepEqual(goodHits, [], `合法 Svelte 5 Runes 不应误报：${JSON.stringify(goodHits)}`);

      const badHits = report.violations.filter((v) => v.file.endsWith('BadLegacy.svelte'));
      assert.ok(badHits.length >= 16, `应拦截全部弃用项，实际命中 ${badHits.length} 项`);
      const reasons = badHits.map((v) => v.reason).join('\n');
      for (const expected of [
        'context="module"',
        'svelte/legacy',
        'createEventDispatcher',
        'export let',
        '$$restProps',
        '{@const',
        '{@debug',
        'on:click',
        'class:active',
        'use:tooltip',
        'let:item',
        '$$props',
        '$$slots',
        '<svelte:component>',
        '<svelte:self>',
        '<svelte:fragment>',
        '<slot>',
      ]) {
        assert.ok(reasons.includes(expected), `未命中预期的弃用语法：${expected}`);
      }
    },
  );
});

test('no-deprecated-web-node-api: 正向拦截 Web / Node / MediaQueryList 弃用 API，负向放行 process.removeListener 与现代标准 API', () => {
  withTempProject(
    {
      'apps/studio/src/lib/good-api.ts': `
export function ok(e: KeyboardEvent, text: string) {
  const mq = window.matchMedia('(prefers-color-scheme: dark)');
  const onChange = () => {};
  mq.addEventListener('change', onChange);
  mq.removeEventListener('change', onChange);
  const parsed = new URL('https://example.com');
  return [e.key, e.code, text.slice(0, 2), parsed.hostname];
}
`,
      'scripts/good-node.mjs': `
import { existsSync } from 'node:fs';
export function cleanup(fn) {
  process.removeListener('SIGINT', fn);
  process.addListener('SIGTERM', fn);
  return existsSync('package.json') ? Buffer.from('ok') : null;
}
`,
      'apps/studio/src/lib/bad-web.ts': `
export function bad(e: KeyboardEvent, text: string) {
  const p = navigator.platform;
  document.execCommand('copy');
  const part = text.substr(0, 3);
  const k = e.keyCode || e.charCode || e.which;
  const ev = window.event;
  document.write('x');
  const schemeQuery = window.matchMedia('(prefers-color-scheme: dark)');
  schemeQuery.addListener(() => {});
  schemeQuery.removeListener(() => {});
  window.matchMedia('(prefers-reduced-motion: reduce)').addListener(() => {});
  return [p, part, k, ev];
}
`,
      'scripts/bad-node.mjs': `
import punycode from 'node:punycode';
import fs from 'node:fs';
import url from 'node:url';
export function legacyNode() {
  const u = url.parse('https://example.com');
  const b = new Buffer('abc');
  fs.exists('a', () => {});
  return [punycode, u, b];
}
`,
    },
    (rootDir) => {
      const report = runArchitectureAudit({
        rootDir,
        ruleFilter: new Set(['no-deprecated-web-node-api']),
      });
      const goodHits = report.violations.filter(
        (v) => v.file.endsWith('good-api.ts') || v.file.endsWith('good-node.mjs'),
      );
      assert.deepEqual(
        goodHits,
        [],
        `合法标准 API 与 Node process.removeListener 不应误报：${JSON.stringify(goodHits)}`,
      );

      const badWebHits = report.violations.filter((v) => v.file.endsWith('bad-web.ts'));
      assert.equal(badWebHits.length, 11, `bad-web.ts 命中数不符：${JSON.stringify(badWebHits)}`);

      const badNodeHits = report.violations.filter((v) => v.file.endsWith('bad-node.mjs'));
      assert.equal(
        badNodeHits.length,
        4,
        `bad-node.mjs 命中数不符：${JSON.stringify(badNodeHits)}`,
      );
    },
  );
});

test('no-deprecated-vite-config: 正向拦截 rollupOptions / esbuildOptions / server.hmr 网络键，负向放行 server.ws 与 rolldownOptions', () => {
  withTempProject(
    {
      'apps/studio/vite.config.ts': `
import { defineConfig } from 'vite';
const host = process.env.TAURI_DEV_HOST;
export default defineConfig({
  server: {
    ws: host ? { protocol: 'ws', host, port: 1421 } : undefined,
    hmr: { overlay: false },
  },
  build: {
    rolldownOptions: {
      output: { codeSplitting: { groups: [] } },
    },
  },
});
`,
      'apps/studio/vite.legacy.ts': `
import { defineConfig } from 'vite';
const host = process.env.TAURI_DEV_HOST;
export default defineConfig({
  server: {
    hmr: host
      ? {
          protocol: 'ws',
          host,
          port: 1421,
          clientPort: 1421,
          path: '/hmr',
          timeout: 30000,
        }
      : undefined,
  },
  optimizeDeps: {
    esbuildOptions: { target: 'esnext' },
  },
  build: {
    rollupOptions: {
      input: {},
    },
  },
});
`,
    },
    (rootDir) => {
      const report = runArchitectureAudit({
        rootDir,
        ruleFilter: new Set(['no-deprecated-vite-config']),
      });
      const goodHits = report.violations.filter((v) => v.file.endsWith('vite.config.ts'));
      assert.deepEqual(
        goodHits,
        [],
        `合法 Vite 8 配置（server.ws / rolldownOptions / hmr.overlay）不应误报：${JSON.stringify(goodHits)}`,
      );

      const badHits = report.violations.filter((v) => v.file.endsWith('vite.legacy.ts'));
      assert.equal(badHits.length, 8, `vite.legacy.ts 命中数不符：${JSON.stringify(badHits)}`);
      const reasons = badHits.map((v) => v.reason).join('\n');
      for (const key of [
        'protocol',
        'host',
        'port',
        'clientPort',
        'path',
        'timeout',
        'esbuildOptions',
        'rollupOptions',
      ]) {
        assert.ok(reasons.includes(key), `未命中 Vite 8 弃用键：${key}`);
      }
    },
  );
});

// ============================================================================
// Rules 13 & 14 (warning): focus-within & ungated hover transform
// ============================================================================

test('warning 规则精确捕获未受控 :focus-within 焦点环与未门控 :hover transform，放行 :has(:focus-visible) 与 @media (hover: hover)', () => {
  withTempProject(
    {
      'apps/studio/src/app.css': `
.good:has(:focus-visible) .ring {
  outline: 2px solid cyan;
}
@media (hover: hover) and (pointer: fine) {
  .good:hover {
    transform: translateY(-1px);
  }
}
.bad:focus-within .ring {
  outline: 2px solid cyan;
}
.bad-hover:hover {
  transform: translateX(2px);
}
`,
    },
    (rootDir) => {
      const report = runArchitectureAudit({ rootDir });
      assert.equal(report.summary.errors, 0);
      assert.equal(report.summary.warnings, 2);
      assert.deepEqual(
        report.violations.map((v) => [v.ruleId, v.severity, v.line]),
        [
          ['no-uncontrolled-focus-within-ring', 'warning', 10],
          ['no-ungated-hover-transform', 'warning', 14],
        ],
      );
    },
  );
});

// ============================================================================
// 白名单注释协议（arch-guard-ignore）
// ============================================================================

test('arch-guard-ignore 仅放行带合法规则 ID 与充分理由的紧邻行，拒绝无理由静默绕过', () => {
  withTempProject(
    {
      'apps/studio/src/app.css': `
/* arch-guard-ignore: no-transition-all (兼容第三方动画库强制占位测试) */
.allowed-once {
  transition: all 100ms ease;
}
/* arch-guard-ignore: no-transition-all () */
.rejected-no-reason {
  transition: all 100ms ease;
}
`,
    },
    (rootDir) => {
      const report = runArchitectureAudit({ rootDir });
      assert.equal(report.summary.suppressed, 0);
      // 注释在 .allowed-once 上方，而声明在第 4 行（间隔一行），验证精确行距语义：
      // 写在声明上一行才生效！
      const hits = report.violations.filter((v) => v.ruleId === 'no-transition-all');
      assert.equal(hits.length, 2);
    },
  );

  withTempProject(
    {
      'apps/studio/src/app.css': `
.allowed-once {
  /* arch-guard-ignore: no-transition-all (临时过渡演示必须说明原因) */
  transition: all 100ms ease;
}
.rejected-empty-reason {
  /* arch-guard-ignore: no-transition-all (   ) */
  transition: all 100ms ease;
}
`,
    },
    (rootDir) => {
      const report = runArchitectureAudit({ rootDir });
      assert.equal(report.summary.suppressed, 1);
      const hits = report.violations.filter((v) => v.ruleId === 'no-transition-all');
      assert.equal(hits.length, 1);
      assert.equal(hits[0].line, 8);
    },
  );

  const parsed = parseSuppressions(
    '<!-- arch-guard-ignore: unknown-rule (reason here) -->\n<div />',
  );
  assert.equal(parsed.size, 0);
});

// ============================================================================
// CLI 接口与真实仓库端到端回归
// ============================================================================

test('CLI --json / --no-fail-on-error / --fail-on-warning 行为与退出码准确', () => {
  withTempProject(
    {
      'apps/studio/src/components/Bad.svelte': '<button class="transition-all">Bad</button>\n',
    },
    (rootDir) => {
      const strictRun = spawnSync(process.execPath, [CLI_PATH, '--root', rootDir, '--json'], {
        encoding: 'utf8',
      });
      assert.equal(strictRun.status, 1);
      const parsed = JSON.parse(strictRun.stdout);
      assert.equal(parsed.ok, false);
      assert.equal(parsed.summary.errors, 1);
      assert.equal(parsed.violations[0].ruleId, 'no-transition-all');

      const reportOnly = spawnSync(
        process.execPath,
        [CLI_PATH, '--root', rootDir, '--no-fail-on-error', '--json'],
        { encoding: 'utf8' },
      );
      assert.equal(reportOnly.status, 0);
    },
  );
});

test('真实仓库回归：快速完成全仓扫描，非 W8-C 文件 UI 零违规且规则 9 无误报', () => {
  const report = runArchitectureAudit({ rootDir: REPO_ROOT });
  assert.ok(report.scannedFiles.total >= 50, '应扫描至少 50 个前端与 Rust 源码文件');
  assert.ok(
    report.durationMs < 2000,
    `扫描耗时过高：${report.durationMs}ms（目标 < 300ms，放宽单测环境阈值至 2000ms）`,
  );

  // 除 W8-C 独占的 app.css（将在 W8-C 合入后修复）外，全仓 UI 架构规则必须 0 error 且 0 warning
  const nonW8cUiViolations = report.violations.filter(
    (v) => v.ruleId !== 'no-process-task-id-in-comments' && v.file !== 'apps/studio/src/app.css',
  );
  assert.deepEqual(
    nonW8cUiViolations,
    [],
    `非 W8-C 文件出现未修复 UI 架构违规：${JSON.stringify(nonW8cUiViolations, null, 2)}`,
  );

  // 守门员脚本自身必须 0 违规（不自相矛盾）
  const selfViolations = report.violations.filter(
    (v) => v.file === 'scripts/verify_ui_architecture.mjs',
  );
  assert.deepEqual(selfViolations, []);

  // 规则 9 任何命中都不得误伤 ADR/E-xx/W3C/WKWebView/WS2812B/UTF-8/Windows
  const commentHits = report.violations.filter(
    (v) => v.ruleId === 'no-process-task-id-in-comments',
  );
  for (const hit of commentHits) {
    assert.doesNotMatch(
      hit.reason,
      /`(?:ADR-\d+|E-\d+|W3C|WKWebView|WS2812B|UTF-8|Windows)`/,
      `规则 9 出现误报：${JSON.stringify(hit)}`,
    );
  }
});

// ============================================================================
// Rule 13 (error): no-business-localstorage
// ============================================================================

test('no-business-localstorage: 拦截生产 TS/Svelte 中 localStorage 与 sessionStorage 访问，放行 boot-hint.ts、测试与注释', () => {
  withTempProject(
    {
      'apps/studio/src/lib/boot-hint.ts': `
export function readBootHint() {
  return window.localStorage.getItem('mm3a-studio:boot-hint');
}
`,
      'apps/studio/src/lib/__tests__/store.test.ts': `
window.localStorage.clear();
sessionStorage.setItem('k', 'v');
`,
      'apps/studio/src/lib/good-store.ts': `
// 注释中提到 localStorage 与 sessionStorage 不应误报
export const note = 'localStorage string literal is safe';
`,
      'apps/studio/src/lib/bad-store.ts': `
export function leak() {
  window.localStorage.setItem('biz', '1');
  return sessionStorage.getItem('biz');
}
`,
      'apps/studio/src/components/BadView.svelte': `
<script lang="ts">
  const cached = localStorage.getItem('bad');
</script>
<div>{cached}</div>
`,
    },
    (rootDir) => {
      const report = runArchitectureAudit({
        rootDir,
        ruleFilter: new Set(['no-business-localstorage']),
      });
      assert.equal(report.summary.errors, 3);
      assert.deepEqual(
        report.violations.map((v) => `${v.file}:${v.line}`),
        [
          'apps/studio/src/components/BadView.svelte:3',
          'apps/studio/src/lib/bad-store.ts:3',
          'apps/studio/src/lib/bad-store.ts:4',
        ],
      );
    },
  );
});

// ============================================================================
// Rule 14 (error): no-legacy-svg-displacement-portal
// ============================================================================

test('no-legacy-svg-displacement-portal: 拦截 components 内的 <feDisplacementMap 与 filter: url(#mm3a-lens-*)，放行普通 SVG 滤镜、注释与非 components 目录', () => {
  withTempProject(
    {
      'apps/studio/src/components/GoodOptics.svelte': `
<!-- 注释中的 <feDisplacementMap /> 与 filter: url(#mm3a-lens-capsule) 不应误报 -->
<svg width="1" height="1" aria-hidden="true">
  <defs>
    <filter id="mm3a-soft-glow">
      <feGaussianBlur stdDeviation="2" />
    </filter>
  </defs>
</svg>
<div class="good-glow" style="filter: url(#mm3a-soft-glow);">OK</div>
<style>
  /* filter: url(#mm3a-lens-capsule) */
  .good-glow {
    filter: drop-shadow(0 2px 6px rgba(0, 0, 0, 0.2));
  }
</style>
`,
      'apps/studio/src/components/BadLegacyPortal.svelte': `
<svg width="1" height="1" aria-hidden="true">
  <defs>
    <filter id="mm3a-lens-capsule">
      <feDisplacementMap in="SourceGraphic" scale="12" />
    </filter>
  </defs>
</svg>
<div style="filter: url(#mm3a-lens-capsule);">Inline</div>
<div style:filter={'url(#mm3a-lens-loupe)'}>Directive</div>
<div class="legacy-css">Css</div>
<style>
  .legacy-css {
    filter: url(#mm3a-lens-capsule-active);
  }
</style>
`,
      'apps/studio/src/lib/outside-components.css': `
.outside {
  filter: url(#mm3a-lens-capsule);
}
`,
    },
    (rootDir) => {
      const report = runArchitectureAudit({
        rootDir,
        ruleFilter: new Set(['no-legacy-svg-displacement-portal']),
      });
      const goodHits = report.violations.filter((v) => v.file.endsWith('GoodOptics.svelte'));
      assert.deepEqual(goodHits, [], `合法组件与注释不应触发误报：${JSON.stringify(goodHits)}`);
      const outsideHits = report.violations.filter((v) =>
        v.file.endsWith('outside-components.css'),
      );
      assert.deepEqual(
        outsideHits,
        [],
        `非 components 目录不应被该规则误报：${JSON.stringify(outsideHits)}`,
      );

      const badHits = report.violations.filter((v) => v.file.endsWith('BadLegacyPortal.svelte'));
      assert.equal(badHits.length, 4, `应命中 4 处违规，实际：${JSON.stringify(badHits)}`);
      assert.deepEqual(
        badHits.map((v) => v.line),
        [5, 9, 10, 14],
      );
    },
  );
});

// ============================================================================
// Rule 15 (error): no-direct-tauri-api-outside-transport
// ============================================================================

test('no-direct-tauri-api-outside-transport: 拦截网关外直接引用 @tauri-apps/api/* 与 __TAURI_INTERNALS__，放行 transport*.ts、lib/dev/** 与测试', () => {
  withTempProject(
    {
      'apps/studio/src/lib/transport.ts': `
import { invoke } from '@tauri-apps/api/core';
export const hasHost = () => typeof window.__TAURI_INTERNALS__ !== 'undefined';
export const callHost = () => invoke('ping');
`,
      'apps/studio/src/lib/transport-ios-tabbar.ts': `
import { listen } from '@tauri-apps/api/event';
export const sub = () => listen('tab', () => {});
`,
      'apps/studio/src/lib/dev/dev-probe.ts': `
import { getCurrentWindow } from '@tauri-apps/api/window';
export const probe = () => getCurrentWindow();
`,
      'apps/studio/src/lib/__tests__/host.test.ts': `
import { invoke } from '@tauri-apps/api/core';
window.__TAURI_INTERNALS__ = {};
void invoke;
`,
      'apps/studio/src/lib/stores/good.ts': `
// 注释里的 @tauri-apps/api/core 与 __TAURI_INTERNALS__ 不应误报
export const docNote = '@tauri-apps/api/core';
`,
      'apps/studio/src/lib/stores/bad-store.ts': `
import { invoke } from '@tauri-apps/api/core';
export function leaked() {
  if ('__TAURI_INTERNALS__' in window) {
    return invoke('bad');
  }
  return window.__TAURI_INTERNALS__;
}
`,
      'apps/studio/src/components/BadView.svelte': `
<script lang="ts">
  import { listen } from '@tauri-apps/api/event';
  const dyn = () => import('@tauri-apps/api/window');
  void listen;
  void dyn;
</script>
<div>{Boolean(window.__TAURI_INTERNALS__)}</div>
`,
    },
    (rootDir) => {
      const report = runArchitectureAudit({
        rootDir,
        ruleFilter: new Set(['no-direct-tauri-api-outside-transport']),
      });
      const goodFiles = new Set([
        'apps/studio/src/lib/transport.ts',
        'apps/studio/src/lib/transport-ios-tabbar.ts',
        'apps/studio/src/lib/dev/dev-probe.ts',
        'apps/studio/src/lib/__tests__/host.test.ts',
        'apps/studio/src/lib/stores/good.ts',
      ]);
      const unexpected = report.violations.filter((v) => goodFiles.has(v.file));
      assert.deepEqual(unexpected, [], `白名单路径不应误报：${JSON.stringify(unexpected)}`);

      assert.equal(report.summary.errors, 6);
      assert.deepEqual(
        report.violations.map((v) => `${v.file}:${v.line}`),
        [
          'apps/studio/src/components/BadView.svelte:3',
          'apps/studio/src/components/BadView.svelte:4',
          'apps/studio/src/components/BadView.svelte:8',
          'apps/studio/src/lib/stores/bad-store.ts:2',
          'apps/studio/src/lib/stores/bad-store.ts:4',
          'apps/studio/src/lib/stores/bad-store.ts:7',
        ],
      );
    },
  );
});

// ============================================================================
// Rule 16 (error): no-raw-transport-in-ui-components
// ============================================================================

test('no-raw-transport-in-ui-components: 拦截 .svelte 中 .getTransport() 与从 transport 导入 normalizeCommandError，放行 TS Store 与干净组件', () => {
  withTempProject(
    {
      'apps/studio/src/lib/stores/ota.svelte.ts': `
import { normalizeCommandError } from '../transport';
export function run(store: { getTransport: () => unknown }) {
  void normalizeCommandError;
  return store.getTransport();
}
`,
      'apps/studio/src/components/GoodView.svelte': `
<script lang="ts">
  // 注释中提到 .getTransport() 和 normalizeCommandError 不应误报
  const hint = 'deviceStore.getTransport()';
</script>
<div>{hint}</div>
`,
      'apps/studio/src/components/BadView.svelte': `
<script lang="ts">
  import {
    normalizeCommandError,
  } from '../lib/transport';
  function fire(store: { getTransport: () => { ping: () => void } }) {
    store.getTransport().ping();
  }
  void normalizeCommandError;
  void fire;
</script>
<button type="button" onclick={() => deviceStore?.getTransport()}>Bad</button>
`,
    },
    (rootDir) => {
      const report = runArchitectureAudit({
        rootDir,
        ruleFilter: new Set(['no-raw-transport-in-ui-components']),
      });
      assert.equal(report.summary.errors, 3);
      assert.deepEqual(
        report.violations.map((v) => `${v.file}:${v.line}`),
        [
          'apps/studio/src/components/BadView.svelte:4',
          'apps/studio/src/components/BadView.svelte:7',
          'apps/studio/src/components/BadView.svelte:12',
        ],
      );
    },
  );
});

// ============================================================================
// Rule 17 (error): no-gl-sync-stall-in-render-loop
// ============================================================================

test('no-gl-sync-stall-in-render-loop: 拦截渲染热路径与 rAF 内的 gl.getError/readPixels/finish，放行冷初始化与注释', () => {
  withTempProject(
    {
      'apps/studio/src/lib/good-gl.ts': `
export function initShaderContext(gl: WebGL2RenderingContext) {
  // 冷启动初始化允许检查一次错误
  return gl.getError();
}
export function renderFrame(gl: WebGL2RenderingContext) {
  // 严禁在热路径调用 gl.getError() / gl.finish() / gl.readPixels()
  gl.drawArrays(gl.TRIANGLES, 0, 3);
}
`,
      'apps/studio/src/lib/bad-gl.ts': `
export class BadGlEngine {
  renderFrame(gl: WebGL2RenderingContext) {
    gl.drawArrays(gl.TRIANGLES, 0, 3);
    if (gl.getError() !== 0) return false;
    return true;
  }

  paintCustomPass(gl: WebGL2RenderingContext, out: Uint8Array) {
    gl.drawElements(gl.TRIANGLES, 6, gl.UNSIGNED_SHORT, 0);
    gl.readPixels(0, 0, 1, 1, gl.RGBA, gl.UNSIGNED_BYTE, out);
  }
}

export const tickFrame = (gl: WebGL2RenderingContext) => {
  gl.finish();
};

export function scheduleBad(gl: WebGL2RenderingContext) {
  requestAnimationFrame(() => {
    gl.getError();
  });
}
`,
    },
    (rootDir) => {
      const report = runArchitectureAudit({
        rootDir,
        ruleFilter: new Set(['no-gl-sync-stall-in-render-loop']),
      });
      const goodHits = report.violations.filter((v) => v.file.endsWith('good-gl.ts'));
      assert.deepEqual(goodHits, [], `冷初始化与注释不应误报：${JSON.stringify(goodHits)}`);

      const badHits = report.violations.filter((v) => v.file.endsWith('bad-gl.ts'));
      assert.equal(
        badHits.length,
        4,
        `应命中 4 处 WebGL 热路径同步屏障：${JSON.stringify(badHits)}`,
      );
      assert.deepEqual(
        badHits.map((v) => v.line),
        [5, 11, 16, 21],
      );
    },
  );
});

// ============================================================================
// Rule 18 (error): no-svg-blur-filter-in-hot-chart
// ============================================================================

test('no-svg-blur-filter-in-hot-chart: 拦截高频图表/电平表中的 <feGaussianBlur / <feDropShadow，放行注释与普通非热路径组件', () => {
  withTempProject(
    {
      'apps/studio/src/components/eq/EqFrequencyChart.svelte': `
<!-- <feGaussianBlur stdDeviation="2.4" /> -->
<svg viewBox="0 0 100 50">
  <defs>
    <filter id="glow">
      <feGaussianBlur stdDeviation="2.4" />
    </filter>
  </defs>
</svg>
`,
      'apps/studio/src/components/VuMeter.svelte': `
<svg viewBox="0 0 100 20">
  <defs>
    <filter id="shadow">
      <feDropShadow dx="0" dy="1" stdDeviation="2" />
    </filter>
  </defs>
</svg>
`,
      'apps/studio/src/components/eq/MiniCurveSparkline.svelte': `
<svg viewBox="0 0 60 20"><polyline points="0,10 60,10" /></svg>
`,
      'apps/studio/src/components/DecorativeBadge.svelte': `
<svg viewBox="0 0 24 24">
  <defs><filter id="ok"><feGaussianBlur stdDeviation="1" /></filter></defs>
</svg>
`,
    },
    (rootDir) => {
      const report = runArchitectureAudit({
        rootDir,
        ruleFilter: new Set(['no-svg-blur-filter-in-hot-chart']),
      });
      assert.equal(report.summary.errors, 2);
      assert.deepEqual(
        report.violations.map((v) => `${v.file}:${v.line}`),
        [
          'apps/studio/src/components/eq/EqFrequencyChart.svelte:6',
          'apps/studio/src/components/VuMeter.svelte:5',
        ],
      );
    },
  );
});

// ============================================================================
// Rule 19 (error): no-untracked-effect-reflow-loop
// ============================================================================

test('no-untracked-effect-reflow-loop: 拦截 $effect 内未 untrack 的同步布局回流读写，放行 untrack、清理函数、Observer 与只读检查', () => {
  withTempProject(
    {
      'apps/studio/src/components/GoodEffect.svelte': `
<script lang="ts">
  import { untrack } from 'svelte';
  let el: HTMLElement | null = null;
  let width = $state(0);
  let theme = $state('dark');

  $effect(() => {
    void theme;
    untrack(() => {
      if (!el) return;
      width = el.getBoundingClientRect().width;
    });
  });

  $effect(() => {
    if (!el) return;
    const ro = new ResizeObserver(() => {
      width = el?.offsetWidth ?? 0;
    });
    ro.observe(el);
    return () => {
      ro.disconnect();
      width = el?.scrollWidth ?? 0;
    };
  });

  $effect(() => {
    if (!el) return;
    const rect = el.getBoundingClientRect();
    if (rect.width <= 0) return;
    console.debug(rect.width);
  });
</script>
`,
      'apps/studio/src/components/BadEffect.svelte': `
<script lang="ts">
  let el: HTMLElement | null = null;
  let boxW = $state(0);
  let canScroll = $state(false);
  let accent = $state('');

  $effect(() => {
    if (!el) return;
    const rect = el.getBoundingClientRect();
    boxW = rect.width;
  });

  $effect(() => {
    if (!el) return;
    canScroll = el.scrollWidth > el.clientWidth;
  });

  $effect.pre(() => {
    if (!el) return;
    const w = el.offsetWidth;
    el.style.setProperty('--box-w', \`\${w}px\`);
  });

  $effect(() => {
    if (!el) return;
    accent = getComputedStyle(el).color;
  });
</script>
`,
    },
    (rootDir) => {
      const report = runArchitectureAudit({
        rootDir,
        ruleFilter: new Set(['no-untracked-effect-reflow-loop']),
      });
      const goodHits = report.violations.filter((v) => v.file.endsWith('GoodEffect.svelte'));
      assert.deepEqual(
        goodHits,
        [],
        `合法 untrack/cleanup/observer/只读场景不应误报：${JSON.stringify(goodHits)}`,
      );

      const badHits = report.violations.filter((v) => v.file.endsWith('BadEffect.svelte'));
      assert.equal(
        badHits.length,
        4,
        `应拦截 4 处未受控 $effect 回流循环：${JSON.stringify(badHits)}`,
      );
      assert.deepEqual(
        badHits.map((v) => v.line),
        [10, 16, 21, 27],
      );
    },
  );
});

// ============================================================================
// Rule 20 (error/warning): no-unbounded-component-bloat
// ============================================================================

test('no-unbounded-component-bloat: 新组件 >320L 报错、>220L 警告、<=220L 放行；存量白名单只减不增', () => {
  const makeScript = (lineCount) =>
    `<script lang="ts">\n${Array.from({ length: lineCount }, (_, idx) => `  const v${idx} = ${idx};`).join('\n')}\n</script>\n<div />\n`;

  const [ratchetFile, ratchetLimit] = [...COMPONENT_SCRIPT_RATCHET_LIMITS.entries()][0];

  withTempProject(
    {
      'apps/studio/src/components/Lean.svelte': makeScript(COMPONENT_SCRIPT_WARN_MAX_LINES),
      'apps/studio/src/components/Mid.svelte': makeScript(COMPONENT_SCRIPT_WARN_MAX_LINES + 5),
      'apps/studio/src/components/Huge.svelte': makeScript(COMPONENT_SCRIPT_ERROR_MAX_LINES + 1),
      [ratchetFile]: makeScript(ratchetLimit),
    },
    (rootDir) => {
      const report = runArchitectureAudit({
        rootDir,
        ruleFilter: new Set(['no-unbounded-component-bloat']),
      });
      assert.equal(report.summary.errors, 1);
      assert.equal(report.summary.warnings, 1);
      assert.equal(report.violations[0].file, 'apps/studio/src/components/Huge.svelte');
      assert.equal(report.violations[0].severity, 'error');
      assert.equal(report.violations[1].file, 'apps/studio/src/components/Mid.svelte');
      assert.equal(report.violations[1].severity, 'warning');
    },
  );

  // 验证存量文件哪怕多长 1 行也会立刻触发硬报错
  withTempProject(
    {
      [ratchetFile]: makeScript(ratchetLimit + 1),
    },
    (rootDir) => {
      const report = runArchitectureAudit({
        rootDir,
        ruleFilter: new Set(['no-unbounded-component-bloat']),
      });
      assert.equal(report.summary.errors, 1);
      assert.equal(report.violations[0].file, ratchetFile);
      assert.equal(report.violations[0].severity, 'error');
    },
  );
});

// ============================================================================
// Rule 21 (error): no-descender-clip-leading-none
// ============================================================================

test('no-descender-clip-leading-none: 拦截同一 class 混用 truncate/overflow-hidden 与 leading-none，放行 leading-snug 与独立使用', () => {
  withTempProject(
    {
      'apps/studio/src/components/GoodText.svelte': `
<span class="min-w-0 flex-1 truncate text-center leading-snug">v2-debug</span>
<span class="truncate text-xs leading-tight">gallery</span>
<span class="overflow-hidden whitespace-nowrap leading-4">typography</span>
<span class="rounded-full px-1.5 py-0.5 text-[9px] leading-none">OK</span>
<!-- arch-guard-ignore: no-descender-clip-leading-none (仅测试显式白名单放行语义) -->
<span class="truncate leading-none">ignored</span>
`,
      'apps/studio/src/components/BadText.svelte': `
<span class="min-w-0 flex-1 truncate text-center leading-none">v2-debug</span>
<div class="overflow-hidden text-xs leading-none">g/p/q/y/j</div>
<span class="truncate leading-[1]">tight-1</span>
<span class={\`truncate \${isCompact ? 'leading-none' : 'leading-snug'}\`}>dynamic</span>
`,
    },
    (rootDir) => {
      const report = runArchitectureAudit({
        rootDir,
        ruleFilter: new Set(['no-descender-clip-leading-none']),
      });
      const goodHits = report.violations.filter((v) => v.file.endsWith('GoodText.svelte'));
      assert.deepEqual(
        goodHits,
        [],
        `安全行高、无裁剪场景及显式白名单不应误报：${JSON.stringify(goodHits)}`,
      );

      const badHits = report.violations.filter((v) => v.file.endsWith('BadText.svelte'));
      assert.equal(badHits.length, 4, `应拦截 4 处下伸部裁切风险：${JSON.stringify(badHits)}`);
      assert.deepEqual(
        badHits.map((v) => v.line),
        [2, 3, 4, 5],
      );
      assert.ok(badHits.every((v) => v.severity === 'error'));
    },
  );
});
