#!/usr/bin/env node
/**
 * AI 混合视觉与体验评审引擎（MM3A Studio Agent-First QA Layer 3）
 *
 * 三层渐进式评审架构：
 * - Layer 1（零外部依赖物理像素检测）：纯 Node PNG 解码，检测透明桌宠四角 Alpha 防白框、
 *   WKWebView 乳白洗白块、崩溃纯色/白屏与对比度健康区间；永远可用，不依赖网络或 API 密钥。
 * - Layer 2（可选多模态 AI Vision Judge）：在配置 MM3A_AI_QA_API_KEY 时调用 OpenAI-compatible、
 *   Anthropic 或 Gemini 多模态接口，按声学工作台 Rubric 输出结构化评分与缺陷清单；未配置密钥时
 *   显式标记 skipped_no_api_key，绝不静默假装通过。
 * - Layer 3（Agent-Ready 审查包）：生成 agent-review-bundle.json 与 agent-review-prompt.md，
 *   让任何多模态 Coding Agent 直接用 read_file 复核关键截图并在一轮内闭环修复。
 */

import { existsSync, mkdirSync, readdirSync, readFileSync, writeFileSync } from 'node:fs';
import path from 'node:path';
import process from 'node:process';
import { fileURLToPath } from 'node:url';
import { deflateSync, inflateSync } from 'node:zlib';

const PNG_SIGNATURE = Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]);
const SUPPORTED_PROVIDERS = new Set(['auto', 'openai', 'anthropic', 'gemini', 'none']);
const DEFAULT_MODELS = {
  openai: 'gpt-4.1-mini',
  anthropic: 'claude-3-7-sonnet-latest',
  gemini: 'gemini-2.5-flash',
};
const DEFAULT_BASE_URLS = {
  openai: 'https://api.openai.com/v1',
  anthropic: 'https://api.anthropic.com/v1',
  gemini: 'https://generativelanguage.googleapis.com/v1beta',
};

// ---------------------------------------------------------------------------
// 纯 Node 零依赖 PNG 解码与编码（供物理检测与离线单元测试复用）
// ---------------------------------------------------------------------------

let crcTableCache = null;

function getCrc32Table() {
  if (crcTableCache) return crcTableCache;
  const table = new Uint32Array(256);
  for (let n = 0; n < 256; n += 1) {
    let c = n;
    for (let k = 0; k < 8; k += 1) {
      c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1;
    }
    table[n] = c >>> 0;
  }
  crcTableCache = table;
  return table;
}

function crc32(buffer) {
  const table = getCrc32Table();
  let crc = 0xffffffff;
  for (let i = 0; i < buffer.length; i += 1) {
    crc = table[(crc ^ buffer[i]) & 0xff] ^ (crc >>> 8);
  }
  return (crc ^ 0xffffffff) >>> 0;
}

function makePngChunk(type, data) {
  const typeBuf = Buffer.from(type, 'ascii');
  const lenBuf = Buffer.alloc(4);
  lenBuf.writeUInt32BE(data.length, 0);
  const crcInput = Buffer.concat([typeBuf, data]);
  const crcBuf = Buffer.alloc(4);
  crcBuf.writeUInt32BE(crc32(crcInput), 0);
  return Buffer.concat([lenBuf, typeBuf, data, crcBuf]);
}

/**
 * 将 8-bit RGBA 像素缓冲区编码为标准 PNG（无交错、Filter 0），供单元测试构造合成夹具。
 */
export function encodePngRgba(width, height, rgba) {
  if (!Number.isInteger(width) || !Number.isInteger(height) || width <= 0 || height <= 0) {
    throw new Error(`Invalid PNG dimensions: ${width}x${height}`);
  }
  const expectedLen = width * height * 4;
  if (rgba.length !== expectedLen) {
    throw new Error(`Expected ${expectedLen} RGBA bytes, got ${rgba.length}`);
  }

  const ihdr = Buffer.alloc(13);
  ihdr.writeUInt32BE(width, 0);
  ihdr.writeUInt32BE(height, 4);
  ihdr[8] = 8; // bitDepth
  ihdr[9] = 6; // colorType = RGBA
  ihdr[10] = 0; // compression
  ihdr[11] = 0; // filter
  ihdr[12] = 0; // interlace

  const stride = width * 4;
  const raw = Buffer.alloc((stride + 1) * height);
  for (let y = 0; y < height; y += 1) {
    const rowStart = y * (stride + 1);
    raw[rowStart] = 0;
    const srcStart = y * stride;
    Buffer.from(rgba.buffer, rgba.byteOffset + srcStart, stride).copy(raw, rowStart + 1);
  }

  const compressed = deflateSync(raw);
  return Buffer.concat([
    PNG_SIGNATURE,
    makePngChunk('IHDR', ihdr),
    makePngChunk('IDAT', compressed),
    makePngChunk('IEND', Buffer.alloc(0)),
  ]);
}

function paethPredictor(a, b, c) {
  const p = a + b - c;
  const pa = Math.abs(p - a);
  const pb = Math.abs(p - b);
  const pc = Math.abs(p - c);
  if (pa <= pb && pa <= pc) return a;
  if (pb <= pc) return b;
  return c;
}

function unfilterScanlines(inflated, width, height, bytesPerPixel) {
  const stride = width * bytesPerPixel;
  const expectedLen = (stride + 1) * height;
  if (inflated.length < expectedLen) {
    throw new Error(
      `PNG inflated payload truncated: expected at least ${expectedLen} bytes, got ${inflated.length}`,
    );
  }

  const out = Buffer.alloc(stride * height);
  for (let y = 0; y < height; y += 1) {
    const srcRow = y * (stride + 1);
    const dstRow = y * stride;
    const filterType = inflated[srcRow];

    for (let x = 0; x < stride; x += 1) {
      const rawByte = inflated[srcRow + 1 + x];
      const left = x >= bytesPerPixel ? out[dstRow + x - bytesPerPixel] : 0;
      const up = y > 0 ? out[dstRow - stride + x] : 0;
      const upLeft = y > 0 && x >= bytesPerPixel ? out[dstRow - stride + x - bytesPerPixel] : 0;

      let value = rawByte;
      if (filterType === 1) {
        value = (rawByte + left) & 0xff;
      } else if (filterType === 2) {
        value = (rawByte + up) & 0xff;
      } else if (filterType === 3) {
        value = (rawByte + ((left + up) >> 1)) & 0xff;
      } else if (filterType === 4) {
        value = (rawByte + paethPredictor(left, up, upLeft)) & 0xff;
      } else if (filterType !== 0) {
        throw new Error(`Unsupported PNG scanline filter type: ${filterType}`);
      }
      out[dstRow + x] = value;
    }
  }
  return out;
}

/**
 * 纯 Node PNG 解码器，支持非交错 8/16-bit 灰度、RGB、灰度+Alpha、RGBA 与调色板图像，
 * 统一输出 8-bit RGBA Uint8Array。
 */
