import { createHash } from 'node:crypto';

export const WATCH_LABEL = 'upstream-firmware';

export const WATCH_KINDS = Object.freeze({
  FIRMWARE_UPDATE: 'firmware-update',
  E10_REJECTED: 'e10-rejected',
  API_CONTRACT: 'api-contract',
});

const KIND_ANCHOR_RE = /<!--\s*upstream-watch-kind:([a-z0-9-]+)\s*-->/g;
const DIGEST_ANCHOR_RE = /<!--\s*upstream-watch-digest:([0-9a-f]+)\s*-->/g;

function replaceControlCharsWithSpace(text) {
  let out = '';
  for (let i = 0; i < text.length; i += 1) {
    const code = text.charCodeAt(i);
    out += code < 0x20 || code === 0x7f ? ' ' : text[i];
  }
  return out;
}

/**
 * 清洗来自第三方 API 的不可信文本，消除 HTML 注释锚点注入（`<!--`/`-->`）、
 * Markdown 语法注入、控制字符以及 `@mention` 误触发。
 */
export function sanitizeUntrustedText(value, { fallback = '(空)', maxLength = 400 } = {}) {
  const raw = String(value ?? '');
  if (!raw.trim()) return fallback;
  const cleaned = replaceControlCharsWithSpace(
    raw.replaceAll('\r\n', '\n').replaceAll('\r', '\n').replaceAll('\n', ' / '),
  )
    .replace(/<!--/g, '&lt;!--')
    .replace(/-->/g, '--&gt;')
    .replace(/([<>`[\]\\])/g, '\\$1')
    .replace(/@([A-Za-z0-9_-]+)/g, '@\u200b$1')
    .trim();
  if (!cleaned) return fallback;
  return cleaned.length > maxLength ? `${cleaned.slice(0, maxLength)}…` : cleaned;
}

/**
 * 清洗放入 Markdown 行内代码（`` `...` ``）的不可信字段（移除反引号、HTML 注释与控制字符）。
 */
export function sanitizeInlineCode(value, { fallback = '(无)', maxLength = 300 } = {}) {
  const raw = String(value ?? '');
  if (!raw.trim()) return fallback;
  const cleaned = replaceControlCharsWithSpace(raw)
    .replace(/<!--/g, '')
    .replace(/-->/g, '')
    .replace(/`/g, "'")
    .trim();
  if (!cleaned) return fallback;
  return cleaned.length > maxLength ? `${cleaned.slice(0, maxLength)}…` : cleaned;
}

export function kindMarker(kind) {
  return `<!-- upstream-watch-kind:${kind} -->`;
}

export function digestMarker(digest) {
  return `<!-- upstream-watch-digest:${digest} -->`;
}

export function extractWatchKind(body) {
  if (typeof body !== 'string') {
    return null;
  }
  // 取正文末尾的权威尾部锚点，避免任何正文前置内容劫持分类。
  let latest = null;
  KIND_ANCHOR_RE.lastIndex = 0;
  let match = KIND_ANCHOR_RE.exec(body);
  while (match !== null) {
    latest = match[1];
    match = KIND_ANCHOR_RE.exec(body);
  }
  return latest;
}

export function extractLatestDigestFromText(text) {
  if (typeof text !== 'string') {
    return null;
  }
  let latest = null;
  DIGEST_ANCHOR_RE.lastIndex = 0;
  let match = DIGEST_ANCHOR_RE.exec(text);
  while (match !== null) {
    latest = match[1];
    match = DIGEST_ANCHOR_RE.exec(text);
  }
  return latest;
}

export function getCurrentIssueDigest(issue, comments = []) {
  for (let i = comments.length - 1; i >= 0; i -= 1) {
    const found = extractLatestDigestFromText(comments[i]?.body);
    if (found) {
      return found;
    }
  }
  return extractLatestDigestFromText(issue?.body);
}

function compareStrings(a, b) {
  const left = String(a ?? '');
  const right = String(b ?? '');
  if (left < right) return -1;
  if (left > right) return 1;
  return 0;
}

function compareTuple(left, right) {
  const len = Math.max(left.length, right.length);
  for (let i = 0; i < len; i += 1) {
    const cmp = compareStrings(left[i], right[i]);
    if (cmp !== 0) return cmp;
  }
  return 0;
}

function dedupeByKey(items, keyFn) {
  const seen = new Set();
  const out = [];
  for (const item of items) {
    const key = keyFn(item);
    if (seen.has(key)) continue;
    seen.add(key);
    out.push(item);
  }
  return out;
}

export function sortReleaseEntries(items = []) {
  return [...items].sort((a, b) =>
    compareTuple(
      [a?.uuid ?? '', a?.version ?? '', a?.remoteFile ?? ''],
      [b?.uuid ?? '', b?.version ?? '', b?.remoteFile ?? ''],
    ),
  );
}

export function sortReplacedEntries(items = []) {
  return [...items].sort((a, b) =>
    compareTuple(
      [a?.uuid ?? '', a?.newFile ?? '', a?.oldFile ?? ''],
      [b?.uuid ?? '', b?.newFile ?? '', b?.oldFile ?? ''],
    ),
  );
}

export function sortRejectedE10(items = []) {
  return [...items].sort((a, b) =>
    compareTuple(
      [a?.uuid ?? '', a?.source ?? '', a?.remoteFile ?? ''],
      [b?.uuid ?? '', b?.source ?? '', b?.remoteFile ?? ''],
    ),
  );
}

export function sortFatalErrors(items = []) {
  return [...items].sort((a, b) =>
    compareTuple(
      [a?.endpoint ?? '', a?.errorKind ?? '', a?.httpStatus ?? ''],
      [b?.endpoint ?? '', b?.errorKind ?? '', b?.httpStatus ?? ''],
    ),
  );
}

export function computeWatchDigest(payload) {
  return createHash('sha256').update(JSON.stringify(payload)).digest('hex').slice(0, 16);
}

function normalizePartitions(report) {
  const rawNew = Array.isArray(report?.newReleases) ? report.newReleases : [];
  const rawNewBlocked = Array.isArray(report?.newRejectedE10) ? report.newRejectedE10 : [];
  const passedNew = sortReleaseEntries(rawNew.filter((item) => item?.e10Passed !== false));
  const blockedNew = sortReleaseEntries(
    dedupeByKey(
      [...rawNewBlocked, ...rawNew.filter((item) => item?.e10Passed === false)],
      (item) => `${item?.uuid ?? ''}\0${item?.version ?? ''}\0${item?.remoteFile ?? ''}`,
    ),
  );
  const replaced = sortReplacedEntries(
    Array.isArray(report?.replacedEntries) ? report.replacedEntries : [],
  );
  const rejectedSummary = sortRejectedE10(
    Array.isArray(report?.rejectedE10) ? report.rejectedE10 : [],
  );
  return { passedNew, blockedNew, replaced, rejectedSummary };
}

function buildFirmwareUpdateAlert(report, { passedNew, replaced, rejectedSummary }, runUrl) {
  const releaseTags = passedNew.map((r) =>
    sanitizeInlineCode(r.version || r.name || r.uuid, { fallback: 'unknown', maxLength: 64 }),
  );
  const replacedTags = replaced.map(
    (r) =>
      `${sanitizeInlineCode(r.version || r.uuid, { fallback: 'unknown', maxLength: 64 })} (replaced)`,
  );
  const summaryTag = [...releaseTags, ...replacedTags].join(', ') || 'upstream change';
  const title = `[Upstream Watch] MM3A official firmware update: ${summaryTag}`;

  const digestPayload = {
    kind: WATCH_KINDS.FIRMWARE_UPDATE,
    baselineVersion: String(report?.baselineVersion ?? ''),
    newReleases: passedNew.map((r) => ({
      uuid: String(r.uuid ?? ''),
      version: String(r.version ?? ''),
      remoteFile: String(r.remoteFile ?? ''),
      desc: String(r.desc ?? ''),
      e10Passed: true,
    })),
    replacedEntries: replaced.map((r) => ({
      uuid: String(r.uuid ?? ''),
      oldFile: String(r.oldFile ?? ''),
      newFile: String(r.newFile ?? ''),
    })),
  };
  const digest = computeWatchDigest(digestPayload);

  const lines = [
    `检测到水月雨 **MM3A** 官方固件目录变更（当前仓库基线：\`v${report?.baselineVersion ?? ''}\`，巡检时间：\`${report?.checkedAt ?? ''}\`）。`,
    '',
    '> 安全红线：CI 仅拉取公开 JSON 元数据，**严禁下载、缓存或提交任何官方 `.fot` / `.bin` 专有二进制**。',
    '',
  ];

  if (passedNew.length > 0) {
    lines.push('### 新发现官方固件条目');
    for (const item of passedNew) {
      lines.push(
        `- **版本**：\`${sanitizeInlineCode(item.version, { fallback: '(空)' })}\`（名称：\`${sanitizeInlineCode(item.name, { fallback: '(空)' })}\`）`,
        `  - \`uuid\`: \`${sanitizeInlineCode(item.uuid, { fallback: '(无)' })}\``,
        `  - \`remoteFile\`: \`${sanitizeInlineCode(item.remoteFile, { fallback: '(无)' })}\``,
        `  - 下载链接：\`${sanitizeInlineCode(item.downloadUrl, { fallback: '(无)' })}\``,
        `  - \`desc\`: ${sanitizeUntrustedText(item.desc, { fallback: '(空)' })}`,
        '  - E-10 预检：通过（`.fot` 扩展名与非误标特征初检通过，待本地 SHA-256 与容器核验）',
      );
    }
    lines.push('');
  }

  if (replaced.length > 0) {
    lines.push('### 高危告警：已收录 UUID 的 `remoteFile` 被官方原地替换');
    for (const rep of replaced) {
      lines.push(
        `- **${sanitizeUntrustedText(rep.label, { fallback: '(未知)' })}** (\`uuid=${sanitizeInlineCode(rep.uuid, { fallback: '(无)' })}\`): \`${sanitizeInlineCode(rep.oldFile, { fallback: '(无)' })}\` → \`${sanitizeInlineCode(rep.newFile, { fallback: '(无)' })}\``,
        `  - 新链接：\`${sanitizeInlineCode(rep.newDownloadUrl, { fallback: '(无)' })}\``,
      );
    }
    lines.push('');
  }

  const blacklistItems = rejectedSummary.filter((r) => r.source === 'manifest_blacklist');
  if (blacklistItems.length > 0) {
    lines.push('### 已知 E-10 黑名单条目（供参考）');
    for (const rej of blacklistItems) {
      lines.push(
        `- \`v${sanitizeInlineCode(rej.version, { fallback: '(空)' })}\` (\`${sanitizeInlineCode(rej.uuid, { fallback: '(无)' })}\`): ${sanitizeUntrustedText(rej.reason, { fallback: '(无)' })}`,
      );
    }
    lines.push('');
  }

  lines.push(
    '### 标准 6 步跟进清单（详见 `firmware/baselines/UPSTREAM_UPDATE_SOP.md`）',
    '- [ ] 步骤 1：本地运行 `make firmware-upstream-check` 并下载 `.fot` 至 `firmware/assets/official/`（仅本地）',
    '- [ ] 步骤 2：E-10 容器真伪初检（`857,088 B`、`FOT\\0`、`QUEN`、`0xC6A3A868`、全量 CRC-16）',
    '- [ ] 步骤 3：运行 `check_upstream_firmware.py --diff-fot` 对比引导区、29 个代码洞与 79 处锚点（退出码 `20` 高危阻断）',
    '- [ ] 步骤 4：深度逆向并追加差分报告，更新 `firmware/baselines/manifest.json`',
    '- [ ] 步骤 5：补丁重定位、`build_patch.py --validate-profiles` 与 Unicorn `--require-firmware` 仿真门禁',
    '- [ ] 步骤 6：按需推进 OpenSpec 能力变更并跑通 `make verify`',
  );
  if (runUrl) {
    lines.push('', `工作流运行链接：[GitHub Actions Run](${runUrl})`);
  }

  return {
    kind: WATCH_KINDS.FIRMWARE_UPDATE,
    title,
    body: lines.join('\n'),
    digest,
  };
}

function buildE10RejectedAlert(report, blockedNew, runUrl) {
  const tags =
    blockedNew
      .map((r) =>
        sanitizeInlineCode(r.version || r.name || r.uuid, { fallback: 'unknown', maxLength: 64 }),
      )
      .join(', ') || 'blocked entry';
  const title = `[Upstream Watch] E-10 blocked uncatalogued entry: ${tags}`;

  const digestPayload = {
    kind: WATCH_KINDS.E10_REJECTED,
    baselineVersion: String(report?.baselineVersion ?? ''),
    newRejectedE10: blockedNew.map((r) => ({
      uuid: String(r.uuid ?? ''),
      version: String(r.version ?? ''),
      remoteFile: String(r.remoteFile ?? ''),
      e10Reason: String(r.e10Reason ?? ''),
    })),
  };
  const digest = computeWatchDigest(digestPayload);

  const lines = [
    `检测到未收录的官方目录条目被 **E-10 预检拦截**（当前仓库基线：\`v${report?.baselineVersion ?? ''}\`，巡检时间：\`${report?.checkedAt ?? ''}\`）。`,
    '',
    '> **重要**：以下条目**不是**可移植的 MM3A 新版本，请勿执行新版固件移植流程；仅需核实并登记至 `firmware/baselines/manifest.json` 的 `rejectedFirmwareEntries`。',
    '',
    '### 被拦截条目明细',
  ];

  for (const item of blockedNew) {
    lines.push(
      `- **版本**：\`${sanitizeInlineCode(item.version, { fallback: '(空)' })}\`（名称：\`${sanitizeInlineCode(item.name, { fallback: '(空)' })}\`）`,
      `  - \`uuid\`: \`${sanitizeInlineCode(item.uuid, { fallback: '(无)' })}\``,
      `  - \`remoteFile\`: \`${sanitizeInlineCode(item.remoteFile, { fallback: '(无)' })}\``,
      `  - 拦截原因：${sanitizeUntrustedText(item.e10Reason, { fallback: '未通过 E-10 预检' })}`,
    );
  }

  lines.push(
    '',
    '### 跟进步骤',
    '- [ ] 确认该条目是否为误标固件或非 `.fot` 资产（严禁下载提交至仓库）',
    '- [ ] 将其 `uuid`、`version`、`remoteFile` 与原因追加到 `firmware/baselines/manifest.json` 的 `rejectedFirmwareEntries`',
    '- [ ] 运行 `make firmware-check` 验证台账通过后关闭本 Issue',
  );
  if (runUrl) {
    lines.push('', `工作流运行链接：[GitHub Actions Run](${runUrl})`);
  }

  return {
    kind: WATCH_KINDS.E10_REJECTED,
    title,
    body: lines.join('\n'),
    digest,
  };
}

function buildApiContractAlert(report, errorKind, runUrl) {
  const fatalErrors = sortFatalErrors(
    (Array.isArray(report?.endpointErrors) ? report.endpointErrors : []).filter((e) => e?.fatal),
  );

  // 仅对稳定结构指纹计算摘要，避免动态 message / attempts / 时间戳导致每日重复评论。
  const digestPayload = {
    kind: WATCH_KINDS.API_CONTRACT,
    errorKind: String(errorKind ?? ''),
    fatalErrors: fatalErrors.map((e) => ({
      endpoint: String(e.endpoint ?? ''),
      errorKind: String(e.errorKind ?? ''),
      httpStatus: e.httpStatus ?? null,
    })),
  };
  const digest = computeWatchDigest(digestPayload);

  const lines = [
    `水月雨官方目录巡检在工作流自动重试后仍失败，错误分类为 **\`${errorKind}\`**（疑似上游 API 契约/Schema 变更，而非普通海外网络抖动）。`,
    '',
    `- 巡检时间：\`${report?.checkedAt ?? ''}\``,
    `- 基线版本：\`v${report?.baselineVersion ?? ''}\``,
  ];
  if (runUrl) {
    lines.push(`- 运行链接：[GitHub Actions Run](${runUrl})`);
  }
  lines.push('', '### 核心端点异常明细');
  for (const err of fatalErrors) {
    lines.push(
      `- **\`${sanitizeInlineCode(err.endpoint, { fallback: 'unknown' })}\`** (\`${sanitizeInlineCode(err.errorKind, { fallback: 'unknown' })}\`, HTTP \`${sanitizeInlineCode(err.httpStatus ?? 'N/A', { fallback: 'N/A' })}\`, attempts=\`${sanitizeInlineCode(err.attempts ?? 'N/A', { fallback: 'N/A' })}\`): ${sanitizeUntrustedText(err.message, { fallback: '' })}`,
      `  - URL: \`${sanitizeInlineCode(err.url, { fallback: '(无)' })}\``,
    );
  }
  lines.push(
    '',
    '### 建议排查',
    '1. 在本地执行 `make firmware-upstream-check` 交叉确认是否为海外节点差异还是官方接口改版；',
    '2. 检查下载的 Artifact `upstream-firmware-report` 中的 `endpointErrors` 与 `auxiliarySummary`；',
    '3. 若确认官方更改了返回信封或路径，同步更新 `firmware/tools/check_upstream_firmware.py`、`crates/mm3a-community` 与 `api/moondrop-community/`。',
  );

  return {
    kind: WATCH_KINDS.API_CONTRACT,
    title: '[Upstream Watch] MOONDROP API check failed',
    body: lines.join('\n'),
    digest,
  };
}

export function buildDesiredAlerts({ report, exitCode, errorKind = '', runUrl = '' }) {
  if (exitCode === 10) {
    const parts = normalizePartitions(report);
    const alerts = [];
    if (parts.passedNew.length > 0 || parts.replaced.length > 0) {
      alerts.push(buildFirmwareUpdateAlert(report, parts, runUrl));
    }
    if (parts.blockedNew.length > 0) {
      alerts.push(buildE10RejectedAlert(report, parts.blockedNew, runUrl));
    }
    return alerts;
  }
  if (exitCode === 2 && errorKind === 'schema_or_contract') {
    return [buildApiContractAlert(report, errorKind, runUrl)];
  }
  return [];
}

function buildRecoveryComment(kind, report, runUrl, exitCode = 0) {
  const checkedAt = report?.checkedAt ?? '';
  const baseline = report?.baselineVersion ?? '';
  const runSuffix = runUrl ? `\n\n工作流运行链接：[GitHub Actions Run](${runUrl})` : '';

  if (kind === WATCH_KINDS.API_CONTRACT) {
    return `### 上游巡检已恢复正常\n\n本次定时巡检返回退出码 \`${exitCode}\`（基线 \`v${baseline}\`，时间 \`${checkedAt}\`），核心端点响应与 Schema 校验均已通过，自动关闭本告警 Issue。${runSuffix}`;
  }
  if (kind === WATCH_KINDS.E10_REJECTED) {
    return `### 基线已对齐，自动收尾\n\n本次巡检未再检测到未收录的 E-10 拦截条目（基线 \`v${baseline}\`，时间 \`${checkedAt}\`），自动关闭本告警 Issue。${runSuffix}`;
  }
  return `### 基线已对齐，自动收尾\n\n本次巡检确认目录已无未收录的新版本或原地替换（基线 \`v${baseline}\`，时间 \`${checkedAt}\`），自动关闭本告警 Issue。${runSuffix}`;
}

function sortIssuesNewestFirst(issues) {
  return [...issues].sort((a, b) => (b.number ?? 0) - (a.number ?? 0));
}

export function planIssueSyncActions({
  exitCode,
  errorKind = '',
  report,
  issues = [],
  commentsByIssueNumber = {},
  runUrl = '',
}) {
  const relevantIssues = issues.filter((issue) => !issue?.pull_request);
  const actions = [];

  if (exitCode === 0) {
    const parts = normalizePartitions(report);
    for (const issue of sortIssuesNewestFirst(relevantIssues)) {
      if (issue.state !== 'open') continue;
      const kind = extractWatchKind(issue.body);
      if (
        kind === WATCH_KINDS.API_CONTRACT ||
        (kind === WATCH_KINDS.FIRMWARE_UPDATE &&
          parts.passedNew.length === 0 &&
          parts.replaced.length === 0) ||
        (kind === WATCH_KINDS.E10_REJECTED && parts.blockedNew.length === 0)
      ) {
        actions.push({
          action: 'close',
          issueNumber: issue.number,
          kind,
          reason: 'recovered',
          commentBody: buildRecoveryComment(kind, report, runUrl),
        });
      }
    }
    return actions;
  }

  const desiredAlerts = buildDesiredAlerts({ report, exitCode, errorKind, runUrl });
  for (const alert of desiredAlerts) {
    const matched = sortIssuesNewestFirst(
      relevantIssues.filter((issue) => extractWatchKind(issue.body) === alert.kind),
    );
    const openIssue = matched.find((issue) => issue.state === 'open');

    if (openIssue) {
      const comments = commentsByIssueNumber[openIssue.number] ?? [];
      const currentDigest = getCurrentIssueDigest(openIssue, comments);
      const titleChanged = openIssue.title !== alert.title;
      const digestChanged = currentDigest !== alert.digest;

      if (!titleChanged && !digestChanged) {
        actions.push({
          action: 'skip',
          issueNumber: openIssue.number,
          kind: alert.kind,
          digest: alert.digest,
          reason: 'open_digest_unchanged',
        });
        continue;
      }

      actions.push({
        action: 'update',
        issueNumber: openIssue.number,
        kind: alert.kind,
        title: alert.title,
        titleChanged,
        digest: alert.digest,
        commentBody: digestChanged
          ? `### 巡检摘要发生变更\n\n${alert.body}\n\n${digestMarker(alert.digest)}`
          : null,
      });
      continue;
    }

    const latestClosed = matched.find((issue) => issue.state === 'closed');
    if (latestClosed) {
      const comments = commentsByIssueNumber[latestClosed.number] ?? [];
      const closedDigest = getCurrentIssueDigest(latestClosed, comments);
      if (closedDigest === alert.digest) {
        actions.push({
          action: 'skip',
          issueNumber: latestClosed.number,
          kind: alert.kind,
          digest: alert.digest,
          reason: 'closed_digest_matched',
        });
        continue;
      }
    }

    actions.push({
      action: 'create',
      kind: alert.kind,
      title: alert.title,
      digest: alert.digest,
      body: `${alert.body}\n\n${kindMarker(alert.kind)}\n${digestMarker(alert.digest)}`,
    });
  }

  // exitCode === 10 表示上游 API 契约本身已恢复正常；关闭已恢复的 api-contract 及已清空的分区告警。
  if (exitCode === 10) {
    const desiredKinds = new Set(desiredAlerts.map((a) => a.kind));
    const knownKinds = new Set(Object.values(WATCH_KINDS));
    for (const issue of sortIssuesNewestFirst(relevantIssues)) {
      if (issue.state !== 'open') continue;
      const kind = extractWatchKind(issue.body);
      if (kind && knownKinds.has(kind) && !desiredKinds.has(kind)) {
        actions.push({
          action: 'close',
          issueNumber: issue.number,
          kind,
          reason: 'recovered',
          commentBody: buildRecoveryComment(kind, report, runUrl, exitCode),
        });
      }
    }
  }

  return actions;
}

export async function syncUpstreamWatchIssues({
  github,
  context,
  core,
  report,
  exitCode,
  errorKind = '',
  labelName = WATCH_LABEL,
}) {
  const { owner, repo } = context.repo;
  const runUrl =
    context.serverUrl && context.runId
      ? `${context.serverUrl}/${owner}/${repo}/actions/runs/${context.runId}`
      : '';

  // 非退出码 0/10 及非 schema_or_contract 的瞬态错误不改动任何 Issue。
  if (
    exitCode !== 0 &&
    exitCode !== 10 &&
    !(exitCode === 2 && errorKind === 'schema_or_contract')
  ) {
    core.info(`No issue sync needed for exitCode=${exitCode}, errorKind=${errorKind || 'none'}.`);
    return [];
  }

  if (exitCode !== 0) {
    try {
      await github.rest.issues.createLabel({
        owner,
        repo,
        name: labelName,
        color: '0e8a16',
        description: 'Automated MOONDROP MM3A official firmware & API watch alerts',
      });
    } catch (err) {
      if (err?.status !== 422) {
        throw err;
      }
    }
  }

  const allIssues = await github.paginate(github.rest.issues.listForRepo, {
    owner,
    repo,
    state: 'all',
    labels: labelName,
    per_page: 100,
  });

  const relevantKinds = new Set(Object.values(WATCH_KINDS));
  const commentsByIssueNumber = {};
  if (exitCode !== 0) {
    const desiredKinds = new Set(
      buildDesiredAlerts({ report, exitCode, errorKind, runUrl }).map((a) => a.kind),
    );
    const seenKindState = new Set();
    for (const issue of sortIssuesNewestFirst(allIssues)) {
      if (issue?.pull_request) continue;
      const kind = extractWatchKind(issue.body);
      if (!kind || !relevantKinds.has(kind) || !desiredKinds.has(kind)) continue;
      const bucket = `${kind}:${issue.state}`;
      if (seenKindState.has(bucket)) continue;
      seenKindState.add(bucket);
      if ((issue.comments ?? 0) > 0 || issue.comments === undefined) {
        commentsByIssueNumber[issue.number] = await github.paginate(
          github.rest.issues.listComments,
          {
            owner,
            repo,
            issue_number: issue.number,
            per_page: 100,
          },
        );
      }
    }
  }

  const actions = planIssueSyncActions({
    exitCode,
    errorKind,
    report,
    issues: allIssues,
    commentsByIssueNumber,
    runUrl,
  });

  for (const act of actions) {
    if (act.action === 'create') {
      const created = await github.rest.issues.create({
        owner,
        repo,
        title: act.title,
        labels: [labelName],
        body: act.body,
      });
      core.info(`Created issue #${created.data.number} [${act.kind}]: ${act.title}`);
    } else if (act.action === 'update') {
      if (act.titleChanged) {
        await github.rest.issues.update({
          owner,
          repo,
          issue_number: act.issueNumber,
          title: act.title,
        });
      }
      if (act.commentBody) {
        await github.rest.issues.createComment({
          owner,
          repo,
          issue_number: act.issueNumber,
          body: act.commentBody,
        });
      }
      core.info(
        `Updated issue #${act.issueNumber} [${act.kind}] (titleChanged=${act.titleChanged}, commented=${Boolean(act.commentBody)}).`,
      );
    } else if (act.action === 'close') {
      await github.rest.issues.createComment({
        owner,
        repo,
        issue_number: act.issueNumber,
        body: act.commentBody,
      });
      await github.rest.issues.update({
        owner,
        repo,
        issue_number: act.issueNumber,
        state: 'closed',
      });
      core.info(`Closed recovered issue #${act.issueNumber} [${act.kind}].`);
    } else {
      core.info(
        `Skipped issue #${act.issueNumber} [${act.kind}] (${act.reason}, digest=${act.digest}).`,
      );
    }
  }

  return actions;
}
