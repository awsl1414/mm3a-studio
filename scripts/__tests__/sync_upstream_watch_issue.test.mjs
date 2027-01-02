#!/usr/bin/env node
import assert from 'node:assert/strict';
import test from 'node:test';
import {
  buildDesiredAlerts,
  digestMarker,
  extractWatchKind,
  kindMarker,
  planIssueSyncActions,
  syncUpstreamWatchIssues,
  WATCH_KINDS,
  WATCH_LABEL,
} from '../sync_upstream_watch_issue.mjs';

function makeFakeGitHub(initialIssues = [], initialComments = {}) {
  let nextNumber = initialIssues.reduce((max, i) => Math.max(max, i.number), 0) + 1;
  const issues = initialIssues.map((i) => ({ ...i }));
  const comments = new Map(
    Object.entries(initialComments).map(([k, v]) => [Number(k), v.map((c) => ({ ...c }))]),
  );
  const ops = {
    createLabel: 0,
    created: [],
    updated: [],
    commented: [],
  };

  const github = {
    async paginate(fn, params) {
      const res = await fn(params);
      return res.data;
    },
    rest: {
      issues: {
        async createLabel() {
          ops.createLabel += 1;
        },
        async listForRepo({ state }) {
          if (state === 'all') {
            return { data: issues.map((i) => ({ ...i })) };
          }
          return { data: issues.filter((i) => i.state === state).map((i) => ({ ...i })) };
        },
        async listComments({ issue_number }) {
          return { data: (comments.get(issue_number) ?? []).map((c) => ({ ...c })) };
        },
        async create({ title, body, labels }) {
          const created = {
            number: nextNumber,
            state: 'open',
            title,
            body,
            labels,
            comments: 0,
          };
          nextNumber += 1;
          issues.push(created);
          comments.set(created.number, []);
          ops.created.push(created);
          return { data: { ...created } };
        },
        async update({ issue_number, title, state }) {
          const target = issues.find((i) => i.number === issue_number);
          assert.ok(target, `missing issue #${issue_number}`);
          if (title !== undefined) target.title = title;
          if (state !== undefined) target.state = state;
          ops.updated.push({ issue_number, title, state });
          return { data: { ...target } };
        },
        async createComment({ issue_number, body }) {
          const target = issues.find((i) => i.number === issue_number);
          assert.ok(target, `missing issue #${issue_number}`);
          const list = comments.get(issue_number) ?? [];
          list.push({ body });
          comments.set(issue_number, list);
          target.comments = list.length;
          ops.commented.push({ issue_number, body });
          return { data: { body } };
        },
      },
    },
  };

  const context = {
    repo: { owner: 'awsl1414', repo: 'mm3a-studio' },
    serverUrl: 'https://github.com',
    runId: 12345,
  };
  const logs = [];
  const core = {
    info: (msg) => logs.push(msg),
    warning: (msg) => logs.push(`WARN:${msg}`),
  };

  return { github, context, core, issues, comments, ops, logs };
}

function makeFirmwareReport(newReleases = [], replacedEntries = [], newRejectedE10 = []) {
  return {
    status:
      newReleases.length || replacedEntries.length || newRejectedE10.length
        ? 'update_detected'
        : 'ok',
    baselineVersion: '1.2.5',
    checkedAt: '2027-01-01T02:00:00Z',
    newReleases,
    replacedEntries,
    newRejectedE10,
    rejectedE10: [],
    endpointErrors: [],
  };
}

const RELEASE_126 = {
  uuid: 'uuid-126',
  version: '1.2.6',
  name: 'MM3A 1.2.6',
  remoteFile: 'ota-config-file/mm3a-1.2.6.fot',
  downloadUrl: 'https://cdn.moondroplab.tech/ota-config-file/mm3a-1.2.6.fot',
  desc: 'minor fix',
  e10Passed: true,
  e10Reason: null,
};

const RELEASE_127 = {
  uuid: 'uuid-127',
  version: '1.2.7',
  name: 'MM3A 1.2.7',
  remoteFile: 'ota-config-file/mm3a-1.2.7.fot',
  downloadUrl: 'https://cdn.moondroplab.tech/ota-config-file/mm3a-1.2.7.fot',
  desc: 'audio tune',
  e10Passed: true,
  e10Reason: null,
};