export function decodePng(buffer) {
  const buf = Buffer.isBuffer(buffer) ? buffer : Buffer.from(buffer);
  if (buf.length < 33 || !buf.subarray(0, 8).equals(PNG_SIGNATURE)) {
    throw new Error('Invalid PNG signature');
  }

  let offset = 8;
  let width = 0;
  let height = 0;
  let bitDepth = 0;
  let colorType = 0;
  let interlace = 0;
  let palette = null;
  let trns = null;
  const idatChunks = [];

  while (offset + 12 <= buf.length) {
    const length = buf.readUInt32BE(offset);
    const type = buf.subarray(offset + 4, offset + 8).toString('ascii');
    const dataStart = offset + 8;
    const dataEnd = dataStart + length;
    if (dataEnd + 4 > buf.length) {
      throw new Error(`Truncated PNG chunk: ${type}`);
    }
    const data = buf.subarray(dataStart, dataEnd);

    if (type === 'IHDR') {
      if (length !== 13) throw new Error(`Invalid IHDR length: ${length}`);
      width = data.readUInt32BE(0);
      height = data.readUInt32BE(4);
      bitDepth = data[8];
      colorType = data[9];
      interlace = data[12];
    } else if (type === 'PLTE') {
      palette = data;
    } else if (type === 'tRNS') {
      trns = data;
    } else if (type === 'IDAT') {
      idatChunks.push(data);
    } else if (type === 'IEND') {
      break;
    }

    offset = dataEnd + 4;
  }

  if (width <= 0 || height <= 0) {
    throw new Error('PNG missing valid IHDR');
  }
  if (interlace !== 0) {
    throw new Error(`Interlaced PNG is not supported (interlace=${interlace})`);
  }
  if (bitDepth !== 8 && bitDepth !== 16) {
    throw new Error(`Unsupported PNG bit depth: ${bitDepth}`);
  }
  if (idatChunks.length === 0) {
    throw new Error('PNG missing IDAT data');
  }

  const channelMap = { 0: 1, 2: 3, 3: 1, 4: 2, 6: 4 };
  const channels = channelMap[colorType];
  if (!channels) {
    throw new Error(`Unsupported PNG color type: ${colorType}`);
  }
  if (colorType === 3 && bitDepth !== 8) {
    throw new Error(`Indexed PNG requires 8-bit depth, got ${bitDepth}`);
  }

  const bytesPerSample = bitDepth / 8;
  const bytesPerPixel = channels * bytesPerSample;
  const inflated = inflateSync(Buffer.concat(idatChunks));
  const raw = unfilterScanlines(inflated, width, height, bytesPerPixel);
  const rgba = new Uint8Array(width * height * 4);
  const hasAlpha = colorType === 4 || colorType === 6 || (colorType === 3 && trns !== null);

  for (let i = 0; i < width * height; i += 1) {
    const src = i * bytesPerPixel;
    const dst = i * 4;

    if (colorType === 6) {
      rgba[dst] = raw[src];
      rgba[dst + 1] = raw[src + bytesPerSample];
      rgba[dst + 2] = raw[src + 2 * bytesPerSample];
      rgba[dst + 3] = raw[src + 3 * bytesPerSample];
    } else if (colorType === 2) {
      rgba[dst] = raw[src];
      rgba[dst + 1] = raw[src + bytesPerSample];
      rgba[dst + 2] = raw[src + 2 * bytesPerSample];
      rgba[dst + 3] = 255;
    } else if (colorType === 4) {
      const g = raw[src];
      rgba[dst] = g;
      rgba[dst + 1] = g;
      rgba[dst + 2] = g;
      rgba[dst + 3] = raw[src + bytesPerSample];
    } else if (colorType === 0) {
      const g = raw[src];
      rgba[dst] = g;
      rgba[dst + 1] = g;
      rgba[dst + 2] = g;
      rgba[dst + 3] = 255;
    } else if (colorType === 3) {
      if (!palette) throw new Error('Indexed PNG missing PLTE chunk');
      const idx = raw[src];
      const pIdx = idx * 3;
      rgba[dst] = palette[pIdx] ?? 0;
      rgba[dst + 1] = palette[pIdx + 1] ?? 0;
      rgba[dst + 2] = palette[pIdx + 2] ?? 0;
      rgba[dst + 3] = trns && idx < trns.length ? trns[idx] : 255;
    }
  }

  return { width, height, bitDepth, colorType, hasAlpha, data: rgba };
}

function pixelLuma(r, g, b) {
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}

function pixelSaturation(r, g, b) {
  const max = Math.max(r, g, b);
  const min = Math.min(r, g, b);
  if (max === 0) return 0;
  return (max - min) / max;
}

function roundMetric(value, digits = 4) {
  const factor = 10 ** digits;
  return Math.round(value * factor) / factor;
}

// ---------------------------------------------------------------------------
// Layer 1：确定性图像物理检测
// ---------------------------------------------------------------------------

/**
 * 透明桌宠方框检测：
 * 1. 硬断言四角（及外边缘）Alpha 通道全透明（alpha === 0），彻底拦截白底/黑底方框回归；
 * 2. 硬断言中心角色舞台区存在足够比例的不透明像素（alpha > 200），排除全透明空白窗口。
 */
