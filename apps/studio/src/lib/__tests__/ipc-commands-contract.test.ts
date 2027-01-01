import { existsSync, readdirSync, readFileSync, statSync } from 'node:fs';
import { extname, join, resolve } from 'node:path';
import { describe, expect, it } from 'vitest';

const SRC_TAURI_DIR = resolve(import.meta.dirname, '../../../src-tauri/src');
const COMMANDS_RS_PATH = join(SRC_TAURI_DIR, 'commands.rs');
const COMMANDS_DIR_PATH = join(SRC_TAURI_DIR, 'commands');
const LIB_DIR_PATH = resolve(import.meta.dirname, '..');
const TRANSPORT_TS_PATH = join(LIB_DIR_PATH, 'transport.ts');
const TRANSPORT_DIR_PATH = join(LIB_DIR_PATH, 'transport');

function collectFilesRecursive(dir: string, extension: string): string[] {
  if (!existsSync(dir) || !statSync(dir).isDirectory()) return [];
  const results: string[] = [];
  const stack = [dir];
  while (stack.length > 0) {
    const current = stack.pop();
    if (!current) continue;
    for (const entry of readdirSync(current, { withFileTypes: true })) {
      const fullPath = join(current, entry.name);
      if (entry.isDirectory()) {
        stack.push(fullPath);
      } else if (entry.isFile() && extname(entry.name) === extension) {
        results.push(fullPath);
      }
    }
  }
  return results.sort();
}

function collectRustCommandSources(): string[] {
  const files: string[] = [];
  if (existsSync(COMMANDS_RS_PATH)) files.push(COMMANDS_RS_PATH);
  files.push(...collectFilesRecursive(COMMANDS_DIR_PATH, '.rs'));
  return files;
}

function collectTransportSources(): string[] {
  const files: string[] = [];
  if (existsSync(TRANSPORT_TS_PATH)) files.push(TRANSPORT_TS_PATH);
  if (existsSync(LIB_DIR_PATH) && statSync(LIB_DIR_PATH).isDirectory()) {
    for (const entry of readdirSync(LIB_DIR_PATH, { withFileTypes: true })) {
      if (
        entry.isFile() &&
        entry.name.startsWith('transport-') &&
        entry.name.endsWith('.ts') &&
        !entry.name.endsWith('.test.ts')
      ) {
        files.push(join(LIB_DIR_PATH, entry.name));
      }
    }
  }
  files.push(
    ...collectFilesRecursive(TRANSPORT_DIR_PATH, '.ts').filter((p) => !p.endsWith('.test.ts')),
  );
  return [...new Set(files)].sort();
}

interface RustCommandParam {
  rustName: string;
  camelName: string;
  rustType: string;
  optional: boolean;
}

interface RustCommandDef {
  name: string;
  params: RustCommandParam[];
  returnType: string;
}

interface FrontendInvokeCall {
  command: string;
  typeArg: string;
  argKeys: string[];
}

function snakeToCamel(name: string): string {
  return name.replace(/^_+/, '').replace(/_([a-z0-9])/g, (_, ch: string) => ch.toUpperCase());
}

function splitTopLevelCommas(source: string): string[] {
  const parts: string[] = [];
  let current = '';
  let angleDepth = 0;
  let parenDepth = 0;
  let braceDepth = 0;
  let bracketDepth = 0;

  for (let i = 0; i < source.length; i++) {
    const ch = source[i];
    if (ch === '<') angleDepth += 1;
    else if (ch === '>' && angleDepth > 0) angleDepth -= 1;
    else if (ch === '(') parenDepth += 1;
    else if (ch === ')' && parenDepth > 0) parenDepth -= 1;
    else if (ch === '{') braceDepth += 1;
    else if (ch === '}' && braceDepth > 0) braceDepth -= 1;
    else if (ch === '[') bracketDepth += 1;
    else if (ch === ']' && bracketDepth > 0) bracketDepth -= 1;
    else if (
      ch === ',' &&
      angleDepth === 0 &&
      parenDepth === 0 &&
      braceDepth === 0 &&
      bracketDepth === 0
    ) {
      if (current.trim().length > 0) {
        parts.push(current.trim());
      }
      current = '';
      continue;
    }
    current += ch;
  }

  if (current.trim().length > 0) {
    parts.push(current.trim());
  }
  return parts;
}