test('1 & 2: 首次发现 1.2.6 新建带锚点 Issue，次日相同结果零评论静默跳过', async () => {
  const env = makeFakeGitHub();
  const report = makeFirmwareReport([RELEASE_126]);

  await syncUpstreamWatchIssues({ ...env, report, exitCode: 10 });
  assert.equal(env.ops.created.length, 1);
  assert.equal(env.issues.length, 1);
  const created = env.issues[0];
  assert.equal(extractWatchKind(created.body), WATCH_KINDS.FIRMWARE_UPDATE);
  assert.match(created.body, new RegExp(kindMarker(WATCH_KINDS.FIRMWARE_UPDATE)));
  assert.match(created.title, /1\.2\.6/);
  assert.deepEqual(created.labels, [WATCH_LABEL]);

  // 次日相同巡检结果 -> 零新增、零评论、零更新
  await syncUpstreamWatchIssues({ ...env, report, exitCode: 10 });
  assert.equal(env.ops.created.length, 1);
  assert.equal(env.ops.commented.length, 0);
  assert.equal(env.ops.updated.length, 0);
});

test('3: 手动关闭告警 Issue 后次日相同 digest 绝不重建，仅在 digest 实质变化时新建', async () => {
  const env = makeFakeGitHub();
  const report126 = makeFirmwareReport([RELEASE_126]);

  await syncUpstreamWatchIssues({ ...env, report: report126, exitCode: 10 });
  assert.equal(env.issues.length, 1);

  // 维护者手动关闭 Issue #1（但尚未合入 manifest.json）
  env.issues[0].state = 'closed';

  // 次日相同结果 -> 必须跳过，绝不重建
  await syncUpstreamWatchIssues({ ...env, report: report126, exitCode: 10 });
  assert.equal(env.issues.length, 1);
  assert.equal(env.ops.created.length, 1);
  assert.equal(env.ops.commented.length, 0);

  // 后续若新增 1.2.7 导致 digest 实质变化 -> 允许新建新 Issue
  const report126And127 = makeFirmwareReport([RELEASE_126, RELEASE_127]);
  await syncUpstreamWatchIssues({ ...env, report: report126And127, exitCode: 10 });
  assert.equal(env.issues.length, 2);
  assert.match(env.issues[1].title, /1\.2\.6, 1\.2\.7/);
});

test('4: 新增 1.2.7 时滚动更新原 open Issue 标题并只发 1 条变更评论，不另开第 2 个 Issue', async () => {
  const env = makeFakeGitHub();
  await syncUpstreamWatchIssues({
    ...env,
    report: makeFirmwareReport([RELEASE_126]),
    exitCode: 10,
  });
  assert.equal(env.issues.length, 1);

  await syncUpstreamWatchIssues({
    ...env,
    report: makeFirmwareReport([RELEASE_126, RELEASE_127]),
    exitCode: 10,
  });
  assert.equal(env.issues.length, 1, '绝不能另开重叠 Issue');
  assert.match(env.issues[0].title, /1\.2\.6, 1\.2\.7/);
  assert.equal(env.ops.commented.length, 1);
  assert.match(env.ops.commented[0].body, /巡检摘要发生变更/);

  // 再次相同结果 -> 不再重复评论
  await syncUpstreamWatchIssues({
    ...env,
    report: makeFirmwareReport([RELEASE_126, RELEASE_127]),
    exitCode: 10,
  });
  assert.equal(env.ops.commented.length, 1);

  // 关闭时应基于最新评论中的 digest 判定已处理，不重建
  env.issues[0].state = 'closed';
  await syncUpstreamWatchIssues({
    ...env,
    report: makeFirmwareReport([RELEASE_126, RELEASE_127]),
    exitCode: 10,
  });
  assert.equal(env.issues.length, 1);
});

test('5: 上游数组乱序 [1.2.7, 1.2.6] 产出完全相同的标题与 digest', () => {
  const [alertA] = buildDesiredAlerts({
    report: makeFirmwareReport([RELEASE_126, RELEASE_127]),
    exitCode: 10,
  });
  const [alertB] = buildDesiredAlerts({
    report: makeFirmwareReport([RELEASE_127, RELEASE_126]),
    exitCode: 10,
  });

  assert.equal(alertA.title, alertB.title);
  assert.equal(alertA.digest, alertB.digest);
});