export function checkTransparentPetAlpha(png, options = {}) {
  const cornerPatchPx = Math.max(
    1,
    Math.min(options.cornerPatchPx ?? 6, Math.floor(Math.min(png.width, png.height) / 4)),
  );
  const maxAllowedCornerAlpha = options.maxAllowedCornerAlpha ?? 0;
  const centerOpaqueThreshold = options.centerOpaqueThreshold ?? 200;
  const minCenterOpaqueRatio = options.minCenterOpaqueRatio ?? 0.025;

  const corners = [
    { name: 'top-left', x0: 0, y0: 0 },
    { name: 'top-right', x0: png.width - cornerPatchPx, y0: 0 },
    { name: 'bottom-left', x0: 0, y0: png.height - cornerPatchPx },
    { name: 'bottom-right', x0: png.width - cornerPatchPx, y0: png.height - cornerPatchPx },
  ];

  const cornerMetrics = {};
  let maxCornerAlpha = 0;
  const opaqueCorners = [];

  for (const corner of corners) {
    let localMax = 0;
    let nonZeroCount = 0;
    const total = cornerPatchPx * cornerPatchPx;
    for (let dy = 0; dy < cornerPatchPx; dy += 1) {
      for (let dx = 0; dx < cornerPatchPx; dx += 1) {
        const idx = ((corner.y0 + dy) * png.width + (corner.x0 + dx)) * 4;
        const alpha = png.data[idx + 3];
        if (alpha > localMax) localMax = alpha;
        if (alpha > maxAllowedCornerAlpha) nonZeroCount += 1;
      }
    }
    cornerMetrics[corner.name] = {
      maxAlpha: localMax,
      nonZeroPixels: nonZeroCount,
      totalPixels: total,
    };
    if (localMax > maxCornerAlpha) maxCornerAlpha = localMax;
    if (localMax > maxAllowedCornerAlpha) opaqueCorners.push(corner.name);
  }

  // 外圈 1px 透明占比（允许极少量阴影边缘抗锯齿，但四角必须严格全透明）
  let perimeterPixels = 0;
  let perimeterTransparent = 0;
  for (let x = 0; x < png.width; x += 1) {
    for (const y of [0, png.height - 1]) {
      const a = png.data[(y * png.width + x) * 4 + 3];
      perimeterPixels += 1;
      if (a <= 4) perimeterTransparent += 1;
    }
  }
  for (let y = 1; y < png.height - 1; y += 1) {
    for (const x of [0, png.width - 1]) {
      const a = png.data[(y * png.width + x) * 4 + 3];
      perimeterPixels += 1;
      if (a <= 4) perimeterTransparent += 1;
    }
  }

  // 中心角色舞台区（水平 20%..80%，垂直 28%..96%）
  const cx0 = Math.floor(png.width * 0.2);
  const cx1 = Math.max(cx0 + 1, Math.ceil(png.width * 0.8));
  const cy0 = Math.floor(png.height * 0.28);
  const cy1 = Math.max(cy0 + 1, Math.ceil(png.height * 0.96));
  let centerPixels = 0;
  let centerOpaquePixels = 0;
  let centerMaxAlpha = 0;

  for (let y = cy0; y < cy1; y += 1) {
    for (let x = cx0; x < cx1; x += 1) {
      const a = png.data[(y * png.width + x) * 4 + 3];
      centerPixels += 1;
      if (a > centerMaxAlpha) centerMaxAlpha = a;
      if (a > centerOpaqueThreshold) centerOpaquePixels += 1;
    }
  }

  const centerOpaqueRatio = centerPixels > 0 ? centerOpaquePixels / centerPixels : 0;
  const perimeterTransparentRatio =
    perimeterPixels > 0 ? perimeterTransparent / perimeterPixels : 0;
  const issues = [];

  if (!png.hasAlpha) {
    issues.push({
      code: 'MASCOT_NO_ALPHA_CHANNEL',
      severity: 'critical',
      message: '桌宠截图缺少 Alpha 透明通道，疑似非透明窗口或被错误扁平化。',
    });
  }
  if (opaqueCorners.length > 0) {
    issues.push({
      code: 'MASCOT_OPAQUE_BOX_CORNERS',
      severity: 'critical',
      message: `桌宠窗口四角检测到不透明像素（${opaqueCorners.join(', ')}，maxAlpha=${maxCornerAlpha}），存在白底/黑底方框回归。`,
    });
  }
  if (centerOpaqueRatio < minCenterOpaqueRatio) {
    issues.push({
      code: 'MASCOT_EMPTY_CHARACTER_STAGE',
      severity: 'critical',
      message: `桌宠中心舞台不透明像素占比仅 ${(centerOpaqueRatio * 100).toFixed(2)}%（要求 >= ${(minCenterOpaqueRatio * 100).toFixed(1)}%），角色未渲染或异常空白。`,
    });
  }

  return {
    check: 'transparent_pet_alpha',
    passed: issues.length === 0,
    metrics: {
      width: png.width,
      height: png.height,
      hasAlpha: png.hasAlpha,
      cornerPatchPx,
      maxCornerAlpha,
      opaqueCorners,
      corners: cornerMetrics,
      perimeterTransparentRatio: roundMetric(perimeterTransparentRatio),
      centerOpaqueRatio: roundMetric(centerOpaqueRatio),
      centerMaxAlpha,
    },
    issues,
  };
}

/**
 * 窗口有效渲染检测：拦截纯黑、纯白或单色崩溃白屏，统计亮度动态范围与色彩健康区间。
 */
export function checkNonBlankRender(png, options = {}) {
  const minStdLuma = options.minStdLuma ?? 3.5;
  const minDynamicRange = options.minDynamicRange ?? 14;
  const maxDominantBucketRatio = options.maxDominantBucketRatio ?? 0.985;

  const totalPixels = png.width * png.height;
  const step = totalPixels > 250_000 ? 2 : 1;
  const lumaHist = new Uint32Array(256);
  const colorBuckets = new Map();

  let sampled = 0;
  let visiblePixels = 0;
  let sumLuma = 0;
  let sumLumaSq = 0;
  let sumSat = 0;
  let colorfulPixels = 0;

  for (let y = 0; y < png.height; y += step) {
    for (let x = 0; x < png.width; x += step) {
      const idx = (y * png.width + x) * 4;
      const r = png.data[idx];
      const g = png.data[idx + 1];
      const b = png.data[idx + 2];
      const a = png.data[idx + 3];
      sampled += 1;
      if (a < 16) continue;

      visiblePixels += 1;
      const luma = pixelLuma(r, g, b);
      const sat = pixelSaturation(r, g, b);
      lumaHist[Math.min(255, Math.max(0, Math.round(luma)))] += 1;
      sumLuma += luma;
      sumLumaSq += luma * luma;
      sumSat += sat;
      if (sat >= 0.15) colorfulPixels += 1;

      const bucketKey = ((r >> 4) << 8) | ((g >> 4) << 4) | (b >> 4);
      colorBuckets.set(bucketKey, (colorBuckets.get(bucketKey) ?? 0) + 1);
    }
  }

  const issues = [];
  if (visiblePixels === 0) {
    issues.push({
      code: 'BLANK_TRANSPARENT_FRAME',
      severity: 'critical',
      message: '截图完全透明，未检测到任何可见渲染像素。',
    });
    return {
      check: 'non_blank_render',
      passed: false,
      metrics: {
        width: png.width,
        height: png.height,
        sampledPixels: sampled,
        visiblePixels: 0,
        meanLuma: 0,
        stdLuma: 0,
        p05Luma: 0,
        p95Luma: 0,
        dynamicRange: 0,
        meanSaturation: 0,
        colorfulPixelRatio: 0,
        dominantColorBucketRatio: 1,
      },
      issues,
    };
  }

  const meanLuma = sumLuma / visiblePixels;
  const variance = Math.max(0, sumLumaSq / visiblePixels - meanLuma * meanLuma);
  const stdLuma = Math.sqrt(variance);
  const meanSaturation = sumSat / visiblePixels;
  const colorfulPixelRatio = colorfulPixels / visiblePixels;

  let p05Luma = 0;
  let p95Luma = 255;
  let cumulative = 0;
  const p05Target = visiblePixels * 0.05;
  const p95Target = visiblePixels * 0.95;
  let foundP05 = false;
  for (let b = 0; b < 256; b += 1) {
    cumulative += lumaHist[b];
    if (!foundP05 && cumulative >= p05Target) {
      p05Luma = b;
      foundP05 = true;
    }
    if (cumulative >= p95Target) {
      p95Luma = b;
      break;
    }
  }
  const dynamicRange = p95Luma - p05Luma;

  let maxBucketCount = 0;
  for (const count of colorBuckets.values()) {
    if (count > maxBucketCount) maxBucketCount = count;
  }
  const dominantColorBucketRatio = maxBucketCount / visiblePixels;

  if (stdLuma < minStdLuma || dynamicRange < minDynamicRange) {
    const kind = meanLuma > 240 ? '纯白/崩溃白屏' : meanLuma < 15 ? '纯黑/黑屏' : '单色静态屏';
    issues.push({
      code: 'BLANK_OR_FLAT_RENDER',
      severity: 'critical',
      message: `疑似${kind}（meanLuma=${meanLuma.toFixed(1)}, stdLuma=${stdLuma.toFixed(2)}, dynamicRange=${dynamicRange}）。`,
    });
  } else if (dominantColorBucketRatio > maxDominantBucketRatio) {
    issues.push({
      code: 'MONOCHROME_DOMINANT_RENDER',
      severity: 'major',
      message: `单一色桶覆盖率达 ${(dominantColorBucketRatio * 100).toFixed(2)}%，界面内容严重缺失。`,
    });
  }

  return {
    check: 'non_blank_render',
    passed: issues.length === 0,
    metrics: {
      width: png.width,
      height: png.height,
      sampledPixels: sampled,
      visiblePixels,
      meanLuma: roundMetric(meanLuma, 2),
      stdLuma: roundMetric(stdLuma, 2),
      p05Luma,
      p95Luma,
      dynamicRange,
      meanSaturation: roundMetric(meanSaturation),
      colorfulPixelRatio: roundMetric(colorfulPixelRatio),
      dominantColorBucketRatio: roundMetric(dominantColorBucketRatio),
    },
    issues,
  };
}