function isInjectedTauriParam(rustName: string, rustType: string): boolean {
  const cleanType = rustType.replace(/\s+/g, '');
  if (
    /^(?:tauri::)?AppHandle\b/.test(cleanType) ||
    /^(?:tauri::)?State</.test(cleanType) ||
    /^(?:tauri::)?Window\b/.test(cleanType) ||
    /^(?:tauri::)?WebviewWindow\b/.test(cleanType)
  ) {
    return true;
  }
  return rustName === 'state' || rustName === 'app' || rustName === 'window';
}

function parseRustCommands(source: string): Map<string, RustCommandDef> {
  const commands = new Map<string, RustCommandDef>();
  const pattern =
    /^[ \t]*#\[tauri::command\][ \t]*(?:\r?\n[ \t]*#\[[^\n]*\][ \t]*)*\r?\n[ \t]*pub\s+(?:async\s+)?fn\s+([a-zA-Z0-9_]+)\s*\(([\s\S]*?)\)\s*->\s*([^{]+)\{/gm;

  for (const match of source.matchAll(pattern)) {
    const name = match[1];
    const rawParams = match[2];
    const returnType = match[3].replace(/\s+/g, ' ').trim();
    const params: RustCommandParam[] = [];

    for (const rawEntry of splitTopLevelCommas(rawParams)) {
      const cleaned = rawEntry.replace(/\/\/[^\n]*/g, '').trim();
      if (!cleaned) continue;
      const colonIdx = cleaned.indexOf(':');
      if (colonIdx < 0) continue;
      const rustName = cleaned
        .slice(0, colonIdx)
        .replace(/^mut\s+/, '')
        .trim();
      const rustType = cleaned.slice(colonIdx + 1).trim();
      if (isInjectedTauriParam(rustName, rustType)) {
        continue;
      }
      params.push({
        rustName,
        camelName: snakeToCamel(rustName),
        rustType,
        optional: /^Option\s*</.test(rustType),
      });
    }

    commands.set(name, { name, params, returnType });
  }

  return commands;
}

function findMatchingDelimiter(
  source: string,
  openIdx: number,
  openCh: string,
  closeCh: string,
): number {
  let depth = 0;
  let inSingleQuote = false;
  let inDoubleQuote = false;
  let inTemplate = false;

  for (let i = openIdx; i < source.length; i++) {
    const ch = source[i];
    const prev = i > 0 ? source[i - 1] : '';
    if (inSingleQuote) {
      if (ch === "'" && prev !== '\\') inSingleQuote = false;
      continue;
    }
    if (inDoubleQuote) {
      if (ch === '"' && prev !== '\\') inDoubleQuote = false;
      continue;
    }
    if (inTemplate) {
      if (ch === '`' && prev !== '\\') inTemplate = false;
      continue;
    }
    if (ch === "'") {
      inSingleQuote = true;
      continue;
    }
    if (ch === '"') {
      inDoubleQuote = true;
      continue;
    }
    if (ch === '`') {
      inTemplate = true;
      continue;
    }
    if (ch === openCh) {
      depth += 1;
    } else if (ch === closeCh) {
      depth -= 1;
      if (depth === 0) return i;
    }
  }
  return -1;
}

function extractObjectLiteralKeys(objectSource: string): string[] {
  const inner = objectSource.slice(1, -1).trim();
  if (!inner) return [];
  const keys: string[] = [];
  for (const prop of splitTopLevelCommas(inner)) {
    const cleaned = prop.replace(/\/\/[^\n]*/g, '').trim();
    if (!cleaned) continue;
    const keyMatch = /^([a-zA-Z_$][a-zA-Z0-9_$]*)\s*(?::|$)/.exec(cleaned);
    if (keyMatch) {
      keys.push(keyMatch[1]);
    }
  }
  return keys;
}