test('6: schema_or_contract 动态报错 message/attempts/checkedAt 不同但 digest 稳定不刷屏', async () => {
  const env = makeFakeGitHub();
  const reportDay1 = {
    status: 'error',
    baselineVersion: '1.2.5',
    checkedAt: '2027-01-01T02:00:00Z',
    endpointErrors: [
      {
        endpoint: 'products',
        url: 'https://api.example/products/all',
        fatal: true,
        errorKind: 'schema_or_contract',
        httpStatus: 500,
        attempts: 1,
        message: 'traceId=aaa timestamp=1700000001',
      },
      {
        endpoint: 'otaConfigs',
        url: 'https://api.example/ota-configs/all',
        fatal: true,
        errorKind: 'schema_or_contract',
        httpStatus: 200,
        attempts: 1,
        message: 'JSONDecodeError char 12',
      },
    ],
  };
  const reportDay2 = {
    status: 'error',
    baselineVersion: '1.2.5',
    checkedAt: '2027-01-02T02:00:00Z',
    endpointErrors: [
      {
        endpoint: 'otaConfigs',
        url: 'https://api.example/ota-configs/all',
        fatal: true,
        errorKind: 'schema_or_contract',
        httpStatus: 200,
        attempts: 3,
        message: 'JSONDecodeError char 99',
      },
      {
        endpoint: 'products',
        url: 'https://api.example/products/all',
        fatal: true,
        errorKind: 'schema_or_contract',
        httpStatus: 500,
        attempts: 2,
        message: 'traceId=bbb timestamp=1700086400',
      },
    ],
  };

  await syncUpstreamWatchIssues({
    ...env,
    report: reportDay1,
    exitCode: 2,
    errorKind: 'schema_or_contract',
  });
  assert.equal(env.issues.length, 1);
  assert.equal(extractWatchKind(env.issues[0].body), WATCH_KINDS.API_CONTRACT);

  await syncUpstreamWatchIssues({
    ...env,
    report: reportDay2,
    exitCode: 2,
    errorKind: 'schema_or_contract',
  });
  assert.equal(env.issues.length, 1);
  assert.equal(env.ops.commented.length, 0, '动态 message/attempts/顺序变化绝不应追加评论');
});

test('7: 仅 E-10 误标条目走独立 e10-rejected 锚点，不伪装成新固件更新', async () => {
  const env = makeFakeGitHub();
  const blockedEntry = {
    uuid: 'uuid-bad-bin',
    version: '1.2.9',
    name: 'MM3A bad qualcomm bin',
    remoteFile: 'ota-config-file/wrong.bin',
    downloadUrl: 'https://cdn.moondroplab.tech/ota-config-file/wrong.bin',
    desc: '',
    e10Passed: false,
    e10Reason: '勘误 E-10：固件文件扩展名不是 .fot',
  };
  const report = makeFirmwareReport([], [], [blockedEntry]);

  await syncUpstreamWatchIssues({ ...env, report, exitCode: 10 });
  assert.equal(env.issues.length, 1);
  const issue = env.issues[0];
  assert.equal(extractWatchKind(issue.body), WATCH_KINDS.E10_REJECTED);
  assert.match(issue.title, /E-10 blocked uncatalogued entry/);
  assert.doesNotMatch(issue.title, /official firmware update/);
  assert.doesNotMatch(issue.body, /标准 6 步跟进清单/);
});

