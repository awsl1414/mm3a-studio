#!/usr/bin/env node
import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import {
  chmodSync,
  copyFileSync,
  existsSync,
  lstatSync,
  mkdirSync,
  mkdtempSync,
  readFileSync,
  readlinkSync,
  realpathSync,
  rmSync,
  writeFileSync,
} from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import test from 'node:test';
import { fileURLToPath } from 'node:url';
import {
  buildVerificationPlan,
  detectOfficialFirmwarePath,
  findFirmwarePythonFiles,
  parseOnlyGroups,
  resolveMainWorktreeRoot,
  resolvePythonBin,
} from '../verify.mjs';

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const SETUP_SCRIPT = path.resolve(__dirname, '..', 'worktree-setup.sh');

function runGit(cwd, args) {
  const res = spawnSync('git', args, { cwd, encoding: 'utf8' });
  assert.equal(
    res.status,
    0,
    `git ${args.join(' ')} failed in ${cwd}: ${res.stderr || res.stdout}`,
  );
  return res.stdout.trim();
}

function nativeRealpath(targetPath) {
  return typeof realpathSync.native === 'function'
    ? realpathSync.native(targetPath)
    : realpathSync(targetPath);
}

function withTempWorktreePair(fn) {
  const base = mkdtempSync(path.join(os.tmpdir(), 'mm3a-worktree-setup-'));
  const mainRoot = path.join(base, 'main');
  const childRoot = path.join(base, 'child');
  mkdirSync(mainRoot, { recursive: true });
  try {
    runGit(mainRoot, ['init', '-b', 'main']);
    runGit(mainRoot, ['config', 'user.email', 'test@example.com']);
    runGit(mainRoot, ['config', 'user.name', 'Test User']);
    writeFileSync(path.join(mainRoot, 'README.md'), 'root\n', 'utf8');
    runGit(mainRoot, ['add', 'README.md']);
    runGit(mainRoot, ['commit', '-m', 'init']);
    runGit(mainRoot, ['worktree', 'add', '-b', 'feat/child', childRoot]);
    return fn({
      base: nativeRealpath(base),
      mainRoot: nativeRealpath(mainRoot),
      childRoot: nativeRealpath(childRoot),
    });
  } finally {
    rmSync(base, { recursive: true, force: true });
  }
}

function createFakePython(rootDir) {
  if (process.platform === 'win32') {
    const scriptsDir = path.join(rootDir, '.venv', 'Scripts');
    mkdirSync(scriptsDir, { recursive: true });
    const pyPath = path.join(scriptsDir, 'python.exe');
    // Windows 下 spawnSync 无法直接执行 shebang 脚本；复用无外部 DLL 依赖的 node.exe 以响应 --version。
    copyFileSync(process.execPath, pyPath);
    return pyPath;
  }
  const binDir = path.join(rootDir, '.venv', 'bin');
  mkdirSync(binDir, { recursive: true });
  const pyPath = path.join(binDir, 'python3');
  writeFileSync(pyPath, '#!/bin/sh\necho "Python 3.12.0"\n', 'utf8');
  chmodSync(pyPath, 0o755);
  return pyPath;
}

test('resolveMainWorktreeRoot: 非 git 仓库返回 null，主仓返回 null，子 worktree 返回主仓真实路径', () => {
  const nonGitDir = mkdtempSync(path.join(os.tmpdir(), 'mm3a-non-git-'));
  try {
    assert.equal(resolveMainWorktreeRoot(nonGitDir), null);
  } finally {
    rmSync(nonGitDir, { recursive: true, force: true });
  }

  withTempWorktreePair(({ mainRoot, childRoot }) => {
    assert.equal(resolveMainWorktreeRoot(mainRoot), null);
    assert.equal(resolveMainWorktreeRoot(childRoot), mainRoot);
  });
});

test('resolvePythonBin: 优先子 worktree .venv，缺失时回退主仓 .venv', () => {
  withTempWorktreePair(({ mainRoot, childRoot }) => {
    const mainPy = createFakePython(mainRoot);
    assert.equal(resolvePythonBin(childRoot), mainPy);

    const childPy = createFakePython(childRoot);
    assert.equal(resolvePythonBin(childRoot), childPy);
  });
});

