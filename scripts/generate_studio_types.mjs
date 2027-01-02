#!/usr/bin/env node
/**
 * 零外部依赖 Rust DTO -> TypeScript 真 SSOT 代码生成器。
 *
 * 原理：
 * 1. 调用 `cargo run --quiet -p mm3a-studio --features dto-schema --example export_studio_dto_schema`
 *    获取确定性 JSON Schema（`Contract::Serialize` 用于输出/状态 DTO，`Contract::Deserialize` 用于请求 DTO）；
 * 2. 将 JSON Schema 2020-12 精确转译为 Biome 2.6 风格（singleQuote、indentWidth=2、lineWidth=100）的
 *    `apps/studio/src/lib/types.generated.ts`；
 * 3. 支持 `--check` 模式：在内存中重新生成并与磁盘文件逐字节比对，发现漂移输出清晰差异并以非零退出。
 */

import { spawnSync } from 'node:child_process';
import { readFileSync, writeFileSync } from 'node:fs';
import { dirname, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const SCRIPT_DIR = dirname(fileURLToPath(import.meta.url));
const REPO_ROOT = resolve(SCRIPT_DIR, '..');
const OUTPUT_PATH = resolve(REPO_ROOT, 'apps/studio/src/lib/types.generated.ts');

const HEADER_COMMENT =
  '// AUTO-GENERATED from Rust DTOs via schemars. DO NOT EDIT BY HAND. Run `make sync-dto`.';
const LINE_WIDTH = 100;
const IDENTIFIER_RE = /^[A-Za-z_$][A-Za-z0-9_$]*$/;

/**
 * 解析是否使用 `--all-features` 复用工作区编译缓存（避免与 `--features dto-schema` 特性哈希抖动）。
 * @param {string[]} [args]
 * @param {Record<string, string | undefined>} [env]
 */
export function resolveUseAllFeatures(args = process.argv.slice(2), env = process.env) {
  return args.includes('--all-features') || env.MM3A_CARGO_ALL_FEATURES === '1';
}

/**
 * 构造调用 Rust `export_studio_dto_schema` 的 `cargo` 参数列表。
 * @param {{ allFeatures?: boolean }} [options]
 */
export function buildCargoExporterArgs(options = {}) {
  const featureArgs = options.allFeatures ? ['--all-features'] : ['--features', 'dto-schema'];
  return [
    'run',
    '--quiet',
    '-p',
    'mm3a-studio',
    ...featureArgs,
    '--example',
    'export_studio_dto_schema',
  ];
}

/**
 * 执行 Rust `export_studio_dto_schema` 并解析其输出的 JSON Schema 包。
 * @param {{ allFeatures?: boolean }} [options]
 * @returns {{ schemaVersion: number; exports: Record<string, unknown>; $defs: Record<string, unknown> }}
 */
function runRustSchemaExporter(options = {}) {
  const result = spawnSync('cargo', buildCargoExporterArgs(options), {
    cwd: REPO_ROOT,
    encoding: 'utf8',
    maxBuffer: 32 * 1024 * 1024,
    stdio: ['ignore', 'pipe', 'pipe'],
  });

  if (result.error) {
    throw new Error(`启动 cargo 导出器失败: ${result.error.message}`);
  }
  if (result.status !== 0) {
    const stderr = (result.stderr || '').trim();
    throw new Error(`Rust DTO Schema 导出器退出码 ${result.status}${stderr ? `:\n${stderr}` : ''}`);
  }

  try {
    return JSON.parse(result.stdout);
  } catch (err) {
    throw new Error(
      `解析 Rust DTO Schema JSON 失败: ${err instanceof Error ? err.message : String(err)}`,
    );
  }
}

/**
 * 将字符串字面量转义为单引号 TS 字面量。
 * @param {string} value
 */
function quoteSingle(value) {
  const escaped = value
    .replaceAll('\\', '\\\\')
    .replaceAll("'", "\\'")
    .replaceAll('\n', '\\n')
    .replaceAll('\r', '\\r')
    .replaceAll('\t', '\\t');
  return `'${escaped}'`;
}

/**
 * 格式化对象属性名（合法标识符免引号）。
 * @param {string} key
 */
function formatPropKey(key) {
  return IDENTIFIER_RE.test(key) ? key : quoteSingle(key);
}

/**
 * 格式化常量字面量。
 * @param {unknown} val
 */
function formatLiteral(val) {
  if (val === null) return 'null';
  if (typeof val === 'string') return quoteSingle(val);
  if (typeof val === 'number' || typeof val === 'boolean') return String(val);
  throw new Error(`不支持的 JSON Schema 字面量值: ${JSON.stringify(val)}`);
}

/**
 * 判断复合类型放入数组后缀 `T[]` 时是否需要括号。
 * @param {string} tsType
 */
function needsParensForArray(tsType) {
  return tsType.includes(' | ') || tsType.includes(' & ') || tsType.includes('\n');
}

/**
 * 构造 `$defs` 到规范 TS 导出名的映射表。
 * @param {Record<string, unknown>} exportsMap
 */
function buildDefNameMap(exportsMap) {
  /** @type {Map<string, string>} */
  const defToTsName = new Map();
  for (const tsName of Object.keys(exportsMap).sort()) {
    const entry = exportsMap[tsName];
    if (
      entry &&
      typeof entry === 'object' &&
      '$ref' in entry &&
      typeof entry.$ref === 'string' &&
      entry.$ref.startsWith('#/$defs/')
    ) {
      const defName = entry.$ref.slice('#/$defs/'.length);
      if (!defToTsName.has(defName)) {
        defToTsName.set(defName, tsName);
      }
    }
  }
  return defToTsName;
}

/**
 * 将 JSON Schema 节点渲染为 TypeScript 类型表达式。
 * @param {unknown} schema
 * @param {{ defs: Record<string, unknown>; defToTsName: Map<string, string>; indent: number }} ctx
 * @returns {string}
 */
export function renderType(schema, ctx) {
  if (schema === true) return 'unknown';
  if (schema === false) return 'never';
  if (!schema || typeof schema !== 'object') return 'unknown';

  const node = /** @type {Record<string, unknown>} */ (schema);

  if (typeof node.$ref === 'string' && node.$ref.startsWith('#/$defs/')) {
    const defName = node.$ref.slice('#/$defs/'.length);
    const mapped = ctx.defToTsName.get(defName);
    if (mapped) return mapped;
    const visiting = ctx.visiting ?? new Set();
    if (visiting.has(defName)) {
      return 'unknown';
    }
    const targetDef = ctx.defs[defName];
    if (targetDef !== undefined) {
      const nextVisiting = new Set(visiting);
      nextVisiting.add(defName);
      return renderType(targetDef, { ...ctx, visiting: nextVisiting });
    }
    throw new Error(`未找到 $ref 目标定义: ${node.$ref}`);
  }

  if ('const' in node) {
    return formatLiteral(node.const);
  }

  if (Array.isArray(node.enum)) {
    return node.enum.map(formatLiteral).join(' | ');
  }

  const hasSiblingProps =
    node.properties &&
    typeof node.properties === 'object' &&
    Object.keys(/** @type {Record<string, unknown>} */ (node.properties)).length > 0;
  const wrapIntersect = (baseExpr) => {
    if (!hasSiblingProps) return baseExpr;
    const objExpr = renderInlineObject(node, ctx);
    const rhs = baseExpr.includes(' | ') ? `(${baseExpr})` : baseExpr;
    return `${objExpr} & ${rhs}`;
  };

  if (Array.isArray(node.oneOf)) {
    return wrapIntersect(renderUnion(node.oneOf, ctx));
  }

  if (Array.isArray(node.anyOf)) {
    return wrapIntersect(renderUnion(node.anyOf, ctx));
  }

  if (Array.isArray(node.allOf)) {
    return wrapIntersect(node.allOf.map((item) => renderType(item, ctx)).join(' & '));
  }

  if (Array.isArray(node.type)) {
    const types = /** @type {string[]} */ (node.type);
    const hasNull = types.includes('null');
    const nonNull = types.filter((t) => t !== 'null');
    const rendered = nonNull.map((t) => renderTypedNode({ ...node, type: t }, ctx));
    if (hasNull) rendered.push('null');
    return deduplicateUnionParts(rendered).join(' | ');
  }

  if (typeof node.type === 'string') {
    return renderTypedNode(node, ctx);
  }

  if (node.properties && typeof node.properties === 'object') {
    return renderInlineObject(node, ctx);
  }

  // `serde_json::Value` 且带 `default: {}`（如 `irSummary` / `remoteMeta`）归口为 Record<string, unknown>
  if (
    'default' in node &&
    node.default !== null &&
    typeof node.default === 'object' &&
    !Array.isArray(node.default)
  ) {
    return 'Record<string, unknown>';
  }

  return 'unknown';
}

/**
 * 渲染已确定单一 `type` 的 Schema 节点。
 * @param {Record<string, unknown>} node
 * @param {{ defs: Record<string, unknown>; defToTsName: Map<string, string>; indent: number }} ctx
 */
function renderTypedNode(node, ctx) {
  switch (node.type) {
    case 'string':
      return 'string';
    case 'integer':
    case 'number':
      return 'number';
    case 'boolean':
      return 'boolean';
    case 'null':
      return 'null';
    case 'array': {
      if (Array.isArray(node.prefixItems)) {
        const tupleParts = node.prefixItems.map((item) => renderType(item, ctx));
        if (node.items !== undefined && node.items !== false) {
          const restType = renderType(node.items, ctx);
          const restArray = needsParensForArray(restType) ? `(${restType})[]` : `${restType}[]`;
          tupleParts.push(`...${restArray}`);
        }
        return `[${tupleParts.join(', ')}]`;
      }
      const itemType = node.items !== undefined ? renderType(node.items, ctx) : 'unknown';
      return needsParensForArray(itemType) ? `(${itemType})[]` : `${itemType}[]`;
    }
    case 'object': {
      if (node.properties && typeof node.properties === 'object') {
        const objType = renderInlineObject(node, ctx);
        if (node.additionalProperties !== undefined && node.additionalProperties !== false) {
          const valType =
            node.additionalProperties === true
              ? 'unknown'
              : renderType(node.additionalProperties, ctx);
          return `${objType} & Record<string, ${valType}>`;
        }
        return objType;
      }
      if (node.additionalProperties !== undefined && node.additionalProperties !== false) {
        const valType =
          node.additionalProperties === true
            ? 'unknown'
            : renderType(node.additionalProperties, ctx);
        return `Record<string, ${valType}>`;
      }
      return 'Record<string, unknown>';
    }
    default:
      return 'unknown';
  }
}

/**
 * 渲染 `oneOf` / `anyOf` 联合类型（将 `null` 排至末尾并去重）。
 * @param {unknown[]} branches
 * @param {{ defs: Record<string, unknown>; defToTsName: Map<string, string>; indent: number }} ctx
 */
function renderUnion(branches, ctx) {
  const parts = branches.map((branch) => renderType(branch, ctx));
  return deduplicateUnionParts(parts).join(' | ');
}

/**
 * 去重并把 `null` 放到联合末尾，符合 TS 惯用风格。
 * @param {string[]} parts
 */
function deduplicateUnionParts(parts) {
  const seen = new Set();
  const nonNull = [];
  let hasNull = false;
  for (const part of parts) {
    if (part === 'null') {
      hasNull = true;
      continue;
    }
    if (!seen.has(part)) {
      seen.add(part);
      nonNull.push(part);
    }
  }
  if (hasNull) nonNull.push('null');
  return nonNull;
}

/**
 * 渲染内联对象字面量类型（用于联合分支或嵌套匿名对象）。
 * @param {Record<string, unknown>} node
 * @param {{ defs: Record<string, unknown>; defToTsName: Map<string, string>; indent: number }} ctx
 */
function renderInlineObject(node, ctx) {
  const props = /** @type {Record<string, unknown>} */ (node.properties || {});
  const propNames = Object.keys(props).sort();
  if (propNames.length === 0) {
    return 'Record<string, never>';
  }
  const required = new Set(Array.isArray(node.required) ? node.required : []);
  const pad = ' '.repeat(ctx.indent);
  const innerPad = ' '.repeat(ctx.indent + 2);
  const propCtx = { ...ctx, indent: ctx.indent + 2 };

  const entries = propNames.map((name) => {
    const opt = required.has(name) ? '' : '?';
    const typeStr = renderType(props[name], propCtx);
    return `${formatPropKey(name)}${opt}: ${typeStr}`;
  });

  const singleLine = `{ ${entries.join('; ')} }`;
  if (!singleLine.includes('\n') && ctx.indent + singleLine.length <= LINE_WIDTH) {
    return singleLine;
  }

  const lines = entries.map((entry) => `${innerPad}${entry};`);
  return `{\n${lines.join('\n')}\n${pad}}`;
}

/**
 * 格式化顶层 `export interface` 声明。
 * @param {string} tsName
 * @param {Record<string, unknown>} node
 * @param {{ defs: Record<string, unknown>; defToTsName: Map<string, string> }} baseCtx
 */
function renderTopLevelInterface(tsName, node, baseCtx) {
  const props = /** @type {Record<string, unknown>} */ (node.properties || {});
  const propNames = Object.keys(props).sort();
  const required = new Set(Array.isArray(node.required) ? node.required : []);
  const propCtx = { ...baseCtx, indent: 2 };

  const lines = [`export interface ${tsName} {`];
  for (const name of propNames) {
    const opt = required.has(name) ? '' : '?';
    const typeStr = renderType(props[name], propCtx);
    const singleLine = `  ${formatPropKey(name)}${opt}: ${typeStr};`;
    if (!typeStr.includes('\n') && singleLine.length <= LINE_WIDTH) {
      lines.push(singleLine);
    } else if (!typeStr.includes('\n') && typeStr.includes(' | ')) {
      const parts = typeStr.split(' | ');
      const header = `  ${formatPropKey(name)}${opt}:`;
      const wrapped = `    ${parts.join(' | ')};`;
      if (wrapped.length <= LINE_WIDTH) {
        lines.push(header);
        lines.push(wrapped);
      } else {
        lines.push(header);
        for (let i = 0; i < parts.length; i += 1) {
          const suffix = i === parts.length - 1 ? ';' : '';
          lines.push(`    | ${parts[i]}${suffix}`);
        }
      }
    } else {
      lines.push(singleLine);
    }
  }
  lines.push('}');
  return lines.join('\n');
}

/**
 * 格式化顶层 `export type` 声明（对齐 Biome 2.6 `lineWidth: 100` 断行规则）。
 * @param {string} tsName
 * @param {Record<string, unknown>} node
 * @param {{ defs: Record<string, unknown>; defToTsName: Map<string, string> }} baseCtx
 */
function renderTopLevelTypeAlias(tsName, node, baseCtx) {
  // 专精处理带 tag 的判别联合（如 `SwitchActionPayload`）
  if (Array.isArray(node.oneOf) || Array.isArray(node.anyOf)) {
    const branches = /** @type {unknown[]} */ (node.oneOf || node.anyOf);
    const branchCtx = { ...baseCtx, indent: 4 };
    const renderedBranches = deduplicateUnionParts(
      branches.map((branch) => {
        if (branch && typeof branch === 'object' && 'properties' in branch) {
          return renderDiscriminatedBranch(
            /** @type {Record<string, unknown>} */ (branch),
            branchCtx,
          );
        }
        return renderType(branch, branchCtx);
      }),
    );

    const flat = `export type ${tsName} = ${renderedBranches.join(' | ')};`;
    if (!flat.includes('\n') && flat.length <= LINE_WIDTH) {
      return flat;
    }

    // 与 Biome 2.6 对齐：纯单行联合项（如带文档注释的 Rust unit enum `oneOf`）若缩进 2 空格可放进一行，则单行折行
    const nextLine = `  ${renderedBranches.join(' | ')};`;
    if (!nextLine.includes('\n') && nextLine.length <= LINE_WIDTH) {
      return `export type ${tsName} =\n${nextLine}`;
    }

    const lines = [`export type ${tsName} =`];
    const flatParts = renderedBranches.flatMap((b) =>
      !b.includes('\n') && !b.startsWith('{') && b.includes(' | ') ? b.split(' | ') : [b],
    );
    for (let i = 0; i < flatParts.length; i += 1) {
      const suffix = i === flatParts.length - 1 ? ';' : '';
      lines.push(`  | ${flatParts[i]}${suffix}`);
    }
    return lines.join('\n');
  }

  // 字符串/常量枚举联合
  if (Array.isArray(node.enum)) {
    const items = node.enum.map(formatLiteral);
    const singleLine = `export type ${tsName} = ${items.join(' | ')};`;
    if (singleLine.length <= LINE_WIDTH) {
      return singleLine;
    }
    const nextLine = `  ${items.join(' | ')};`;
    if (nextLine.length <= LINE_WIDTH) {
      return `export type ${tsName} =\n${nextLine}`;
    }
    const lines = [`export type ${tsName} =`];
    for (let i = 0; i < items.length; i += 1) {
      const suffix = i === items.length - 1 ? ';' : '';
      lines.push(`  | ${items[i]}${suffix}`);
    }
    return lines.join('\n');
  }

  const rendered = renderType(node, { ...baseCtx, indent: 0 });
  return `export type ${tsName} = ${rendered};`;
}

/**
 * 渲染判别联合分支对象（单行不超 94 字符则紧凑单行，否则多行展开以对齐 Biome）。
 * @param {Record<string, unknown>} branch
 * @param {{ defs: Record<string, unknown>; defToTsName: Map<string, string>; indent: number }} ctx
 */
function renderDiscriminatedBranch(branch, ctx) {
  const props = /** @type {Record<string, unknown>} */ (branch.properties || {});
  const propNames = Object.keys(props).sort((a, b) => {
    // 判别键（带 const 的 tag 字段如 switchId）置顶，提升可读性且保持确定性
    const aIsConst =
      props[a] && typeof props[a] === 'object' && 'const' in /** @type {object} */ (props[a]);
    const bIsConst =
      props[b] && typeof props[b] === 'object' && 'const' in /** @type {object} */ (props[b]);
    if (aIsConst !== bIsConst) return aIsConst ? -1 : 1;
    return a.localeCompare(b);
  });
  const required = new Set(Array.isArray(branch.required) ? branch.required : []);
  const propCtx = { ...ctx, indent: ctx.indent + 2 };

  const entries = propNames.map((name) => {
    const opt = required.has(name) ? '' : '?';
    const typeStr = renderType(props[name], propCtx);
    return `${formatPropKey(name)}${opt}: ${typeStr}`;
  });

  const singleLine = `{ ${entries.join('; ')} }`;
  // `  | ` 占 4 字符，末尾分号占 1 字符
  if (!singleLine.includes('\n') && 4 + singleLine.length + 1 <= LINE_WIDTH) {
    return singleLine;
  }

  const innerPad = ' '.repeat(ctx.indent + 2);
  const closePad = ' '.repeat(ctx.indent);
  const lines = entries.map((entry) => `${innerPad}${entry};`);
  return `{\n${lines.join('\n')}\n${closePad}}`;
}

/**
 * 将整个 JSON Schema 包生成最终 TypeScript 源文本。
 * @param {{ schemaVersion: number; exports: Record<string, unknown>; $defs: Record<string, unknown> }} bundle
 */
export function generateTypeScript(bundle) {
  const defs = /** @type {Record<string, unknown>} */ (bundle.$defs || {});
  const exportsMap = /** @type {Record<string, unknown>} */ (bundle.exports || {});
  const defToTsName = buildDefNameMap(exportsMap);
  const baseCtx = { defs, defToTsName };

  const exportNames = Object.keys(exportsMap).sort();
  const blocks = [HEADER_COMMENT];

  for (const tsName of exportNames) {
    const entry = exportsMap[tsName];
    if (
      entry &&
      typeof entry === 'object' &&
      '$ref' in entry &&
      typeof entry.$ref === 'string' &&
      entry.$ref.startsWith('#/$defs/')
    ) {
      const defName = entry.$ref.slice('#/$defs/'.length);
      const canonical = defToTsName.get(defName);
      if (canonical && canonical !== tsName) {
        blocks.push(`export type ${tsName} = ${canonical};`);
        continue;
      }
      const def = defs[defName];
      if (!def || typeof def !== 'object') {
        throw new Error(`导出项 ${tsName} 引用的定义 ${defName} 不存在`);
      }
      const defNode = /** @type {Record<string, unknown>} */ (def);
      const hasOpenAdditionalProps =
        defNode.additionalProperties !== undefined && defNode.additionalProperties !== false;
      if (
        defNode.type === 'object' &&
        defNode.properties &&
        typeof defNode.properties === 'object' &&
        !Array.isArray(defNode.oneOf) &&
        !Array.isArray(defNode.anyOf) &&
        !Array.isArray(defNode.allOf) &&
        !hasOpenAdditionalProps
      ) {
        blocks.push(renderTopLevelInterface(tsName, defNode, baseCtx));
      } else {
        blocks.push(renderTopLevelTypeAlias(tsName, defNode, baseCtx));
      }
    } else if (entry && typeof entry === 'object') {
      blocks.push(
        renderTopLevelTypeAlias(tsName, /** @type {Record<string, unknown>} */ (entry), baseCtx),
      );
    } else {
      blocks.push(`export type ${tsName} = ${renderType(entry, { ...baseCtx, indent: 0 })};`);
    }
  }

  return {
    content: `${blocks.join('\n\n')}\n`,
    exportCount: exportNames.length,
  };
}

/**
 * 在 `--check` 失败时输出简洁清晰的首处漂移定位。
 * @param {string} expected
 * @param {string} actual
 */
export function formatFirstDiff(expected, actual) {
  const expLines = expected.split('\n');
  const actLines = actual.split('\n');
  const maxLen = Math.max(expLines.length, actLines.length);
  for (let i = 0; i < maxLen; i += 1) {
    if (expLines[i] !== actLines[i]) {
      const lineNo = i + 1;
      const start = Math.max(0, i - 2);
      const end = Math.min(maxLen, i + 4);
      const preview = [];
      for (let j = start; j < end; j += 1) {
        const marker = j === i ? '>' : ' ';
        preview.push(`${marker} L${j + 1} expected: ${expLines[j] ?? '<EOF>'}`);
        if (j === i) {
          preview.push(`  L${j + 1} actual:   ${actLines[j] ?? '<EOF>'}`);
        }
      }
      return `First mismatch at line ${lineNo} (expected ${expLines.length} lines, actual ${actLines.length} lines):\n${preview.join('\n')}`;
    }
  }
  return 'Byte mismatch detected.';
}

function main() {
  const args = process.argv.slice(2);
  const checkOnly = args.includes('--check');
  const allFeatures = resolveUseAllFeatures(args, process.env);
  const unknownArgs = args.filter((arg) => arg !== '--check' && arg !== '--all-features');
  if (unknownArgs.length > 0) {
    console.error(`Unknown arguments: ${unknownArgs.join(', ')}`);
    console.error('Usage: node scripts/generate_studio_types.mjs [--check] [--all-features]');
    process.exit(2);
  }

  const bundle = runRustSchemaExporter({ allFeatures });
  const { content, exportCount } = generateTypeScript(bundle);

  if (checkOnly) {
    let existing;
    try {
      existing = readFileSync(OUTPUT_PATH, 'utf8');
    } catch {
      console.error(`DTO schema drift: ${OUTPUT_PATH} does not exist. Run \`make sync-dto\`.`);
      process.exit(1);
    }
    if (existing !== content) {
      console.error('DTO schema drift detected in apps/studio/src/lib/types.generated.ts!');
      console.error(formatFirstDiff(content, existing));
      console.error('Run `make sync-dto` to regenerate apps/studio/src/lib/types.generated.ts.');
      process.exit(1);
    }
    console.log(
      `OK: apps/studio/src/lib/types.generated.ts is in sync with Rust DTOs (${exportCount} exported types).`,
    );
    return;
  }

  writeFileSync(OUTPUT_PATH, content, 'utf8');
  console.log(
    `Generated apps/studio/src/lib/types.generated.ts (${exportCount} exported types, ${content.split('\n').length - 1} lines).`,
  );
}

const isEntrypoint =
  process.argv[1] && resolve(process.argv[1]) === resolve(fileURLToPath(import.meta.url));
if (isEntrypoint) {
  main();
}