/**
 * WKWebView 乳白洗白 / 过曝死白块检测：
 * 针对侧栏导航区与顶部/分段控件 ROI，检测「高亮度（luma >= 242）+ 低饱和（sat <= 0.06）
 * + 低局部边缘梯度」的大面积惨白洗白异常，避免误伤拥有正常高对比文字的浅色主题。
 */
export function checkWashedOutOverlay(png, options = {}) {
  const defaultRois = [
    { name: 'sidebar_nav', x0: 0.01, y0: 0.1, x1: 0.22, y1: 0.88 },
    { name: 'top_controls', x0: 0.22, y0: 0.02, x1: 0.96, y1: 0.24 },
  ];
  const rois = options.rois ?? defaultRois;
  const maxWashedFlatRatio = options.maxWashedFlatRatio ?? 0.62;
  const minTextEdgeRatio = options.minTextEdgeRatio ?? 0.012;
  const whiteLumaThreshold = options.whiteLumaThreshold ?? 242;
  const maxWhiteSat = options.maxWhiteSat ?? 0.06;
  const flatGradThreshold = options.flatGradThreshold ?? 6;
  const textEdgeThreshold = options.textEdgeThreshold ?? 28;

  const roiReports = [];
  const issues = [];

  for (const roi of rois) {
    const x0 = Math.max(0, Math.min(png.width - 1, Math.floor(roi.x0 * png.width)));
    const y0 = Math.max(0, Math.min(png.height - 1, Math.floor(roi.y0 * png.height)));
    const x1 = Math.max(x0 + 1, Math.min(png.width, Math.ceil(roi.x1 * png.width)));
    const y1 = Math.max(y0 + 1, Math.min(png.height, Math.ceil(roi.y1 * png.height)));

    let total = 0;
    let washedFlat = 0;
    let textEdges = 0;
    let minLuma = 255;
    let maxLuma = 0;

    for (let y = y0; y < y1; y += 1) {
      for (let x = x0; x < x1; x += 1) {
        const idx = (y * png.width + x) * 4;
        const a = png.data[idx + 3];
        if (a < 16) continue;
        const r = png.data[idx];
        const g = png.data[idx + 1];
        const b = png.data[idx + 2];
        const luma = pixelLuma(r, g, b);
        const sat = pixelSaturation(r, g, b);
        total += 1;
        if (luma < minLuma) minLuma = luma;
        if (luma > maxLuma) maxLuma = luma;

        let maxDiff = 0;
        if (x + 1 < x1) {
          const rIdx = (y * png.width + (x + 1)) * 4;
          const rightLuma = pixelLuma(png.data[rIdx], png.data[rIdx + 1], png.data[rIdx + 2]);
          maxDiff = Math.max(maxDiff, Math.abs(luma - rightLuma));
        }
        if (y + 1 < y1) {
          const dIdx = ((y + 1) * png.width + x) * 4;
          const downLuma = pixelLuma(png.data[dIdx], png.data[dIdx + 1], png.data[dIdx + 2]);
          maxDiff = Math.max(maxDiff, Math.abs(luma - downLuma));
        }

        if (maxDiff >= textEdgeThreshold) {
          textEdges += 1;
        }
        if (luma >= whiteLumaThreshold && sat <= maxWhiteSat && maxDiff <= flatGradThreshold) {
          washedFlat += 1;
        }
      }
    }

    const washedFlatRatio = total > 0 ? washedFlat / total : 0;
    const textEdgeRatio = total > 0 ? textEdges / total : 0;
    const lumaSpread = total > 0 ? maxLuma - minLuma : 0;
    const roiWashedOut =
      total > 0 &&
      washedFlatRatio > maxWashedFlatRatio &&
      (textEdgeRatio < minTextEdgeRatio || lumaSpread < 35);

    roiReports.push({
      name: roi.name,
      pixels: total,
      washedFlatRatio: roundMetric(washedFlatRatio),
      textEdgeRatio: roundMetric(textEdgeRatio),
      lumaSpread: roundMetric(lumaSpread, 2),
      flagged: roiWashedOut,
    });

    if (roiWashedOut) {
      issues.push({
        code: 'WKWEBVIEW_WASHED_OUT_OVERLAY',
        severity: 'major',
        message: `ROI "${roi.name}" 检测到疑似乳白洗白/死白遮挡块（washedFlatRatio=${(washedFlatRatio * 100).toFixed(1)}%, textEdgeRatio=${(textEdgeRatio * 100).toFixed(2)}%, lumaSpread=${lumaSpread.toFixed(1)}）。`,
      });
    }
  }

  return {
    check: 'washed_out_overlay',
    passed: issues.length === 0,
    metrics: { rois: roiReports },
    issues,
  };
}

/**
 * 针对单张截图执行匹配的 Layer 1 确定性物理检测。
 */
export function runDeterministicChecksForScreenshot(entry) {
  const result = {
    id: entry.id,
    path: entry.path,
    role: entry.role ?? 'window',
    windowKind: entry.windowKind ?? 'main',
    exists: existsSync(entry.path),
    passed: false,
    checks: [],
    issues: [],
  };

  if (!result.exists) {
    result.issues.push({
      code: 'SCREENSHOT_FILE_MISSING',
      severity: 'critical',
      message: `截图文件不存在：${entry.path}`,
    });
    return result;
  }

  let png;
  try {
    png = decodePng(readFileSync(entry.path));
  } catch (err) {
    result.issues.push({
      code: 'PNG_DECODE_FAILED',
      severity: 'critical',
      message: `PNG 解码失败：${err instanceof Error ? err.message : String(err)}`,
    });
    return result;
  }

  result.dimensions = { width: png.width, height: png.height, hasAlpha: png.hasAlpha };

  const nonBlank = checkNonBlankRender(png);
  result.checks.push(nonBlank);
  result.issues.push(...nonBlank.issues);

  if (entry.role === 'mascot-alpha' || entry.checkAlphaBox) {
    const alphaCheck = checkTransparentPetAlpha(png);
    result.checks.push(alphaCheck);
    result.issues.push(...alphaCheck.issues);
  }

  if (
    entry.windowKind === 'main' &&
    entry.role !== 'mascot-alpha' &&
    entry.checkWashedOut !== false
  ) {
    const washedCheck = checkWashedOutOverlay(png);
    result.checks.push(washedCheck);
    result.issues.push(...washedCheck.issues);
  }

  result.passed = result.issues.length === 0;
  return result;
}