test('detectOfficialFirmwarePath: 按 env -> 子 worktree -> 主仓顺序查找 MM3A-1.2.5.fot', () => {
  const prevEnv = process.env.MM3A_OFFICIAL_FW_DIR;
  try {
    delete process.env.MM3A_OFFICIAL_FW_DIR;
    withTempWorktreePair(({ base, mainRoot, childRoot }) => {
      assert.equal(detectOfficialFirmwarePath(childRoot), null);

      const mainFw = path.join(mainRoot, 'firmware', 'assets', 'official', 'MM3A-1.2.5.fot');
      mkdirSync(path.dirname(mainFw), { recursive: true });
      writeFileSync(mainFw, 'main-fw', 'utf8');
      assert.equal(detectOfficialFirmwarePath(childRoot), mainFw);

      const childFw = path.join(childRoot, 'firmware', 'assets', 'official', 'MM3A-1.2.5.fot');
      mkdirSync(path.dirname(childFw), { recursive: true });
      writeFileSync(childFw, 'child-fw', 'utf8');
      assert.equal(detectOfficialFirmwarePath(childRoot), childFw);

      const envDir = path.join(base, 'env-fw');
      const envFw = path.join(envDir, 'MM3A-1.2.5.fot');
      mkdirSync(envDir, { recursive: true });
      writeFileSync(envFw, 'env-fw', 'utf8');
      process.env.MM3A_OFFICIAL_FW_DIR = envDir;
      assert.equal(detectOfficialFirmwarePath(childRoot), envFw);
    });
  } finally {
    if (prevEnv === undefined) {
      delete process.env.MM3A_OFFICIAL_FW_DIR;
    } else {
      process.env.MM3A_OFFICIAL_FW_DIR = prevEnv;
    }
  }
});

test('worktree-setup.sh --links-only: 幂等建链、复制生成目录且剔除冗余 CLAUDE.md、主仓安全跳过', () => {
  withTempWorktreePair(({ mainRoot, childRoot }) => {
    createFakePython(mainRoot);
    const mainFwDir = path.join(mainRoot, 'firmware', 'assets', 'official');
    mkdirSync(mainFwDir, { recursive: true });
    writeFileSync(path.join(mainFwDir, 'MM3A-1.2.5.fot'), 'fw', 'utf8');

    for (const dir of ['.agents', '.claude', '.codex', '.cursor']) {
      const target = path.join(mainRoot, dir);
      mkdirSync(target, { recursive: true });
      writeFileSync(path.join(target, 'sample.md'), `${dir}\n`, 'utf8');
    }
    writeFileSync(path.join(mainRoot, '.claude', 'CLAUDE.md'), 'stale\n', 'utf8');

    // 首次执行：建链并复制生成目录。
    const first = spawnSync('bash', [SETUP_SCRIPT, '--links-only'], {
      cwd: childRoot,
      encoding: 'utf8',
    });
    assert.equal(first.status, 0, first.stderr || first.stdout);

    assert.equal(lstatSync(path.join(childRoot, '.venv')).isSymbolicLink(), true);
    const normalizeLinkTarget = (p) =>
      process.platform === 'win32' ? p.replace(/[\\/]+$/, '') : p;
    assert.equal(
      normalizeLinkTarget(readlinkSync(path.join(childRoot, '.venv'))),
      path.join(mainRoot, '.venv'),
    );

    const childFwLink = path.join(childRoot, 'firmware', 'assets', 'official');
    assert.equal(lstatSync(childFwLink).isSymbolicLink(), true);
    assert.equal(normalizeLinkTarget(readlinkSync(childFwLink)), mainFwDir);

    for (const dir of ['.agents', '.claude', '.codex', '.cursor']) {
      assert.equal(existsSync(path.join(childRoot, dir, 'sample.md')), true);
    }
    assert.equal(existsSync(path.join(childRoot, '.claude', 'CLAUDE.md')), false);

    // 重复执行：完全幂等，符号链接保持不变。
    const second = spawnSync('bash', [SETUP_SCRIPT, '--links-only'], {
      cwd: childRoot,
      encoding: 'utf8',
    });
    assert.equal(second.status, 0, second.stderr || second.stdout);
    assert.match(second.stdout, /\[skip\] \.venv 已存在符号链接/);
    assert.match(second.stdout, /\[skip\] firmware\/assets\/official 已存在符号链接/);
    assert.equal(
      normalizeLinkTarget(readlinkSync(path.join(childRoot, '.venv'))),
      path.join(mainRoot, '.venv'),
    );

    // 主仓执行：安全退出且不创建自环。
    const onMain = spawnSync('bash', [SETUP_SCRIPT, '--links-only'], {
      cwd: mainRoot,
      encoding: 'utf8',
    });
    assert.equal(onMain.status, 0, onMain.stderr || onMain.stdout);
    assert.equal(lstatSync(path.join(mainRoot, '.venv')).isSymbolicLink(), false);
  });
});

