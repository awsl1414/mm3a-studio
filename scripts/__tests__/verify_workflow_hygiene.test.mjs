#!/usr/bin/env node
import assert from 'node:assert/strict';
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import test from 'node:test';
import {
  MAX_INLINE_SCRIPT_LINES,
  parseWorkflowFile,
  runWorkflowHygieneAudit,
  WORKFLOW_INLINE_BLOCK_RATCHET,
} from '../verify_workflow_hygiene.mjs';

function withTempWorkflows(files, fn) {
  const dir = mkdtempSync(path.join(os.tmpdir(), 'mm3a-wf-hygiene-'));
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

function makeScriptLines(count, prefix = 'echo step') {
  return Array.from({ length: count }, (_, i) => `          ${prefix}_${i + 1}`).join('\n');
}

test('真实仓库 .github/workflows/*.yml 通过工作流卫生门禁且棘轮数精准匹配', () => {
  const result = runWorkflowHygieneAudit();
  assert.equal(
    result.ok,
    true,
    `expected real repo workflows to pass, got:\n${result.violations.map((v) => `${v.file}:${v.line} ${v.message}`).join('\n')}`,
  );
  assert.ok(result.filesScanned >= 4);
  assert.equal(WORKFLOW_INLINE_BLOCK_RATCHET.get('.github/workflows/release.yml')?.maxBlocks, 11);
  assert.equal(
    WORKFLOW_INLINE_BLOCK_RATCHET.get('.github/workflows/upstream-firmware-watch.yml')?.maxBlocks,
    1,
  );
});

test('parseWorkflowFile: 正确统计有效行数（忽略空行与注释）且跳过脚本块内部的伪 uses:', () => {
  const yaml = `
name: sample
jobs:
  build:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v7
      - name: inline
        run: |
          # comment line
          set -euo pipefail

          echo "uses: actions/github-script@v7"
          echo "done"
      - uses: actions/github-script@v9
        with:
          script: |
            // js comment
            console.log('hi');
`;
  const parsed = parseWorkflowFile(yaml);
  assert.equal(parsed.blocks.length, 2);
  assert.equal(parsed.blocks[0].kind, 'run');
  assert.equal(parsed.blocks[0].effectiveLines, 3);
  assert.equal(parsed.blocks[1].kind, 'script');
  assert.equal(parsed.blocks[1].effectiveLines, 1);
  assert.deepEqual(
    parsed.usesEntries.map((u) => u.ref),
    ['actions/checkout@v7', 'actions/github-script@v9'],
  );
  assert.equal(parsed.deprecatedRuntimeLines.length, 0);
});

test('workflow-inline-script-ratchet: 拦截未登记且超过 30 有效行的新增 run:/script: 内联块，放行 <= 30 行块', () => {
  const thirtyLines = makeScriptLines(MAX_INLINE_SCRIPT_LINES);
  const thirtyOneLines = makeScriptLines(MAX_INLINE_SCRIPT_LINES + 1);

  withTempWorkflows(
    {
      '.github/workflows/ok.yml': `
jobs:
  t:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v7
      - run: |
${thirtyLines}
`,
      '.github/workflows/bad.yml': `
jobs:
  t:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v7
      - name: big-run
        run: |
${thirtyOneLines}
      - uses: actions/github-script@v9
        with:
          script: |
${makeScriptLines(31, '  console.log')}
`,
    },
    (rootDir) => {
      const result = runWorkflowHygieneAudit({ rootDir, ratchet: new Map() });
      assert.equal(result.ok, false);
      assert.equal(result.violations.length, 2);
      assert.ok(result.violations.every((v) => v.file === '.github/workflows/bad.yml'));
      assert.ok(result.violations.every((v) => v.ruleId === 'workflow-inline-script-ratchet'));
    },
  );
});

test('workflow-inline-script-ratchet: 存量棘轮只降不升（缩减通过、膨胀或新增块报错）', () => {
  const ratchet = new Map([
    [
      '.github/workflows/legacy.yml',
      {
        maxBlocks: 1,
        sortedEffectiveCaps: [35],
      },
    ],
  ]);

  withTempWorkflows(
    {
      '.github/workflows/legacy.yml': `
jobs:
  t:
    steps:
      - run: |
${makeScriptLines(32)}
`,
    },
    (rootDir) => {
      const pass = runWorkflowHygieneAudit({ rootDir, ratchet });
      assert.equal(pass.ok, true);
    },
  );

  withTempWorkflows(
    {
      '.github/workflows/legacy.yml': `
jobs:
  t:
    steps:
      - run: |
${makeScriptLines(36)}
`,
    },
    (rootDir) => {
      const grown = runWorkflowHygieneAudit({ rootDir, ratchet });
      assert.equal(grown.ok, false);
      assert.match(grown.violations[0].message, /膨胀.*36.*35/);
    },
  );

  withTempWorkflows(
    {
      '.github/workflows/legacy.yml': `
jobs:
  t:
    steps:
      - run: |
${makeScriptLines(34)}
      - run: |
${makeScriptLines(31)}
`,
    },
    (rootDir) => {
      const added = runWorkflowHygieneAudit({ rootDir, ratchet });
      assert.equal(added.ok, false);
      assert.ok(added.violations.some((v) => v.message.includes('块数增加')));
    },
  );
});

test('workflow-no-deprecated-action: 拦截 actions/github-script@v7、旧主版本与 node20 运行时回归，放行新主版本与 SHA pin', () => {
  withTempWorkflows(
    {
      '.github/workflows/old.yml': `
jobs:
  t:
    steps:
      - uses: actions/github-script@v7
      - uses: actions/checkout@v4
      - uses: actions/setup-node@v4
      - uses: actions/checkout@0123456789abcdef0123456789abcdef01234567
      - uses: ./local-action
    env:
      FORCE_JAVASCRIPT_ACTIONS_TO_NODE24: false
`,
      '.github/workflows/new.yml': `
jobs:
  t:
    steps:
      - uses: actions/github-script@v9
      - uses: actions/checkout@v7
      - uses: actions/setup-node@v7
`,
    },
    (rootDir) => {
      const result = runWorkflowHygieneAudit({ rootDir, ratchet: new Map() });
      assert.equal(result.ok, false);
      assert.equal(result.violations.length, 4);
      assert.ok(result.violations.every((v) => v.ruleId === 'workflow-no-deprecated-action'));
      assert.ok(result.violations.some((v) => v.message.includes('actions/github-script@v7')));
      assert.ok(result.violations.some((v) => v.message.includes('actions/checkout@v4')));
      assert.ok(result.violations.some((v) => v.message.includes('actions/setup-node@v4')));
      assert.ok(
        result.violations.some((v) => v.message.includes('node20 运行时引用或禁用 Node 24')),
      );
    },
  );
});

test('workflow-no-deprecated-action: 拦截非 vN 标签 (@main/@latest/@v4-beta) 与未按 40 位 SHA 锁定的第三方动作', () => {
  withTempWorkflows(
    {
      '.github/workflows/unpinned.yml': `
jobs:
  t:
    steps:
      - uses: actions/github-script@main
      - uses: actions/checkout@latest
      - uses: actions/checkout@v4-beta
      - uses: softprops/action-gh-release@v3
      - uses: pnpm/action-setup@73e46992e05b19abd31f2f3c20e0e7370d762115 # v6
`,
    },
    (rootDir) => {
      const result = runWorkflowHygieneAudit({ rootDir, ratchet: new Map() });
      assert.equal(result.ok, false);
      assert.equal(result.violations.length, 4);
      assert.ok(result.violations.some((v) => v.message.includes('actions/github-script@main')));
      assert.ok(result.violations.some((v) => v.message.includes('actions/checkout@latest')));
      assert.ok(result.violations.some((v) => v.message.includes('actions/checkout@v4-beta')));
      assert.ok(
        result.violations.some((v) => v.message.includes('softprops/action-gh-release@v3')),
      );
    },
  );
});

test('parseWorkflowFile: 覆盖 YAML 折叠标量 (> / >-) 与显式缩进指示符 (|2)', () => {
  const yaml = `
jobs:
  t:
    steps:
      - run: >
${makeScriptLines(31)}
      - run: |2
${makeScriptLines(31)}
`;
  const parsed = parseWorkflowFile(yaml);
  assert.equal(parsed.blocks.length, 2);
  assert.equal(parsed.blocks[0].effectiveLines, 31);
  assert.equal(parsed.blocks[1].effectiveLines, 31);
});
