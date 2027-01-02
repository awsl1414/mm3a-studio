#!/usr/bin/env node
import assert from 'node:assert/strict';
import test from 'node:test';
import {
  buildCargoExporterArgs,
  generateTypeScript,
  renderType,
  resolveUseAllFeatures,
} from '../generate_studio_types.mjs';

test('renderType: JSON Schema 2020-12 prefixItems 渲染为 TS 元组', () => {
  const ctx = { defs: {}, defToTsName: new Map(), indent: 0 };

  assert.equal(
    renderType(
      {
        type: 'array',
        prefixItems: [{ type: 'string' }, { type: 'number' }],
        items: false,
      },
      ctx,
    ),
    '[string, number]',
  );

  assert.equal(
    renderType(
      {
        type: 'array',
        prefixItems: [{ type: 'string' }, { type: 'boolean' }],
      },
      ctx,
    ),
    '[string, boolean]',
  );

  assert.equal(
    renderType(
      {
        type: 'array',
        prefixItems: [{ type: 'string' }],
        items: { type: 'number' },
      },
      ctx,
    ),
    '[string, ...number[]]',
  );
});

test('renderType: 未导出的循环 $ref 不触发栈溢出并安全退化为 unknown', () => {
  const ctx = {
    defs: {
      RecursiveHelper: {
        type: 'object',
        properties: {
          next: { $ref: '#/$defs/RecursiveHelper' },
        },
        required: ['next'],
      },
    },
    defToTsName: new Map(),
    indent: 0,
  };

  const rendered = renderType({ $ref: '#/$defs/RecursiveHelper' }, ctx);
  assert.equal(rendered, '{ next: unknown }');
});

test('generateTypeScript: 处理 sibling properties 与 allOf / oneOf / additionalProperties (#[serde(flatten)])', () => {
  const bundle = {
    schemaVersion: 1,
    exports: {
      FlattenedMapDto: { $ref: '#/$defs/FlattenedMapDto' },
      FlattenedUnionDto: { $ref: '#/$defs/FlattenedUnionDto' },
      TupleDto: { $ref: '#/$defs/TupleDto' },
    },
    $defs: {
      FlattenedMapDto: {
        type: 'object',
        properties: {
          id: { type: 'string' },
        },
        required: ['id'],
        additionalProperties: { type: 'number' },
      },
      FlattenedUnionDto: {
        type: 'object',
        properties: {
          id: { type: 'string' },
        },
        required: ['id'],
        allOf: [
          {
            type: 'object',
            properties: { extra: { type: 'boolean' } },
            required: ['extra'],
          },
        ],
      },
      TupleDto: {
        type: 'array',
        prefixItems: [{ type: 'integer' }, { type: 'string' }],
        items: false,
      },
    },
  };

  const { content, exportCount } = generateTypeScript(bundle);
  assert.equal(exportCount, 3);
  assert.match(content, /export type FlattenedMapDto = \{ id: string \} & Record<string, number>;/);
  assert.match(content, /export type FlattenedUnionDto = \{ id: string \} & \{ extra: boolean \};/);
  assert.match(content, /export type TupleDto = \[number, string\];/);
});

test('buildCargoExporterArgs 与 resolveUseAllFeatures: 默认 dto-schema，按标志/环境变量切换 --all-features', () => {
  assert.equal(resolveUseAllFeatures(['--check'], {}), false);
  assert.equal(resolveUseAllFeatures(['--check', '--all-features'], {}), true);
  assert.equal(resolveUseAllFeatures(['--check'], { MM3A_CARGO_ALL_FEATURES: '1' }), true);
  assert.equal(resolveUseAllFeatures(['--check'], { MM3A_CARGO_ALL_FEATURES: '0' }), false);

  assert.deepEqual(buildCargoExporterArgs({ allFeatures: false }), [
    'run',
    '--quiet',
    '-p',
    'mm3a-studio',
    '--features',
    'dto-schema',
    '--example',
    'export_studio_dto_schema',
  ]);
  assert.deepEqual(buildCargoExporterArgs({ allFeatures: true }), [
    'run',
    '--quiet',
    '-p',
    'mm3a-studio',
    '--all-features',
    '--example',
    'export_studio_dto_schema',
  ]);
});