test('parseOnlyGroups: 支持单组、site 组、逗号分隔多组去重与 all 归一化，拒绝空项与未知组', () => {
  assert.deepEqual(parseOnlyGroups('agents'), ['agents']);
  assert.deepEqual(parseOnlyGroups('site'), ['site']);
  assert.deepEqual(parseOnlyGroups('agents, spec ,api,agents'), ['agents', 'spec', 'api']);
  assert.deepEqual(parseOnlyGroups('api,all'), ['all']);
  assert.throws(() => parseOnlyGroups(''), /无效/);
  assert.throws(() => parseOnlyGroups('agents,'), /无效/);
  assert.throws(() => parseOnlyGroups('agents,unknown'), /无效/);
});

test('buildVerificationPlan: api 与 all 默认挂载 DTO 零漂移校验且置于 Wave 2 Lane A（单 Cargo 拥有者）', () => {
  const api = buildVerificationPlan({ onlyGroups: ['api'], cpuCount: 10 });
  const all = buildVerificationPlan({ onlyGroups: ['all'], cpuCount: 10 });
  const web = buildVerificationPlan({ onlyGroups: ['web'], cpuCount: 10 });

  const hasDtoStep = (groups) =>
    groups.some((group) =>
      (group.steps ?? []).some(
        (step) =>
          step.cmd === 'node' &&
          Array.isArray(step.args) &&
          step.args[0] === 'scripts/generate_studio_types.mjs' &&
          step.args[1] === '--check',
      ),
    );

  assert.equal(hasDtoStep(api.wave1), false);
  assert.equal(hasDtoStep(api.wave2.laneA), true);
  assert.equal(hasDtoStep(all.wave2.laneA), true);
  assert.equal(hasDtoStep(web.wave1), false);
  assert.equal(hasDtoStep(web.wave2.laneA), false);
  assert.equal(hasDtoStep(web.wave2.laneB), false);
});

