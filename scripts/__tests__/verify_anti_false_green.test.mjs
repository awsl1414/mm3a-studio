#!/usr/bin/env node
import assert from 'node:assert/strict';
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import test from 'node:test';
import {
  ANTI_FALSE_GREEN_RULES,
  runAntiFalseGreenAudit,
  SOURCE_GREP_TEST_RATCHET,
} from '../verify_anti_false_green.mjs';

function withTempProject(files, fn) {
  const dir = mkdtempSync(path.join(os.tmpdir(), 'mm3a-anti-fg-'));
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

test('ANTI_FALSE_GREEN_RULES 包含全部 5 条零豁免 error 红线', () => {
  assert.deepEqual(
    ANTI_FALSE_GREEN_RULES.map((r) => r.id),
    [
      'no-swallowed-daemon-error-as-offline',
      'no-silent-always-on-top',
      'no-site-copy-regression',
      'no-component-object-url-export',
      'no-new-source-grep-tests',
    ],
  );
  for (const rule of ANTI_FALSE_GREEN_RULES) {
    assert.equal(rule.severity, 'error');
  }
});

test('no-swallowed-daemon-error-as-offline: 精准拦截 snapshot.rs 吞错假离线，放行显式错误分支与注释/测试', () => {
  withTempProject(
    {
      'apps/studio/src-tauri/src/services/device/snapshot.rs': `
pub async fn bad(&self, daemon: &Client) -> Snapshot {
    let Ok((_rev, track, caps)) = daemon.probe().await else {
        return self.transition_disconnected_if_needed();
    };
    self.build(track, caps)
}
`,
    },
    (rootDir) => {
      const res = runAntiFalseGreenAudit({ rootDir });
      assert.equal(res.ok, false);
      assert.equal(res.violations.length, 1);
      assert.equal(res.violations[0].ruleId, 'no-swallowed-daemon-error-as-offline');
    },
  );

  withTempProject(
    {
      'apps/studio/src-tauri/src/services/device/snapshot.rs': `
pub async fn good(&self, daemon: &Client) -> Snapshot {
    // let Ok((_rev, track, caps)) = daemon.probe().await else { return self.transition_disconnected_if_needed(); };
    match daemon.probe().await {
        Ok((_rev, track, caps)) => self.build(track, caps),
        Err(err) if err.is_ota_in_progress() => self.keep_online_locked(),
        Err(_) => self.transition_disconnected_if_needed(),
    }
}

#[cfg(test)]
mod tests {
    async fn ignored() {
        let Ok((_rev, track, caps)) = daemon.probe().await else {
            return self.transition_disconnected_if_needed();
        };
    }
}
`,
    },
    (rootDir) => {
      const res = runAntiFalseGreenAudit({ rootDir });
      assert.equal(res.ok, true);
    },
  );
});

test('no-silent-always-on-top: 拦截 tray.rs 与 mascot/anchor.rs 静默吞错，放行显式日志处理', () => {
  withTempProject(
    {
      'apps/studio/src-tauri/src/tray.rs': `
fn apply(window: &WebviewWindow, pinned: bool) {
    let _ = window.set_always_on_top(pinned);
}
`,
      'apps/studio/src-tauri/src/mascot/anchor.rs': `
fn raise(win: &WebviewWindow) {
    let _ = win.set_always_on_top(false);
    let _ = win.set_always_on_top(true);
}
`,
    },
    (rootDir) => {
      const res = runAntiFalseGreenAudit({ rootDir });
      assert.equal(res.ok, false);
      assert.equal(res.violations.length, 3);
      assert.ok(res.violations.every((v) => v.ruleId === 'no-silent-always-on-top'));
    },
  );

  withTempProject(
    {
      'apps/studio/src-tauri/src/tray.rs': `
fn apply(window: &WebviewWindow, pinned: bool) {
    // let _ = window.set_always_on_top(pinned);
    if let Err(err) = window.set_always_on_top(pinned) {
        tracing::warn!(%err, pinned, "set_always_on_top failed");
    }
}
`,
      'apps/studio/src-tauri/src/mascot/anchor.rs': `
fn raise(win: &WebviewWindow) {
    if let Err(err) = win.set_always_on_top(true) {
        tracing::warn!(%err, "mascot always_on_top failed");
    }
}
`,
    },
    (rootDir) => {
      const res = runAntiFalseGreenAudit({ rootDir });
      assert.equal(res.ok, true);
    },
  );
});

test('stripRustCommentsAndLiterals 先于 stripRustTestItems: 测试内含未配对花括号字面量不影响生产代码扫描', () => {
  withTempProject(
    {
      'apps/studio/src-tauri/src/tray.rs': `
#[cfg(test)]
mod tests {
    #[test]
    fn unmatched_braces_in_literals() {
        let _open = "{";
        let _bytes = b"escaped \\" { quote";
        let _quote = '\\'';
    }
}

fn prod_after_test(window: &WebviewWindow, pinned: bool) {
    let _ = window.set_always_on_top(pinned);
}
`,
    },
    (rootDir) => {
      const res = runAntiFalseGreenAudit({ rootDir });
      assert.equal(res.ok, false);
      assert.equal(res.violations.length, 1);
      assert.equal(res.violations[0].ruleId, 'no-silent-always-on-top');
    },
  );
});

test('no-site-copy-regression: 拦截 变砖/anti-brick/！/Wxx/PRP-xx，排除逻辑 ! 与注释及 URL', () => {
  withTempProject(
    {
      'apps/site/index.html': `
<!-- 内部注释 W114 变砖 PRP-100 ！ 不应报警 -->
<p>离线防变砖验证！</p>
<p>详情参考 W115 与 PRP-100</p>
`,
      'apps/site/compare.html': `<p>anti-brick protection</p>`,
      'apps/site/src/lib/ok.ts': `
// 注释里的 变砖 anti-brick W99 PRP-12 ！ 不应报警
export function check(ready: boolean, url = 'https://example.com/a') {
  if (!ready) return url;
  return '安全可靠的无线升级流程';
}
`,
      'apps/site/src/lib/ok.test.ts': `export const sample = '变砖 W123 ！';`,
    },
    (rootDir) => {
      const res = runAntiFalseGreenAudit({ rootDir });
      assert.equal(res.ok, false);
      assert.ok(res.violations.every((v) => v.ruleId === 'no-site-copy-regression'));
      assert.equal(res.violations.length, 5);
      assert.ok(res.violations.some((v) => v.message.includes('变砖')));
      assert.ok(res.violations.some((v) => v.message.includes('anti-brick')));
      assert.ok(res.violations.some((v) => v.message.includes('！')));
      assert.ok(res.violations.some((v) => v.message.includes('W<n>')));
      assert.ok(res.violations.some((v) => v.message.includes('PRP-<n>')));
    },
  );
});

test('no-component-object-url-export: 拦截 .svelte 组件内手写 URL.createObjectURL/revokeObjectURL，放行注释与统一导出', () => {
  withTempProject(
    {
      'apps/studio/src/components/ai/BadModal.svelte': `
<script lang="ts">
  function exportJson(blob: Blob) {
    const url = URL.createObjectURL(blob);
    URL.revokeObjectURL(url);
  }
</script>
`,
      'apps/studio/src/components/ai/GoodModal.svelte': `
<script lang="ts">
  // 禁止 URL.createObjectURL(blob)
  import { downloadTextFile } from '../../lib/utils/download';
  function exportJson(text: string) {
    return downloadTextFile('profiles.json', text);
  }
</script>
`,
    },
    (rootDir) => {
      const res = runAntiFalseGreenAudit({ rootDir });
      assert.equal(res.ok, false);
      assert.equal(res.violations.length, 2);
      assert.ok(res.violations.every((v) => v.ruleId === 'no-component-object-url-export'));
      assert.ok(res.violations.every((v) => v.file.endsWith('BadModal.svelte')));
    },
  );
});

test('no-new-source-grep-tests: 拦截 Studio/Site 新增 readFileSync 源码 grep 测试与存量膨胀，放行只降不升与注释', () => {
  // 1) 新增未登记测试文件调用 readFileSync -> 阻断
  withTempProject(
    {
      'apps/studio/src/components/__tests__/NewBadGrep.test.ts': `
import { readFileSync } from 'node:fs';
const s = readFileSync('App.svelte', 'utf8');
export default s;
`,
      'apps/site/src/components/__tests__/SiteBadGrep.test.ts': `
import fs from 'node:fs';
const s = fs.readFileSync('DownloadHub.svelte', 'utf8');
export default s;
`,
    },
    (rootDir) => {
      const res = runAntiFalseGreenAudit({ rootDir });
      assert.equal(res.ok, false);
      assert.equal(res.violations.length, 2);
      assert.ok(res.violations.every((v) => v.ruleId === 'no-new-source-grep-tests'));
    },
  );

  // 2) 存量 legacy-source-grep 已清零，仅保留 3 个合法 static-contract 静态契约扫描器，且同样受只降不升棘轮锁死
  const legacyEntries = [...SOURCE_GREP_TEST_RATCHET.values()].filter(
    (entry) => entry.category === 'legacy-source-grep',
  );
  assert.equal(legacyEntries.length, 0);
  const contractFile = 'apps/studio/src/lib/__tests__/ipc-commands-contract.test.ts';
  assert.equal(SOURCE_GREP_TEST_RATCHET.get(contractFile)?.maxCalls, 2);

  withTempProject(
    {
      [contractFile]: `
import { readFileSync } from 'node:fs';
const a = readFileSync('a', 'utf8');
const b = readFileSync('b', 'utf8');
const c = readFileSync('c', 'utf8');
export { a, b, c };
`,
    },
    (rootDir) => {
      const res = runAntiFalseGreenAudit({ rootDir });
      assert.equal(res.ok, false);
      assert.equal(res.violations.length, 1);
      assert.equal(res.violations[0].ruleId, 'no-new-source-grep-tests');
    },
  );

  withTempProject(
    {
      [contractFile]: `
import { readFileSync } from 'node:fs';
// 注释里的 readFileSync('ignored', 'utf8') 不计入
const a = readFileSync('a', 'utf8');
export { a };
`,
      'apps/studio/src/lib/__tests__/clean-behavior.test.ts': `
// 注释说明：禁止 readFileSync('foo.svelte', 'utf8')
import { describe, expect, it } from 'vitest';
describe('clean', () => { it('works', () => expect(1).toBe(1)); });
`,
    },
    (rootDir) => {
      const res = runAntiFalseGreenAudit({ rootDir });
      assert.equal(res.ok, true);
    },
  );

  // 3) 真实仓库回归：当前存量通过棘轮零违规
  const repoResult = runAntiFalseGreenAudit();
  assert.equal(repoResult.ok, true, JSON.stringify(repoResult.violations));
});