// ---------------------------------------------------------------------------
// Layer 2：声学工作台 Rubric 与可选多模态 Vision API 评审
// ---------------------------------------------------------------------------

export function buildVisualQaRubric() {
  return {
    name: 'mm3a-studio-native-macos-visual-ux-rubric',
    version: '1.0.0',
    dimensions: [
      {
        id: 'no_bleed_through',
        weight: 0.2,
        title: '防直透与双层玻璃层次',
        criteria:
          '主内容区与侧栏必须保持清晰实底/磨砂层次，绝不允许背后桌面文字或图标直透干扰阅读。',
      },
      {
        id: 'traffic_light_safe_area',
        weight: 0.15,
        title: 'macOS 左上角交通灯安全区',
        criteria: '红黄绿窗口按钮周围留白充足，不与品牌标识、导航项或状态徽章发生遮挡或重叠。',
      },
      {
        id: 'liquid_glass_depth',
        weight: 0.15,
        title: '原生液态玻璃立体感',
        criteria:
          '原生 macOS NSGlassEffectView / NSVisualEffectView 的柔和/通透档位层次自然，无 WKWebView 惨白洗白块或刺眼硬白边。',
      },
      {
        id: 'readability_and_dark_comfort',
        weight: 0.2,
        title: '文字可读性与暗黑护眼度',
        criteria:
          '浅色与星月监听暗色主题下，所有标题、开关、分段控件与次要说明满足 WCAG AA 对比度，暗色模式沉静不刺眼。',
      },
      {
        id: 'transparent_mascot_quality',
        weight: 0.15,
        title: '独立透明桌面桌宠观感',
        criteria:
          '独立浮动窗口无任何白底/黑底矩形框，角色边缘抗锯齿自然，摸头互动气泡高可读且零裁切。',
      },
      {
        id: 'layout_integrity',
        weight: 0.15,
        title: '布局零溢出与零截断',
        criteria: '920x620/1220x780 主窗与 260x280 桌宠舞台无横向溢出、文字折行错位或控件重叠。',
      },
    ],
    outputSchemaDescription:
      '返回严格 JSON 对象：{"overallScore": 0-10, "summary": "简明结论", "dimensions": {"<id>": {"score": 0-10, "notes": "..."}}, "findings": [{"severity": "critical|major|minor", "screenshotId": "...", "title": "...", "description": "...", "reproHint": "...", "suspectedFile": "..."}]}',
  };
}

export function resolveVisionProviderConfig(cliOptions = {}, env = process.env) {
  const rawProvider = (cliOptions.provider || env.MM3A_AI_QA_PROVIDER || 'auto').toLowerCase();
  if (!SUPPORTED_PROVIDERS.has(rawProvider)) {
    throw new Error(
      `Unsupported AI provider "${rawProvider}". Expected one of: ${[...SUPPORTED_PROVIDERS].join(', ')}`,
    );
  }
  if (rawProvider === 'none') {
    return {
      enabled: false,
      status: 'skipped_by_flag',
      provider: 'none',
      model: null,
      baseUrl: null,
      apiKey: null,
    };
  }

  const apiKey = (env.MM3A_AI_QA_API_KEY || '').trim();
  if (!apiKey) {
    return {
      enabled: false,
      status: 'skipped_no_api_key',
      provider: rawProvider,
      model: cliOptions.model || env.MM3A_AI_QA_MODEL || null,
      baseUrl: cliOptions.baseUrl || env.MM3A_AI_QA_BASE_URL || null,
      apiKey: null,
    };
  }

  let provider = rawProvider;
  const baseUrlEnv = (cliOptions.baseUrl || env.MM3A_AI_QA_BASE_URL || '').trim();
  const modelEnv = (cliOptions.model || env.MM3A_AI_QA_MODEL || '').trim();

  if (provider === 'auto') {
    if (baseUrlEnv.includes('anthropic') || modelEnv.startsWith('claude')) {
      provider = 'anthropic';
    } else if (baseUrlEnv.includes('generativelanguage') || modelEnv.startsWith('gemini')) {
      provider = 'gemini';
    } else {
      provider = 'openai';
    }
  }

  return {
    enabled: true,
    status: 'ready',
    provider,
    model: modelEnv || DEFAULT_MODELS[provider],
    baseUrl: (baseUrlEnv || DEFAULT_BASE_URLS[provider]).replace(/\/+$/, ''),
    apiKey,
  };
}

export function buildVisionRequestPayload({
  provider,
  model,
  rubric,
  nativeReport,
  physicalResults,
  images,
}) {
  const promptText = [
    '你是 MM3A Studio（原生 macOS Tauri 2 + Svelte 5 声学监听桌面应用）的资深视觉与交互评审工程师。',
    '请结合原生系统自动化报告、确定性像素物理检测结果与随附的原生实拍截图，严格按照 Rubric 逐项评审。',
    '禁止泛泛夸奖；若存在视觉、透明度、玻璃层次、对比度、交通灯避让或桌宠渲染问题，请精确指出 screenshotId、复现提示与疑似源码路径。',
    '',
    'Rubric:',
    JSON.stringify(rubric, null, 2),
    '',
    'Native Report Summary:',
    JSON.stringify(nativeReport?.summary ?? null, null, 2),
    '',
    'Layer 1 Physical Check Summary:',
    JSON.stringify(
      physicalResults.map((r) => ({
        id: r.id,
        passed: r.passed,
        dimensions: r.dimensions,
        issues: r.issues,
      })),
      null,
      2,
    ),
    '',
    `仅输出合法 JSON，不要附带任何 Markdown 解释，结构遵循：${rubric.outputSchemaDescription}`,
  ].join('\n');

  if (provider === 'openai') {
    const content = [{ type: 'text', text: promptText }];
    for (const img of images) {
      content.push({ type: 'text', text: `Screenshot [${img.id}] (${img.label || img.role}):` });
      content.push({
        type: 'image_url',
        image_url: { url: `data:image/png;base64,${img.base64}` },
      });
    }
    return {
      endpointSuffix: '/chat/completions',
      headers: { 'Content-Type': 'application/json' },
      body: {
        model,
        temperature: 0.1,
        response_format: { type: 'json_object' },
        messages: [
          {
            role: 'system',
            content: 'You are a strict macOS native UI visual QA judge. Reply with JSON only.',
          },
          { role: 'user', content },
        ],
      },
    };
  }

  if (provider === 'anthropic') {
    const content = [{ type: 'text', text: promptText }];
    for (const img of images) {
      content.push({ type: 'text', text: `Screenshot [${img.id}] (${img.label || img.role}):` });
      content.push({
        type: 'image',
        source: { type: 'base64', media_type: 'image/png', data: img.base64 },
      });
    }
    return {
      endpointSuffix: '/messages',
      headers: {
        'Content-Type': 'application/json',
        'anthropic-version': '2023-06-01',
      },
      body: {
        model,
        max_tokens: 2048,
        temperature: 0.1,
        system: 'You are a strict macOS native UI visual QA judge. Reply with JSON only.',
        messages: [{ role: 'user', content }],
      },
    };
  }

  if (provider === 'gemini') {
    const parts = [{ text: promptText }];
    for (const img of images) {
      parts.push({ text: `Screenshot [${img.id}] (${img.label || img.role}):` });
      parts.push({ inline_data: { mime_type: 'image/png', data: img.base64 } });
    }
    return {
      endpointSuffix: `/models/${encodeURIComponent(model)}:generateContent`,
      headers: { 'Content-Type': 'application/json' },
      body: {
        contents: [{ role: 'user', parts }],
        generationConfig: {
          temperature: 0.1,
          responseMimeType: 'application/json',
        },
      },
    };
  }

  throw new Error(`Unsupported vision provider: ${provider}`);
}