test('buildVerificationPlan: all 模式下跨组门禁只执行一次，--only web 仍保持自包含且 build->dist_purity 串行', () => {
  const countStepLabel = (plan, label) => {
    const groups = [...plan.wave1, ...plan.wave2.laneA, ...plan.wave2.laneB, ...plan.wave3];
    return groups.reduce(
      (sum, group) => sum + (group.steps ?? []).filter((step) => step.label === label).length,
      0,
    );
  };
  const countGroupId = (plan, id) => {
    const groups = [...plan.wave1, ...plan.wave2.laneA, ...plan.wave2.laneB, ...plan.wave3];
    return groups.filter((group) => group.id === id).length;
  };

  const all = buildVerificationPlan({ onlyGroups: ['all'], cpuCount: 10 });
  const web = buildVerificationPlan({ onlyGroups: ['web'], cpuCount: 10 });
  const webAndAgents = buildVerificationPlan({ onlyGroups: ['web', 'agents'], cpuCount: 10 });

  assert.equal(countStepLabel(all, 'node scripts/verify_rust_architecture.mjs'), 1);
  assert.equal(countStepLabel(all, 'node scripts/verify_anti_false_green.mjs'), 1);
  assert.equal(countGroupId(all, 'agents-budget'), 1);

  assert.equal(countStepLabel(web, 'node scripts/verify_rust_architecture.mjs'), 1);
  assert.equal(countStepLabel(web, 'node scripts/verify_anti_false_green.mjs'), 1);
  assert.equal(countGroupId(web, 'agents-budget'), 1);

  assert.equal(countGroupId(webAndAgents, 'agents-budget'), 1);
  assert.equal(countStepLabel(webAndAgents, 'node scripts/verify_rust_architecture.mjs'), 1);

  const webHeavy = web.wave2.laneB.find((group) => group.id === 'web-heavy');
  assert.ok(
    webHeavy && Array.isArray(webHeavy.parallelLanes) && webHeavy.parallelLanes.length >= 3,
  );
  const buildLane = webHeavy.parallelLanes.find((lane) =>
    lane.some((step) => step.label === 'pnpm --filter @mm3a/studio build'),
  );
  assert.ok(buildLane, 'web 并行泳道必须包含 studio build');
  assert.deepEqual(
    buildLane.map((step) => step.label),
    ['pnpm --filter @mm3a/studio build', 'node scripts/verify_dist_purity.mjs'],
  );
});

test('findFirmwarePythonFiles: 递归扫描子目录并排除 __pycache__', () => {
  const tmpRoot = mkdtempSync(path.join(os.tmpdir(), 'mm3a-py-scan-'));
  try {
    const toolsDir = path.join(tmpRoot, 'firmware', 'tools');
    const subDir = path.join(toolsDir, 'unicorn_verify');
    const cacheDir = path.join(subDir, '__pycache__');
    mkdirSync(cacheDir, { recursive: true });
    writeFileSync(path.join(toolsDir, 'build_patch.py'), '', 'utf8');
    writeFileSync(path.join(subDir, 'checks_core.py'), '', 'utf8');
    writeFileSync(path.join(cacheDir, 'ignored.py'), '', 'utf8');
    writeFileSync(path.join(subDir, 'notes.md'), '', 'utf8');

    const files = findFirmwarePythonFiles(tmpRoot).map((p) => p.replaceAll('\\', '/'));
    assert.deepEqual(files, [
      'firmware/tools/build_patch.py',
      'firmware/tools/unicorn_verify/checks_core.py',
    ]);
  } finally {
    rmSync(tmpRoot, { recursive: true, force: true });
  }
});

test('worktree-setup.sh: COMMON_DIR 识别 POSIX 与 Windows Git Bash 盘符绝对路径，不误拼相对前缀', () => {
  const scriptText = readFileSync(SETUP_SCRIPT, 'utf8');
  const caseMatch = scriptText.match(/case "\$COMMON_DIR" in[\s\S]*?esac/);
  assert.ok(caseMatch, '未在 scripts/worktree-setup.sh 中找到 case "$COMMON_DIR" 归一化块');

  const snippet = `${caseMatch[0]}\nprintf '%s' "$COMMON_DIR"`;
  const resolveCommonDir = (currentRoot, commonDir) => {
    // 经 stdin（bash -s）传入片段，避免 Windows CreateProcess / MSYS2 在 argv 中折叠 case 模式的反斜杠。
    const res = spawnSync('bash', ['-s'], {
      input: `${snippet}\n`,
      encoding: 'utf8',
      env: { ...process.env, CURRENT_ROOT: currentRoot, COMMON_DIR: commonDir },
    });
    assert.equal(res.status, 0, res.stderr || res.stdout);
    return res.stdout;
  };

  assert.equal(resolveCommonDir('/tmp/child', '/tmp/main/.git'), '/tmp/main/.git');
  assert.equal(resolveCommonDir('/c/work/child', 'C:/work/main/.git'), 'C:/work/main/.git');
  assert.equal(resolveCommonDir('/c/work/child', 'D:\\work\\main\\.git'), 'D:\\work\\main\\.git');
  assert.equal(resolveCommonDir('/tmp/child', '../main/.git'), '/tmp/child/../main/.git');
});