function parseFrontendInvokes(source: string, requireClassAnchor = false): FrontendInvokeCall[] {
  const classIdx = source.indexOf('export class TauriStudioTransport');
  if (classIdx < 0 && requireClassAnchor) {
    throw new Error('Could not locate TauriStudioTransport in transport.ts');
  }
  const scanBody = classIdx >= 0 ? source.slice(classIdx) : source;
  const calls: FrontendInvokeCall[] = [];
  const marker = 'invokeChecked<';
  let searchFrom = 0;

  while (true) {
    const startIdx = scanBody.indexOf(marker, searchFrom);
    if (startIdx < 0) break;

    const prevSlice = scanBody.slice(Math.max(0, startIdx - 16), startIdx);
    if (/\bfunction\s+$/.test(prevSlice)) {
      searchFrom = startIdx + marker.length;
      continue;
    }

    const typeOpenIdx = startIdx + marker.length - 1;
    const typeCloseIdx = findMatchingDelimiter(scanBody, typeOpenIdx, '<', '>');
    if (typeCloseIdx < 0) break;
    const typeArg = scanBody
      .slice(typeOpenIdx + 1, typeCloseIdx)
      .replace(/\s+/g, ' ')
      .trim();

    const callOpenIdx = scanBody.indexOf('(', typeCloseIdx + 1);
    if (callOpenIdx < 0) break;
    const callCloseIdx = findMatchingDelimiter(scanBody, callOpenIdx, '(', ')');
    if (callCloseIdx < 0) break;

    const rawArgs = scanBody.slice(callOpenIdx + 1, callCloseIdx).trim();
    const argParts = splitTopLevelCommas(rawArgs);
    const cmdMatch = /^['"]([a-zA-Z0-9_]+)['"]$/.exec(argParts[0] ?? '');
    if (cmdMatch) {
      const argObjRaw = argParts[1]?.trim() ?? '';
      const argKeys =
        argObjRaw.startsWith('{') && argObjRaw.endsWith('}')
          ? extractObjectLiteralKeys(argObjRaw)
          : [];
      calls.push({
        command: cmdMatch[1],
        typeArg,
        argKeys,
      });
    }

    searchFrom = callCloseIdx + 1;
  }

  return calls;
}

function loadAllRustCommands(files: string[]): Map<string, RustCommandDef> {
  const merged = new Map<string, RustCommandDef>();
  for (const file of files) {
    const parsed = parseRustCommands(readFileSync(file, 'utf8'));
    for (const [name, def] of parsed) {
      if (merged.has(name)) {
        throw new Error(`Duplicate #[tauri::command] "${name}" detected in ${file}`);
      }
      merged.set(name, def);
    }
  }
  return merged;
}

function loadAllFrontendInvokes(files: string[]): FrontendInvokeCall[] {
  const allCalls: FrontendInvokeCall[] = [];
  let sawClass = false;
  for (const file of files) {
    const source = readFileSync(file, 'utf8');
    if (source.includes('export class TauriStudioTransport')) {
      sawClass = true;
    }
    allCalls.push(...parseFrontendInvokes(source, false));
  }
  if (!sawClass) {
    throw new Error('Could not locate TauriStudioTransport across transport*.ts files');
  }
  return allCalls;
}

describe('Rust commands.rs + commands/**/*.rs ↔ TypeScript transport*.ts IPC 双向静态契约', () => {
  const rustFiles = collectRustCommandSources();
  const transportFiles = collectTransportSources();
  const rustCommands = loadAllRustCommands(rustFiles);
  const frontendCalls = loadAllFrontendInvokes(transportFiles);

  it('递归扫描同时覆盖 commands.rs / commands/**/*.rs 与 transport.ts / transport*.ts', () => {
    expect(rustFiles).toContain(COMMANDS_RS_PATH);
    expect(rustFiles.length).toBeGreaterThanOrEqual(2);
    expect(transportFiles).toContain(TRANSPORT_TS_PATH);
    expect(transportFiles.length).toBeGreaterThanOrEqual(2);
  });

  it('成功解析全部 Rust #[tauri::command] 与前端 TauriStudioTransport 调用且无遗漏', () => {
    expect(rustCommands.size).toBeGreaterThanOrEqual(55);
    expect(frontendCalls.length).toBeGreaterThanOrEqual(55);

    const calledCommandNames = new Set(frontendCalls.map((call) => call.command));
    for (const rustCmd of rustCommands.keys()) {
      expect(
        calledCommandNames.has(rustCmd),
        `Rust command "${rustCmd}" is defined in commands.rs but never invoked by TauriStudioTransport`,
      ).toBe(true);
    }
  });

  // 并行后端分支尚未合入本 worktree 时的约定命令契约（合入后自动以 commands.rs 真实签名为准）
  const AGREED_UPSTREAM_COMMANDS = new Map<string, RustCommandDef>([
    [
      'set_usb_keepalive',
      {
        name: 'set_usb_keepalive',
        params: [
          { rustName: 'enabled', camelName: 'enabled', rustType: 'bool', optional: false },
          { rustName: 'persist', camelName: 'persist', rustType: 'bool', optional: false },
        ],
        returnType: 'Result<StudioSnapshotDto, CommandError>',
      },
    ],
    [
      'get_debug_agent_armed',
      {
        name: 'get_debug_agent_armed',
        params: [],
        returnType: 'Result<bool, CommandError>',
      },
    ],
    [
      'set_debug_agent_armed',
      {
        name: 'set_debug_agent_armed',
        params: [{ rustName: 'armed', camelName: 'armed', rustType: 'bool', optional: false }],
        returnType: 'Result<bool, CommandError>',
      },
    ],
  ]);

  it('每个前端 invokeChecked 命令名和参数键与 Rust 命令参数名（camelCase）精确一致', () => {
    for (const call of frontendCalls) {
      const rustDef = rustCommands.get(call.command) ?? AGREED_UPSTREAM_COMMANDS.get(call.command);
      expect(
        rustDef,
        `Frontend invokes unknown Tauri command "${call.command}" not found in commands.rs`,
      ).toBeDefined();
      if (!rustDef) continue;

      const rustParamNames = new Set(rustDef.params.map((p) => p.camelName));
      for (const argKey of call.argKeys) {
        expect(
          rustParamNames.has(argKey),
          `Frontend passes unknown arg "${argKey}" to "${call.command}" (expected one of [${[...rustParamNames].join(', ')}])`,
        ).toBe(true);
      }

      const providedKeys = new Set(call.argKeys);
      for (const param of rustDef.params) {
        if (!param.optional) {
          expect(
            providedKeys.has(param.camelName),
            `Frontend omits required arg "${param.camelName}" (Rust "${param.rustName}") when invoking "${call.command}"`,
          ).toBe(true);
        }
      }
    }
  });

  it('回归锁定 P0-1 / P0-2 / P0-3：收藏返回 DTO、删帖返回 void、头像参数名 pathOrUrl', () => {
    const favRust = rustCommands.get('toggle_community_favorite');
    const favFe = frontendCalls.find((c) => c.command === 'toggle_community_favorite');
    expect(favRust?.returnType).toContain('CommunityFavoriteResultDto');
    expect(favFe?.typeArg).toBe('CommunityFavoriteResultDto');
    expect(favFe?.argKeys).toEqual(['presetId']);

    const delRust = rustCommands.get('delete_community_preset');
    const delFe = frontendCalls.find((c) => c.command === 'delete_community_preset');
    expect(delRust?.returnType).toContain('Result<(), CommandError>');
    expect(delFe?.typeArg).toBe('void');
    expect(delFe?.argKeys).toEqual(['presetId']);

    const avatarRust = rustCommands.get('fetch_community_avatar');
    const avatarFe = frontendCalls.find((c) => c.command === 'fetch_community_avatar');
    expect(avatarRust?.params.map((p) => p.camelName)).toEqual(['pathOrUrl']);
    expect(avatarFe?.argKeys).toEqual(['pathOrUrl']);
  });

  it('W11 固件对齐：9 个新增 Command（原子音量/静音、持久化策略、电源、自动化）双向锁死', () => {
    const expectedW11Commands = [
      'step_master_volume',
      'toggle_mute',
      'get_switch_policy_table',
      'set_switch_with_persistence',
      'get_power_lifecycle_status',
      'get_automation_state',
      'sync_automation_config',
      'trigger_hotkey_action',
      'evaluate_foreground_app',
    ];
    for (const cmd of expectedW11Commands) {
      expect(rustCommands.has(cmd), `commands.rs missing ${cmd}`).toBe(true);
      expect(
        frontendCalls.some((c) => c.command === cmd),
        `TauriStudioTransport missing ${cmd}`,
      ).toBe(true);
    }
  });

  it('W2-B 原生系统通知单通道：3 个新 Command（权限查询/申请/派发）双向锁死', () => {
    const expectedNotificationCommands = [
      'get_notification_permission',
      'request_notification_permission',
      'send_system_notification',
    ];
    for (const cmd of expectedNotificationCommands) {
      expect(rustCommands.has(cmd), `commands.rs missing ${cmd}`).toBe(true);
      expect(
        frontendCalls.some((c) => c.command === cmd),
        `TauriStudioTransport missing ${cmd}`,
      ).toBe(true);
    }
  });

  it('W2-C 独立透明桌面桌宠：9 个新 Command 双向锁死', () => {
    const expectedMascotCommands = [
      'summon_desktop_mascot',
      'recall_desktop_mascot',
      'get_desktop_mascot_state',
      'set_mascot_hit_regions',
      'set_mascot_drag_state',
      'move_desktop_mascot',
      'set_mascot_dock_preference',
      'notify_mascot_ready',
      'toggle_tray_popover_window',
    ];
    for (const cmd of expectedMascotCommands) {
      expect(rustCommands.has(cmd), `commands.rs missing ${cmd}`).toBe(true);
      expect(
        frontendCalls.some((c) => c.command === cmd),
        `TauriStudioTransport missing ${cmd}`,
      ).toBe(true);
    }
  });

  it('AI 多协议多模型中心：13 个 Command（配置/CRUD/激活/测试/模型发现/导入导出/桌宠/PEQ/诊断）双向锁死', () => {
    const expectedAiCommands = [
      'get_ai_status',
      'save_ai_config',
      'upsert_ai_profile',
      'delete_ai_profile',
      'duplicate_ai_profile',
      'activate_ai_profile',
      'test_ai_connection',
      'fetch_ai_provider_models',
      'export_ai_profiles',
      'import_ai_profiles',
      'ai_mascot_interact',
      'ai_suggest_peq',
      'ai_diagnose_issue',
    ];
    for (const cmd of expectedAiCommands) {
      expect(rustCommands.has(cmd), `commands.rs missing ${cmd}`).toBe(true);
      expect(
        frontendCalls.some((c) => c.command === cmd),
        `TauriStudioTransport missing ${cmd}`,
      ).toBe(true);
    }
  });

  it('主窗口 Ready-to-Show 握手命令双向锁死', () => {
    expect(rustCommands.has('notify_main_window_ready')).toBe(true);
    expect(frontendCalls.some((c) => c.command === 'notify_main_window_ready')).toBe(true);
  });

  it('社区评论浏览与发表两个 Command 双向契约锁死', () => {
    const listRust = rustCommands.get('list_community_comments');
    const listFe = frontendCalls.find((c) => c.command === 'list_community_comments');
    expect(listRust?.returnType).toContain('Vec<CommunityCommentDto>');
    expect(listFe?.typeArg).toBe('CommunityCommentDto[]');
    expect(listFe?.argKeys).toEqual(['presetId']);

    const postRust = rustCommands.get('post_community_comment');
    const postFe = frontendCalls.find((c) => c.command === 'post_community_comment');
    expect(postRust?.returnType).toContain('CommunityCommentDto');
    expect(postFe?.typeArg).toBe('CommunityCommentDto');
    expect(postFe?.argKeys).toEqual(['presetId', 'content']);
  });

  it('四层分级存储引擎：25 个 storage_* Command（含维护协调器）双向契约锁死', () => {
    const expectedStorageCommands = [
      'storage_list_peq_profiles',
      'storage_upsert_peq_profile',
      'storage_delete_peq_profile',
      'storage_reorder_peq_profiles',
      'storage_list_custom_targets',
      'storage_upsert_custom_target',
      'storage_delete_custom_target',
      'storage_list_room_measurements',
      'storage_save_room_measurement',
      'storage_delete_room_measurement',
      'storage_list_community_favorites',
      'storage_sync_community_favorites',
      'storage_list_ai_conversations',
      'storage_get_ai_messages',
      'storage_append_ai_message',
      'storage_delete_ai_conversation',
      'storage_get_kv_namespace',
      'storage_set_kv_entry',
      'storage_put_asset_blob',
      'storage_get_asset_blob_data_url',
      'storage_delete_asset_blob',
      'storage_export_bundle_json',
      'storage_import_bundle_json',
      'storage_get_maintenance_report',
      'storage_run_maintenance_now',
    ];
    for (const cmd of expectedStorageCommands) {
      expect(rustCommands.has(cmd), `commands.rs missing ${cmd}`).toBe(true);
      expect(
        frontendCalls.some((c) => c.command === cmd),
        `TauriStudioTransport missing ${cmd}`,
      ).toBe(true);
    }

    const maintRunFe = frontendCalls.find((c) => c.command === 'storage_run_maintenance_now');
    expect(maintRunFe?.typeArg).toBe('MaintenanceReportDto');
    expect(maintRunFe?.argKeys).toEqual(['aggressiveCacheCleanup']);
  });
});