export function parseVisionJudgeResponse(rawText) {
  if (typeof rawText !== 'string' || rawText.trim().length === 0) {
    throw new Error('Vision judge returned empty response');
  }

  let cleaned = rawText.trim();
  const fenced = cleaned.match(/^```(?:json)?\s*([\s\S]*?)\s*```$/i);
  if (fenced) {
    cleaned = fenced[1].trim();
  }

  let parsed;
  try {
    parsed = JSON.parse(cleaned);
  } catch (err) {
    throw new Error(
      `Vision judge response is not valid JSON: ${err instanceof Error ? err.message : String(err)}`,
    );
  }

  if (!parsed || typeof parsed !== 'object' || Array.isArray(parsed)) {
    throw new Error('Vision judge JSON root must be an object');
  }

  const score = Number(parsed.overallScore);
  if (!Number.isFinite(score) || score < 0 || score > 10) {
    throw new Error(`Invalid overallScore in vision response: ${parsed.overallScore}`);
  }

  const validSeverities = new Set(['critical', 'major', 'minor']);
  const findings = Array.isArray(parsed.findings)
    ? parsed.findings.map((item, idx) => {
        if (!item || typeof item !== 'object') {
          throw new Error(`findings[${idx}] must be an object`);
        }
        const severity = String(item.severity || 'minor').toLowerCase();
        if (!validSeverities.has(severity)) {
          throw new Error(`findings[${idx}].severity invalid: ${item.severity}`);
        }
        return {
          severity,
          screenshotId: String(item.screenshotId || 'unknown'),
          title: String(item.title || 'Untitled visual finding'),
          description: String(item.description || ''),
          reproHint: String(item.reproHint || ''),
          suspectedFile: String(item.suspectedFile || ''),
        };
      })
    : [];

  return {
    overallScore: roundMetric(score, 2),
    summary: String(parsed.summary || ''),
    dimensions:
      parsed.dimensions &&
      typeof parsed.dimensions === 'object' &&
      !Array.isArray(parsed.dimensions)
        ? parsed.dimensions
        : {},
    findings,
  };
}

async function invokeVisionJudgeApi(config, payload) {
  const url = `${config.baseUrl}${payload.endpointSuffix}`;
  const headers = { ...payload.headers };
  if (config.provider === 'openai') {
    headers.Authorization = `Bearer ${config.apiKey}`;
  } else if (config.provider === 'anthropic') {
    headers['x-api-key'] = config.apiKey;
  } else if (config.provider === 'gemini') {
    headers['x-goog-api-key'] = config.apiKey;
  }

  const controller = new AbortController();
  const timer = setTimeout(() => controller.abort(), 90_000);
  try {
    const res = await fetch(url, {
      method: 'POST',
      headers,
      body: JSON.stringify(payload.body),
      signal: controller.signal,
    });
    const text = await res.text();
    if (!res.ok) {
      throw new Error(`Vision API HTTP ${res.status}: ${text.slice(0, 300)}`);
    }
    const json = JSON.parse(text);
    let contentText = '';
    if (config.provider === 'openai') {
      contentText = json?.choices?.[0]?.message?.content ?? '';
    } else if (config.provider === 'anthropic') {
      const blocks = Array.isArray(json?.content) ? json.content : [];
      contentText = blocks
        .filter((b) => b?.type === 'text')
        .map((b) => b.text)
        .join('\n');
    } else if (config.provider === 'gemini') {
      const parts = json?.candidates?.[0]?.content?.parts ?? [];
      contentText = parts.map((p) => p?.text ?? '').join('\n');
    }
    return parseVisionJudgeResponse(contentText);
  } finally {
    clearTimeout(timer);
  }
}

// ---------------------------------------------------------------------------
// Layer 3：Agent-Ready 审查包生成（JSON + Markdown）
// ---------------------------------------------------------------------------

function buildPerImageChecklist(entry) {
  if (entry.role === 'mascot-alpha') {
    return [
      '确认 260x280 独立桌宠窗口四角完全透明，无任何白底/黑底矩形外框',
      '确认二次元立绘轮廓与发丝边缘抗锯齿自然，无硬切或缺失',
    ];
  }
  if (entry.windowKind === 'mascot') {
    return [
      '确认桌面桌宠居中完整呈现，无裁切或偏移',
      '若为摸头气泡帧，确认顶部玻璃对话气泡文字清晰、对比度达标且无溢出',
    ];
  }
  if (entry.id.includes('dark')) {
    return [
      '确认星月监听暗色双层玻璃沉静护眼，无 WKWebView 乳白洗白块',
      '确认左上角 macOS 交通灯避让充分，侧栏/分段控件边界立体清晰',
    ];
  }
  if (entry.id.includes('settings')) {
    return [
      '确认设置页浅色双层玻璃无背后桌面文字直透，所有标签与按钮零截断',
      '确认光感强度分段控件与测试通知反馈状态清晰可读',
    ];
  }
  return [
    '确认主控台首屏布局完整，左上角交通灯与标题栏零重叠',
    '确认主内容区与侧栏景深分明，无空白渲染或对比度不足',
  ];
}