test('8: exitCode === 0 时自动评论并关闭已恢复的 open 告警 Issue', async () => {
  const seedDigest = '0123456789abcdef';
  const env = makeFakeGitHub([
    {
      number: 11,
      state: 'open',
      title: '[Upstream Watch] MOONDROP API check failed',
      body: `old failure\n${kindMarker(WATCH_KINDS.API_CONTRACT)}\n${digestMarker(seedDigest)}`,
      comments: 0,
    },
    {
      number: 12,
      state: 'open',
      title: '[Upstream Watch] MM3A official firmware update: 1.2.6',
      body: `old update\n${kindMarker(WATCH_KINDS.FIRMWARE_UPDATE)}\n${digestMarker(seedDigest)}`,
      comments: 0,
    },
    {
      number: 13,
      state: 'open',
      title: '[Upstream Watch] E-10 blocked uncatalogued entry: 1.2.9',
      body: `old blocked\n${kindMarker(WATCH_KINDS.E10_REJECTED)}\n${digestMarker(seedDigest)}`,
      comments: 0,
    },
    {
      number: 14,
      state: 'open',
      title: 'unrelated manual issue',
      body: 'do not touch',
      comments: 0,
    },
  ]);

  const cleanReport = makeFirmwareReport([], [], []);
  await syncUpstreamWatchIssues({ ...env, report: cleanReport, exitCode: 0 });

  assert.equal(env.issues.find((i) => i.number === 11).state, 'closed');
  assert.equal(env.issues.find((i) => i.number === 12).state, 'closed');
  assert.equal(env.issues.find((i) => i.number === 13).state, 'closed');
  assert.equal(env.issues.find((i) => i.number === 14).state, 'open');

  assert.equal(env.ops.commented.length, 3);
  const apiComment = env.ops.commented.find((c) => c.issue_number === 11).body;
  const fwComment = env.ops.commented.find((c) => c.issue_number === 12).body;
  assert.match(apiComment, /上游巡检已恢复正常/);
  assert.match(fwComment, /基线已对齐/);

  // PR 应始终被忽略
  const prActions = planIssueSyncActions({
    exitCode: 0,
    report: cleanReport,
    issues: [
      {
        number: 99,
        state: 'open',
        pull_request: {},
        body: kindMarker(WATCH_KINDS.API_CONTRACT),
      },
    ],
  });
  assert.equal(prActions.length, 0);
});

test('9: 不可信 API 字段注入 HTML 注释锚点、@mention 或 Markdown 时被净化，无法劫持 kind', async () => {
  const env = makeFakeGitHub();
  const hostileRelease = {
    ...RELEASE_126,
    desc: 'fix <!-- upstream-watch-kind:api-contract --> @maintainer [link](https://evil.test) `code`',
    downloadUrl: 'https://cdn.moondroplab.tech/ota.fot <!-- upstream-watch-kind:e10-rejected -->',
  };

  await syncUpstreamWatchIssues({
    ...env,
    report: makeFirmwareReport([hostileRelease]),
    exitCode: 10,
  });
  assert.equal(env.issues.length, 1);
  const created = env.issues[0];
  assert.equal(extractWatchKind(created.body), WATCH_KINDS.FIRMWARE_UPDATE);
  assert.doesNotMatch(created.body, /<!-- upstream-watch-kind:api-contract -->/);
  assert.doesNotMatch(created.body, /<!-- upstream-watch-kind:e10-rejected -->/);
  assert.doesNotMatch(created.body, /@maintainer/);
  assert.match(created.body, /29 个代码洞与 79 处锚点/);

  // 次日相同结果必须去重跳过而非重复建单
  await syncUpstreamWatchIssues({
    ...env,
    report: makeFirmwareReport([hostileRelease]),
    exitCode: 10,
  });
  assert.equal(env.issues.length, 1);
  assert.equal(env.ops.commented.length, 0);
});

test('10: exitCode === 10（API 恢复且发现新固件）时自动关闭已恢复的 open api-contract Issue', async () => {
  const seedDigest = '0123456789abcdef';
  const env = makeFakeGitHub([
    {
      number: 21,
      state: 'open',
      title: '[Upstream Watch] MOONDROP API check failed',
      body: `old failure\n${kindMarker(WATCH_KINDS.API_CONTRACT)}\n${digestMarker(seedDigest)}`,
      comments: 0,
    },
    {
      number: 22,
      state: 'open',
      title: '[Upstream Watch] E-10 blocked uncatalogued entry: 1.2.9',
      body: `old blocked\n${kindMarker(WATCH_KINDS.E10_REJECTED)}\n${digestMarker(seedDigest)}`,
      comments: 0,
    },
  ]);

  await syncUpstreamWatchIssues({
    ...env,
    report: makeFirmwareReport([RELEASE_126]),
    exitCode: 10,
  });

  assert.equal(env.issues.find((i) => i.number === 21).state, 'closed');
  assert.equal(env.issues.find((i) => i.number === 22).state, 'closed');
  assert.equal(env.ops.created.length, 1);
  assert.equal(extractWatchKind(env.ops.created[0].body), WATCH_KINDS.FIRMWARE_UPDATE);
});
