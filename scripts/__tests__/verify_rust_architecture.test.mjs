#!/usr/bin/env node
import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import test from 'node:test';
import { fileURLToPath } from 'node:url';
import { AGENTS_MD_MAX_BYTES, validateAgentsMdBudget } from '../verify.mjs';
import {
  CORE_LIBRARY_CRATES_NO_DEFAULT_SCHEMARS,
  MAX_CLIPPY_TOO_MANY_LINES_ALLOWS,
  MAX_RUST_FILE_LINES,
  parseRustSuppressions,
  RUST_FILE_LINE_RATCHET_LIMITS,
  RUST_RULE_DEFINITIONS,
  runRustArchitectureAudit,
  stripRustCommentsAndLiterals,
  stripRustTestItems,
} from '../verify_rust_architecture.mjs';

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const REPO_ROOT = path.resolve(__dirname, '..', '..');
const CLI_PATH = path.resolve(__dirname, '..', 'verify_rust_architecture.mjs');

function withTempProject(files, fn) {
  const dir = mkdtempSync(path.join(os.tmpdir(), 'mm3a-rust-arch-guard-'));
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

test('RUST_RULE_DEFINITIONS 包含全部 8 条 Rust 架构与反膨胀 error 红线', () => {
  const ids = RUST_RULE_DEFINITIONS.map((r) => r.id);
  assert.deepEqual(ids, [
    'no-blocking-sync-tauri-command',
    'no-lock-across-blocking-io',
    'no-whole-window-clear-glass',
    'no-unconditional-set-theme-override',
    'clippy-too-many-lines-ratchet',
    'rust-file-line-limit',
    'no-prod-block-on',
    'cargo-feature-isolation',
  ]);
  for (const def of RUST_RULE_DEFINITIONS) {
    assert.equal(def.severity, 'error');
  }
});

// ============================================================================
// Rule 1: no-blocking-sync-tauri-command
// ============================================================================

test('no-blocking-sync-tauri-command: 精确拦截同步 #[tauri::command] 中的阻塞 I/O 与重计算，放行 async 命令、纯内存读、测试与注释', () => {
  withTempProject(
    {
      'apps/studio/src-tauri/src/commands/good.rs': `
#[tauri::command]
pub fn get_switch_policy_table(state: tauri::State<'_, StudioState>) -> String {
    // 注释提及 StorageEngine / fs::read / solve_autoeq / keyring 不应误报
    let _label = "StorageEngine::open fs::write solve_autoeq";
    state.policy_summary()
}

#[tauri::command]
pub async fn inspect_fot_file(path: String) -> Result<String, String> {
    tokio::task::spawn_blocking(move || {
        let _ = std::fs::read(&path);
        inspect_fot(&path)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[cfg(test)]
mod tests {
    #[tauri::command]
    pub fn test_only_sync_cmd() {
        let _ = std::fs::read("fixture.fot");
        let _ = solve_autoeq();
    }
}
`,
      'apps/studio/src-tauri/src/tests.rs': `
#[tauri::command]
pub fn test_file_sync_cmd() {
    let _ = std::fs::write("ignored.bin", b"ok");
}
`,
      'apps/studio/src-tauri/src/commands/bad.rs': `
#[tauri::command]
pub fn bad_storage_cmd(state: tauri::State<'_, StudioState>) -> Result<(), String> {
    state.storage.list_peq_profiles().map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command(rename_all = "camelCase")]
#[allow(dead_code)]
pub fn bad_heavy_sync(path: String) -> Result<(), String> {
    let _raw = fs::read(&path).map_err(|e| e.to_string())?;
    let _ = inspect_fot(&path);
    let _ = solve_autoeq();
    let _ = Command::new("open").spawn();
    let _ = keyring::Entry::new("svc", "acct");
    Ok(())
}

#[tauri::command]
pub fn bad_prefs_sync(state: tauri::State<'_, StudioState>) -> Result<(), String> {
    state.set_visual_preferences()?;
    state.ai.persist_current()?;
    Ok(())
}
`,
    },
    (rootDir) => {
      const report = runRustArchitectureAudit({
        rootDir,
        ruleFilter: new Set(['no-blocking-sync-tauri-command']),
      });
      const goodHits = report.violations.filter(
        (v) => v.file.endsWith('good.rs') || v.file.endsWith('tests.rs'),
      );
      assert.deepEqual(goodHits, [], `async/纯内存/测试/注释不应误报：${JSON.stringify(goodHits)}`);

      const badHits = report.violations.filter((v) => v.file.endsWith('bad.rs'));
      assert.equal(
        badHits.length,
        8,
        `应精准命中 8 处同步阻塞命令调用：${JSON.stringify(badHits)}`,
      );
      assert.deepEqual(
        badHits.map((v) => v.line),
        [4, 11, 12, 13, 14, 15, 21, 22],
      );
    },
  );
});

// ============================================================================
// Rule 2: no-lock-across-blocking-io
// ============================================================================

test('no-lock-across-blocking-io: 拦截持 std::sync::MutexGuard 跨越阻塞 I/O，放行缩作用域、显式 drop、tokio 异步锁与专用 io_lock', () => {
  withTempProject(
    {
      'apps/studio/src-tauri/src/services/good_locks.rs': `
pub fn scoped_lock_good(&self, path: &str) -> std::io::Result<()> {
    let data = {
        let guard = self.inner.lock().unwrap();
        guard.payload.clone()
    };
    std::fs::write(path, data)
}

pub fn dropped_lock_good(&self, path: &str) -> std::io::Result<()> {
    let guard = self.inner.lock().unwrap();
    let data = guard.payload.clone();
    drop(guard);
    std::fs::write(path, data)
}

pub fn temp_clone_lock_good(&self, path: &str) -> std::io::Result<()> {
    let data = self.inner.lock().unwrap().clone();
    std::fs::write(path, data)
}

pub fn dedicated_io_lock_good(&self, path: &str) -> std::io::Result<()> {
    let _guard = self.io_lock.lock().unwrap();
    let mut file = File::create(path)?;
    file.sync_all()
}

pub async fn tokio_async_lock_good(&self, path: &str) -> std::io::Result<()> {
    let _guard = self.pref_write_lock.lock().await;
    std::fs::write(path, "ok")
}

#[cfg(test)]
mod tests {
    #[test]
    fn test_lock_ignored() {
        let _g = self.inner.lock().unwrap();
        let _ = std::fs::write("a", "b");
    }
}
`,
      'apps/studio/src-tauri/src/services/bad_locks.rs': `
pub fn bad_sync_all(&self, file: &std::fs::File) -> std::io::Result<()> {
    let mut guard = self.inner.lock().unwrap();
    guard.revision += 1;
    file.sync_all()
}

pub fn bad_fs_write(&self, path: &str) -> std::io::Result<()> {
    let guard = self.cache.lock().map_err(|_| std::io::Error::other("poison"))?;
    fs::write(path, &guard.raw)
}

pub fn bad_if_let_keyring(&self) {
    if let Ok(guard) = self.cache.lock() {
        let _ = guard.region;
        let _ = keyring::Entry::new("svc", "acct");
    }
}

pub fn bad_pref_store_under_lock(&self) -> Result<(), String> {
    let _guard = self.lock().map_err(|e| e.to_string())?;
    self.pref_store.save(&self.default_prefs()).map_err(|e| e.to_string())
}
`,
    },
    (rootDir) => {
      const report = runRustArchitectureAudit({
        rootDir,
        ruleFilter: new Set(['no-lock-across-blocking-io']),
      });
      const goodHits = report.violations.filter((v) => v.file.endsWith('good_locks.rs'));
      assert.deepEqual(
        goodHits,
        [],
        `安全缩锁/drop/异步锁/io_lock 不应误报：${JSON.stringify(goodHits)}`,
      );

      const badHits = report.violations.filter((v) => v.file.endsWith('bad_locks.rs'));
      assert.equal(badHits.length, 4, `应精准命中 4 处持锁阻塞 I/O：${JSON.stringify(badHits)}`);
      assert.deepEqual(
        badHits.map((v) => v.line),
        [5, 10, 16, 22],
      );
    },
  );
});

// ============================================================================
// 词法剥离、白名单注释与 CLI 回归
// ============================================================================

test('stripRustCommentsAndLiterals / stripRustTestItems 与 arch-guard-ignore 精准工作', () => {
  const sample = [
    'fn parse(c: char) -> bool {',
    "    let brace = '{';",
    '    let raw = r#"fs::write("nope", "x")"#;',
    '    c == brace && !raw.is_empty()',
    '}',
    '#[cfg(test)]',
    'mod tests {',
    '    fn t() { let _ = fs::read("x"); }',
    '}',
  ].join('\n');

  const stripped = stripRustTestItems(
    stripRustCommentsAndLiterals(sample, { stripLiterals: true }),
  );
  assert.doesNotMatch(stripped, /fs::write/);
  assert.doesNotMatch(stripped, /fs::read/);
  assert.equal(stripped.split('\n').length, sample.split('\n').length);

  withTempProject(
    {
      'apps/studio/src-tauri/src/suppressed.rs': `
#[tauri::command]
pub fn explicitly_allowed_once() {
    // arch-guard-ignore: no-blocking-sync-tauri-command (仅用于白名单协议单测验证)
    let _ = fs::read("demo.bin");
}
#[tauri::command]
pub fn empty_reason_rejected() {
    // arch-guard-ignore: no-blocking-sync-tauri-command (   )
    let _ = fs::read("demo.bin");
}
`,
    },
    (rootDir) => {
      const report = runRustArchitectureAudit({ rootDir });
      assert.equal(report.summary.suppressed, 1);
      assert.equal(report.summary.errors, 1);
      assert.equal(report.violations[0].line, 10);
    },
  );

  assert.equal(parseRustSuppressions('// arch-guard-ignore: unknown-rule (valid reason)').size, 0);
});

test('CLI --json / --no-fail-on-error 与真实仓库端到端回归零违规', () => {
  withTempProject(
    {
      'apps/studio/src-tauri/src/bad_cli.rs': `
#[tauri::command]
pub fn bad_cmd() {
    let _ = fs::read("x");
}
`,
    },
    (rootDir) => {
      const strictRun = spawnSync(process.execPath, [CLI_PATH, '--root', rootDir, '--json'], {
        encoding: 'utf8',
      });
      assert.equal(strictRun.status, 1);
      const parsed = JSON.parse(strictRun.stdout);
      assert.equal(parsed.ok, false);
      assert.equal(parsed.summary.errors, 1);
      assert.equal(parsed.violations[0].ruleId, 'no-blocking-sync-tauri-command');

      const reportOnly = spawnSync(
        process.execPath,
        [CLI_PATH, '--root', rootDir, '--no-fail-on-error', '--json'],
        { encoding: 'utf8' },
      );
      assert.equal(reportOnly.status, 0);
    },
  );

  const repoReport = runRustArchitectureAudit({ rootDir: REPO_ROOT });
  assert.ok(repoReport.scannedFiles.rust >= 20, '应扫描至少 20 个 Tauri Rust 源文件');
  assert.equal(
    repoReport.summary.errors,
    0,
    `真实仓库应 0 错误：${JSON.stringify(repoReport.violations)}`,
  );
  assert.equal(repoReport.summary.warnings, 0);
  assert.ok(repoReport.summary.clippyTooManyLinesAllows <= MAX_CLIPPY_TOO_MANY_LINES_ALLOWS);
  assert.equal(repoReport.summary.prodBlockOnCount, 0);
  assert.equal(
    repoReport.scannedFiles.cargoManifests,
    2 + CORE_LIBRARY_CRATES_NO_DEFAULT_SCHEMARS.length,
    '应校验 src-tauri、mm3a-daemon 及全部核心库 Cargo.toml',
  );
});

test('no-whole-window-clear-glass: 拦截 liquid_glass 目录模块、legacy liquid_glass.rs 与 mm3a-macos-glass 中启用 Clear 风格，放行 Regular 与测试代码', () => {
  withTempProject(
    {
      'apps/studio/src-tauri/src/liquid_glass/apply.rs': `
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
      'apps/studio/src-tauri/src/liquid_glass/params.rs': `
fn resolve_params() -> NativeGlassStyle {
    NativeGlassStyle::Regular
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
      const report = runRustArchitectureAudit({ rootDir });
      const hits = report.violations.filter((v) => v.ruleId === 'no-whole-window-clear-glass');
      assert.equal(hits.length, 2);
      assert.equal(hits[0].file, 'apps/studio/src-tauri/src/liquid_glass/apply.rs');
      assert.equal(hits[0].line, 4);
      assert.equal(hits[1].file, 'apps/studio/src-tauri/vendor/mm3a-macos-glass/src/lib.rs');
      assert.equal(hits[1].line, 12);
    },
  );
});

test('rust-lexer: 正确剥离含转义引号的 b"..." / c"..." 字节串与 \\\' 字符字面量', () => {
  const src = [
    'fn f() {',
    '  let _b = b"a\\"b";',
    '  let _c = c"x\\"y";',
    "  let _q = '\\'';",
    '  let _r = br#"raw "quote""#;',
    '  let _ = fs::read("z");',
    '}',
  ].join('\n');
  const stripped = stripRustCommentsAndLiterals(src, { stripLiterals: true });
  assert.match(stripped, /\bfs::read\s*\(/, '转义字节串与字符字面量后的生产代码不得被误吞');
  assert.equal(stripped.split('\n').length, src.split('\n').length);
});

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
      const report = runRustArchitectureAudit({ rootDir });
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

test('clippy-too-many-lines-ratchet: 精准统计多 lint / 多行 / inner attribute 并阻断超限膨胀', () => {
  withTempProject(
    {
      'crates/demo/src/lib.rs': `
#![allow(clippy::too_many_lines)]
// #[allow(clippy::too_many_lines)] in comment must be ignored
#[allow(clippy::cast_possible_truncation, clippy::too_many_lines)]
pub fn a() {}
#[allow(
    clippy::missing_errors_doc,
    clippy::too_many_lines
)]
pub fn b() {
    let _s = "#[allow(clippy::too_many_lines)]";
}
`,
    },
    (rootDir) => {
      const okReport = runRustArchitectureAudit({ rootDir, maxTooManyLinesAllows: 3 });
      assert.equal(okReport.summary.clippyTooManyLinesAllows, 3);
      assert.equal(okReport.summary.errors, 0);

      const failReport = runRustArchitectureAudit({ rootDir, maxTooManyLinesAllows: 2 });
      assert.equal(failReport.summary.clippyTooManyLinesAllows, 3);
      const hits = failReport.violations.filter(
        (v) => v.ruleId === 'clippy-too-many-lines-ratchet',
      );
      assert.equal(hits.length, 1);
      assert.match(hits[0].reason, /超过棘轮上限 2/);
    },
  );
});

// ============================================================================
// verify.mjs: agents-md-byte-budget & 禁止生成冗余 CLAUDE.md
// ============================================================================

test('validateAgentsMdBudget: 校验 AGENTS.md 字节上限（<= 6500 B）并拦截多余 CLAUDE.md', () => {
  withTempProject(
    {
      'AGENTS.md': '# Lean Layer 1\n'.repeat(10),
    },
    (rootDir) => {
      const res = validateAgentsMdBudget(rootDir);
      assert.equal(res.ok, true);
    },
  );

  withTempProject({}, (rootDir) => {
    const res = validateAgentsMdBudget(rootDir);
    assert.equal(res.ok, true);
  });

  withTempProject(
    {
      'AGENTS.md': 'a'.repeat(AGENTS_MD_MAX_BYTES + 1),
    },
    (rootDir) => {
      const res = validateAgentsMdBudget(rootDir);
      assert.equal(res.ok, false);
      assert.match(res.stderr, /字节数超限/);
    },
  );

  withTempProject(
    {
      'AGENTS.md': '# ok\n',
      'CLAUDE.md': '# redundant\n',
    },
    (rootDir) => {
      const res = validateAgentsMdBudget(rootDir);
      assert.equal(res.ok, false);
      assert.match(res.stderr, /CLAUDE\.md/);
    },
  );

  const realRes = validateAgentsMdBudget(REPO_ROOT);
  assert.equal(realRes.ok, true, `真实仓库 AGENTS.md 应满足预算：${realRes.stderr ?? ''}`);
});

// ============================================================================
// Rules 6, 7, 8: rust-file-line-limit, no-prod-block-on, cargo-feature-isolation
// ============================================================================

test('rust-file-line-limit: 新文件超 800 L 阻断，存量白名单只减不增，测试文件排除', () => {
  const makeLines = (n) =>
    `${Array.from({ length: n }, (_, i) => `const _V${i}: u8 = 0;`).join('\n')}\n`;
  const [ratchetFile, ratchetLimit] = [...RUST_FILE_LINE_RATCHET_LIMITS.entries()][0];

  withTempProject(
    {
      'crates/demo/src/ok.rs': makeLines(MAX_RUST_FILE_LINES),
      'crates/demo/src/tests/big_test.rs': makeLines(MAX_RUST_FILE_LINES + 50),
      'crates/demo/src/foo_test.rs': makeLines(MAX_RUST_FILE_LINES + 50),
      'crates/demo/src/too_big.rs': makeLines(MAX_RUST_FILE_LINES + 1),
      [ratchetFile]: makeLines(ratchetLimit),
    },
    (rootDir) => {
      const report = runRustArchitectureAudit({
        rootDir,
        ruleFilter: new Set(['rust-file-line-limit']),
      });
      assert.equal(report.summary.errors, 1);
      assert.equal(report.violations[0].file, 'crates/demo/src/too_big.rs');
      assert.equal(report.violations[0].ruleId, 'rust-file-line-limit');
    },
  );

  withTempProject(
    {
      [ratchetFile]: makeLines(ratchetLimit + 1),
    },
    (rootDir) => {
      const report = runRustArchitectureAudit({
        rootDir,
        ruleFilter: new Set(['rust-file-line-limit']),
      });
      assert.equal(report.summary.errors, 1);
      assert.equal(report.violations[0].file, ratchetFile);
    },
  );
});

test('no-prod-block-on: 拦截生产 Rust block_on 调用，放行注释、字符串、函数定义、测试块与白名单', () => {
  withTempProject(
    {
      'crates/demo/src/good.rs': `
// rt.block_on(async {})
pub fn doc_only() {
    let _s = "runtime.block_on(fut)";
}
pub fn block_on<T>(v: T) -> T { v }

#[cfg(test)]
mod tests {
    #[test]
    fn ok_in_test() {
        let _ = rt.block_on(async {});
    }
}
`,
      'crates/demo/src/bad.rs': `
pub fn sync_bridge(rt: &tokio::runtime::Runtime) {
    let _ = rt.block_on(async { 1 });
}
`,
      'apps/studio/src-tauri/src/bad_tauri.rs': `
pub fn bad_exec() {
    let _ = futures::executor::block_on(async { 2 });
}
`,
    },
    (rootDir) => {
      const report = runRustArchitectureAudit({
        rootDir,
        ruleFilter: new Set(['no-prod-block-on']),
      });
      assert.equal(report.summary.errors, 2);
      assert.deepEqual(
        report.violations.map((v) => v.file),
        ['apps/studio/src-tauri/src/bad_tauri.rs', 'crates/demo/src/bad.rs'],
      );
      assert.equal(report.summary.prodBlockOnCount, 2);

      const allowlisted = runRustArchitectureAudit({
        rootDir,
        ruleFilter: new Set(['no-prod-block-on']),
        prodBlockOnAllowlist: new Map([
          ['crates/demo/src/bad.rs', 1],
          ['apps/studio/src-tauri/src/bad_tauri.rs', 1],
        ]),
      });
      assert.equal(allowlisted.summary.errors, 0);
    },
  );
});

test('cargo-feature-isolation: 拦截 rustls-tls、非 optional clap 与核心库 default schemars，放行注释与合规配置', () => {
  withTempProject(
    {
      'apps/studio/src-tauri/Cargo.toml': `
[dependencies]
# 注释里提及 rustls-tls 不应误报
reqwest = { workspace = true }
`,
      'crates/mm3a-daemon/Cargo.toml': `
[features]
default = ["bin"]
bin = ["dep:clap"]
[dependencies]
clap = { workspace = true, optional = true }
`,
      'crates/mm3a-protocol/Cargo.toml': `
[features]
default = []
schemars = ["dep:schemars"]
`,
    },
    (rootDir) => {
      const report = runRustArchitectureAudit({
        rootDir,
        ruleFilter: new Set(['cargo-feature-isolation']),
      });
      assert.equal(report.summary.errors, 0);
      assert.equal(report.scannedFiles.cargoManifests, 3);
    },
  );

  withTempProject(
    {
      'apps/studio/src-tauri/Cargo.toml': `
[dependencies]
reqwest = { workspace = true, features = ["rustls-tls"] }
`,
      'crates/mm3a-daemon/Cargo.toml': `
[features]
default = ["clap"]
[dependencies]
clap = { workspace = true }
`,
      'crates/mm3a-core/Cargo.toml': `
[features]
default = [
  "schemars",
]
`,
    },
    (rootDir) => {
      const report = runRustArchitectureAudit({
        rootDir,
        ruleFilter: new Set(['cargo-feature-isolation']),
      });
      assert.equal(report.summary.errors, 4, JSON.stringify(report.violations));
      assert.deepEqual(
        report.violations.map((v) => v.file),
        [
          'apps/studio/src-tauri/Cargo.toml',
          'crates/mm3a-core/Cargo.toml',
          'crates/mm3a-daemon/Cargo.toml',
          'crates/mm3a-daemon/Cargo.toml',
        ],
      );
    },
  );

  // 传递特征图泄漏（default -> extra -> mock/schemars）与双 TLS（native-tls/openssl-sys）拦截
  withTempProject(
    {
      'crates/mm3a-transport/Cargo.toml': `
[features]
default = ["bundle"]
bundle = ["mock"]
mock = ["dep:tokio"]
[dependencies]
reqwest = { version = "0.13", features = ["native-tls"] }
`,
      'apps/studio/src-tauri/Cargo.toml': `
[dependencies]
mm3a-daemon = { workspace = true }
`,
    },
    (rootDir) => {
      const report = runRustArchitectureAudit({
        rootDir,
        ruleFilter: new Set(['cargo-feature-isolation']),
      });
      assert.equal(report.summary.errors, 3, JSON.stringify(report.violations));
      assert.ok(report.violations.some((v) => v.reason.includes('native-tls')));
      assert.ok(report.violations.some((v) => v.reason.includes('传递泄漏了 `mock`')));
      assert.ok(report.violations.some((v) => v.reason.includes('default-features = false')));
    },
  );
});