export function buildAgentReviewBundle({
  outputDir,
  reportPath,
  nativeReport,
  physicalResults,
  visionJudgeStatus,
  visionResult,
  visionError,
  rubric,
}) {
  const reviewItems = physicalResults.map((item) => {
    const relatedVisionFindings = (visionResult?.findings ?? []).filter(
      (f) => f.screenshotId === item.id,
    );
    const needsVisualCheck =
      !item.passed ||
      relatedVisionFindings.length > 0 ||
      visionJudgeStatus !== 'completed' ||
      item.role === 'mascot-alpha' ||
      item.id.includes('dark');

    return {
      id: item.id,
      path: item.path,
      role: item.role,
      windowKind: item.windowKind,
      dimensions: item.dimensions ?? null,
      physicalPassed: item.passed,
      physicalIssues: item.issues,
      visionFindings: relatedVisionFindings,
      needsVisualCheck,
      checklist: buildPerImageChecklist(item),
    };
  });

  const bundle = {
    schemaVersion: '1.0.0',
    generatedAt: new Date().toISOString(),
    outputDir,
    sourceNativeReport: reportPath ?? null,
    visionJudgeStatus,
    visionError: visionError ?? null,
    overallScore: visionResult?.overallScore ?? null,
    physicalSummary: {
      totalScreenshots: physicalResults.length,
      passed: physicalResults.filter((r) => r.passed).length,
      failed: physicalResults.filter((r) => !r.passed).length,
    },
    nativeSummary: nativeReport?.summary ?? null,
    rubricVersion: rubric.version,
    reviewItems,
    recommendedAgentActions: reviewItems
      .filter((i) => i.needsVisualCheck)
      .map((i) => ({
        tool: 'read_file',
        path: i.path,
        reason: !i.physicalPassed
          ? `Layer 1 物理检测失败（${i.physicalIssues.map((x) => x.code).join(', ')}）`
          : visionJudgeStatus !== 'completed'
            ? `外部 Vision API 未启用（${visionJudgeStatus}），需 Agent 视觉复核`
            : '关键系统级视觉基线复核',
      })),
  };

  const mdLines = [
    '# MM3A Studio 原生 macOS Agent 视觉审查包',
    '',
    `- 生成时间：${bundle.generatedAt}`,
    `- Layer 1 物理像素检测：${bundle.physicalSummary.passed}/${bundle.physicalSummary.totalScreenshots} 通过`,
    `- Layer 2 多模态 AI 评审状态：\`${visionJudgeStatus}\`${visionResult ? `（综合评分 ${visionResult.overallScore}/10）` : ''}`,
    visionError ? `- Vision API 错误：${visionError}` : null,
    '',
    '## 待 Agent 使用 `read_file` 复核的关键截图',
    '',
  ].filter((line) => line !== null);

  for (const item of reviewItems) {
    const tag = item.physicalPassed ? 'PASS' : 'FAIL';
    mdLines.push(`### [${tag}] ${item.id} (${item.windowKind} / ${item.role})`);
    mdLines.push(`- 截图路径：\`${item.path}\``);
    mdLines.push(`- 需要视觉复核：${item.needsVisualCheck ? '是' : '否'}`);
    if (item.physicalIssues.length > 0) {
      mdLines.push('- Layer 1 拦截项：');
      for (const issue of item.physicalIssues) {
        mdLines.push(`  - [${issue.severity}] \`${issue.code}\`: ${issue.message}`);
      }
    }
    if (item.visionFindings.length > 0) {
      mdLines.push('- Layer 2 AI 发现项：');
      for (const finding of item.visionFindings) {
        mdLines.push(
          `  - [${finding.severity}] ${finding.title}：${finding.description}${finding.suspectedFile ? `（疑似文件：\`${finding.suspectedFile}\`）` : ''}`,
        );
      }
    }
    mdLines.push('- 逐图核查清单：');
    for (const check of item.checklist) {
      mdLines.push(`  - [ ] ${check}`);
    }
    mdLines.push('');
  }

  return { bundle, markdown: `${mdLines.join('\n').trimEnd()}\n` };
}

// ---------------------------------------------------------------------------
// 编排入口与 CLI 解析
// ---------------------------------------------------------------------------

function inferScreenshotMeta(filePath) {
  const base = path.basename(filePath, '.png');
  const lower = base.toLowerCase();
  const isMascotAlpha = lower.includes('mascot-alpha') || lower.includes('alpha');
  const isMascot = lower.includes('mascot');
  const isPopover = lower.includes('popover');
  return {
    id: base,
    path: path.resolve(filePath),
    role: isMascotAlpha ? 'mascot-alpha' : isMascot ? 'mascot-capture' : 'window-capture',
    windowKind: isMascot ? 'mascot' : isPopover ? 'popover' : 'main',
    checkAlphaBox: isMascotAlpha,
  };
}

export function discoverScreenshots({ reportPath, inputDir }) {
  let nativeReport = null;
  let resolvedReportPath = reportPath ? path.resolve(reportPath) : null;

  if (!resolvedReportPath && inputDir) {
    const candidate = path.resolve(inputDir, 'native-qa-report.json');
    if (existsSync(candidate)) {
      resolvedReportPath = candidate;
    }
  }

  if (resolvedReportPath && existsSync(resolvedReportPath)) {
    nativeReport = JSON.parse(readFileSync(resolvedReportPath, 'utf8'));
    if (Array.isArray(nativeReport.screenshots) && nativeReport.screenshots.length > 0) {
      return {
        nativeReport,
        reportPath: resolvedReportPath,
        screenshots: nativeReport.screenshots.map((item) => ({
          ...inferScreenshotMeta(item.path),
          ...item,
          path: path.resolve(item.path),
        })),
      };
    }
  }

  const scanDir = inputDir
    ? path.resolve(inputDir)
    : resolvedReportPath
      ? path.dirname(resolvedReportPath)
      : null;

  if (!scanDir || !existsSync(scanDir)) {
    return { nativeReport, reportPath: resolvedReportPath, screenshots: [] };
  }

  const pngFiles = readdirSync(scanDir)
    .filter((f) => f.toLowerCase().endsWith('.png'))
    .sort()
    .map((f) => inferScreenshotMeta(path.join(scanDir, f)));

  return { nativeReport, reportPath: resolvedReportPath, screenshots: pngFiles };
}

export async function runAiVisualQaJudge(options = {}) {
  const {
    reportPath,
    inputDir,
    outputDir: explicitOutputDir,
    provider,
    model,
    baseUrl,
    failOnMajor = false,
    env = process.env,
    invokeVisionApi = invokeVisionJudgeApi,
  } = options;

  const {
    nativeReport,
    reportPath: resolvedReportPath,
    screenshots,
  } = discoverScreenshots({
    reportPath,
    inputDir,
  });

  const outputDir = path.resolve(
    explicitOutputDir ||
      (resolvedReportPath ? path.dirname(resolvedReportPath) : null) ||
      inputDir ||
      process.cwd(),
  );
  mkdirSync(outputDir, { recursive: true });

  const rubric = buildVisualQaRubric();
  const physicalResults = screenshots.map((entry) => runDeterministicChecksForScreenshot(entry));
  const physicalFailed = physicalResults.filter((r) => !r.passed).length;

  const visionConfig = resolveVisionProviderConfig({ provider, model, baseUrl }, env);
  let visionJudgeStatus = visionConfig.status;
  let visionResult = null;
  let visionError = null;

  if (visionConfig.enabled) {
    const existingImages = screenshots
      .filter((s) => existsSync(s.path))
      .map((s) => ({
        id: s.id,
        role: s.role,
        label: s.label || s.id,
        base64: readFileSync(s.path).toString('base64'),
      }));

    if (existingImages.length === 0) {
      visionJudgeStatus = 'skipped_no_screenshots';
    } else {
      try {
        const payload = buildVisionRequestPayload({
          provider: visionConfig.provider,
          model: visionConfig.model,
          rubric,
          nativeReport,
          physicalResults,
          images: existingImages,
        });
        visionResult = await invokeVisionApi(visionConfig, payload);
        visionJudgeStatus = 'completed';
      } catch (err) {
        visionJudgeStatus = 'failed';
        visionError = err instanceof Error ? err.message : String(err);
      }
    }
  }

  const { bundle, markdown } = buildAgentReviewBundle({
    outputDir,
    reportPath: resolvedReportPath,
    nativeReport,
    physicalResults,
    visionJudgeStatus,
    visionResult,
    visionError,
    rubric,
  });

  const bundleJsonPath = path.join(outputDir, 'agent-review-bundle.json');
  const promptMdPath = path.join(outputDir, 'agent-review-prompt.md');
  const reportOutPath = path.join(outputDir, 'ai-visual-qa-report.json');

  const hasCriticalVision = (visionResult?.findings ?? []).some((f) => f.severity === 'critical');
  const hasMajorVision = (visionResult?.findings ?? []).some((f) => f.severity === 'major');
  const ok =
    screenshots.length > 0 &&
    physicalFailed === 0 &&
    !hasCriticalVision &&
    !(failOnMajor && hasMajorVision) &&
    visionJudgeStatus !== 'failed';

  const fullReport = {
    schemaVersion: '1.0.0',
    generatedAt: new Date().toISOString(),
    ok,
    outputDir,
    sourceNativeReport: resolvedReportPath,
    visionJudgeStatus,
    visionProvider: visionConfig.provider,
    visionModel: visionConfig.model,
    visionError,
    visionResult,
    physicalSummary: {
      total: physicalResults.length,
      passed: physicalResults.length - physicalFailed,
      failed: physicalFailed,
    },
    physicalResults,
    artifacts: {
      aiReportPath: reportOutPath,
      agentReviewBundlePath: bundleJsonPath,
      agentReviewPromptPath: promptMdPath,
    },
  };

  writeFileSync(bundleJsonPath, `${JSON.stringify(bundle, null, 2)}\n`, 'utf8');
  writeFileSync(promptMdPath, markdown, 'utf8');
  writeFileSync(reportOutPath, `${JSON.stringify(fullReport, null, 2)}\n`, 'utf8');

  return fullReport;
}

export function parseCliArgs(argv) {
  const opts = {
    reportPath: null,
    inputDir: null,
    outputDir: null,
    provider: 'auto',
    model: null,
    baseUrl: null,
    failOnMajor: false,
    help: false,
  };

  for (let i = 0; i < argv.length; i += 1) {
    const arg = argv[i];
    if (arg === '--help' || arg === '-h') {
      opts.help = true;
    } else if (arg === '--report') {
      opts.reportPath = argv[++i] ?? null;
    } else if (arg.startsWith('--report=')) {
      opts.reportPath = arg.slice('--report='.length);
    } else if (arg === '--dir') {
      opts.inputDir = argv[++i] ?? null;
    } else if (arg.startsWith('--dir=')) {
      opts.inputDir = arg.slice('--dir='.length);
    } else if (arg === '--output-dir') {
      opts.outputDir = argv[++i] ?? null;
    } else if (arg.startsWith('--output-dir=')) {
      opts.outputDir = arg.slice('--output-dir='.length);
    } else if (arg === '--provider') {
      opts.provider = argv[++i] ?? 'auto';
    } else if (arg.startsWith('--provider=')) {
      opts.provider = arg.slice('--provider='.length);
    } else if (arg === '--model') {
      opts.model = argv[++i] ?? null;
    } else if (arg.startsWith('--model=')) {
      opts.model = arg.slice('--model='.length);
    } else if (arg === '--base-url') {
      opts.baseUrl = argv[++i] ?? null;
    } else if (arg.startsWith('--base-url=')) {
      opts.baseUrl = arg.slice('--base-url='.length);
    } else if (arg === '--fail-on-major') {
      opts.failOnMajor = true;
    } else {
      throw new Error(`未知参数：${arg}`);
    }
  }
  return opts;
}

function printHelp() {
  console.log(`用法：node scripts/ai_visual_qa_judge.mjs [选项]

MM3A Studio AI 混合视觉与体验评审引擎（确定性像素检测 + 可选多模态 Vision API + Agent 审查包）

选项：
  --report <path>       指定 native-qa-report.json 路径
  --dir <dir>           指定包含截图（与可选 native-qa-report.json）的目录
  --output-dir <dir>    指定审查产物输出目录（默认与输入目录相同）
  --provider <name>     多模态接口类型：auto | openai | anthropic | gemini | none（默认 auto）
  --model <name>        覆盖模型名（默认读取 MM3A_AI_QA_MODEL）
  --base-url <url>      覆盖接口地址（默认读取 MM3A_AI_QA_BASE_URL）
  --fail-on-major       将 AI 评审出的 major 缺陷也视为失败退出（默认仅物理失败/critical 失败）
  -h, --help            显示此帮助信息

环境变量：
  MM3A_AI_QA_API_KEY    外部多模态 API 密钥（未设置时显式降级为 skipped_no_api_key 并生成 Agent 审查包）
  MM3A_AI_QA_BASE_URL   可选自定义 OpenAI-compatible / Anthropic / Gemini Base URL
  MM3A_AI_QA_MODEL      可选自定义视觉模型名
  MM3A_AI_QA_PROVIDER   可选默认 provider（auto|openai|anthropic|gemini|none）`);
}

async function main() {
  const opts = parseCliArgs(process.argv.slice(2));
  if (opts.help) {
    printHelp();
    process.exit(0);
  }

  if (!opts.reportPath && !opts.inputDir) {
    console.error('请通过 --report <native-qa-report.json> 或 --dir <截图目录> 指定评审输入。');
    console.error('提示：运行 node scripts/ai_visual_qa_judge.mjs --help 查看完整用法。');
    process.exit(2);
  }

  const report = await runAiVisualQaJudge(opts);
  console.log(
    JSON.stringify(
      {
        ok: report.ok,
        physicalSummary: report.physicalSummary,
        visionJudgeStatus: report.visionJudgeStatus,
        overallScore: report.visionResult?.overallScore ?? null,
        artifacts: report.artifacts,
      },
      null,
      2,
    ),
  );
  process.exit(report.ok ? 0 : 1);
}

const isDirectRun =
  process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url);
if (isDirectRun) {
  main().catch((err) => {
    console.error(`[ai_visual_qa_judge] ${err instanceof Error ? err.message : String(err)}`);
    process.exit(1);
  });
}
