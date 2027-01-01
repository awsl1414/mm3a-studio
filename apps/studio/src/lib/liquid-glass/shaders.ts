/**
 * WebGL2 液态玻璃光学透镜着色器（GLSL ES 3.00）。
 *
 * 移植自 `bilalgursen/liquid-glass`（MIT License，
 * commit `64e81488d06060c6e5d3a4625a25d8fcf31afc0b`，见 `LICENSE-UPSTREAM-MIT.txt`）：
 * - 中心高原区（`bendEdge == 0`）严格零色散、零速度拖影、1:1 高 DPI 澄澈文字与微放大；
 * - 物理折射、微妙边缘色散与窄镜面高光严格收敛于外周薄倒角带；
 * - 通过 `uFrost` + `uColor` + 相位锁定 `uFront` 连续退火至静息胶囊，消除落位跳变；
 * - 内置上游 `tabLens` 双层折射分支，供阶段 2 `MobileBottomDock` 直接复用。
 */

export const LIQUID_GLASS_VERTEX_SHADER = `#version 300 es
precision highp float;

out vec2 vUv;

void main() {
  vec2 pos = vec2((gl_VertexID == 1) ? 3.0 : -1.0, (gl_VertexID == 2) ? 3.0 : -1.0);
  vUv = vec2((pos.x + 1.0) * 0.5, 1.0 - (pos.y + 1.0) * 0.5);
  gl_Position = vec4(pos, 0.0, 1.0);
}
`;

export const LIQUID_GLASS_FRAGMENT_SHADER = `#version 300 es
precision highp float;

in vec2 vUv;
out vec4 fragColor;

uniform sampler2D uBack;
uniform sampler2D uFront;

uniform vec2 uCanvasSize;
uniform vec2 uCenter;
uniform vec2 uHalf;
uniform float uUnit;
uniform float uDevicePx;
uniform float uCssPx;
uniform float uRadius;
uniform float uBevel;
uniform float uBand;
uniform float uFieldRadius;

uniform float uEdgeBand;
uniform float uBendCurve;
uniform float uRefract;
uniform float uMag;
uniform float uDisp;
uniform float uFrost;
uniform float uStrength;

uniform float uRim;
uniform float uRimWidth;
uniform float uFresnel;
uniform float uInner;
uniform float uTopRefl;
uniform float uTopBase;
uniform float uCaustic;

uniform float uShadow;
uniform float uShadowSoft;
uniform float uShadowOffset;

uniform vec2 uLightDir;
uniform float uLightMix;

uniform vec3 uSurface;
uniform vec3 uColor;
uniform vec4 uRestBorder;
uniform vec4 uGlow;

uniform vec4 uTab;
uniform float uTabPx;

uniform float uIsDark;
uniform float uIsVdsf;
uniform vec3 uAccentRgb;
uniform float uAlpha;

vec2 toUv(vec2 designPos) {
  vec2 cssPos = designPos * uUnit;
  return clamp(cssPos / uCanvasSize, vec2(0.0005), vec2(0.9995));
}

vec3 backdrop(vec2 st) {
  vec4 c = texture(uBack, st);
  return c.rgb + (1.0 - c.a) * uSurface;
}

float roundRect(vec2 p, vec2 b, float r) {
  vec2 q = abs(p) - b + r;
  return length(max(q, 0.0)) + min(max(q.x, q.y), 0.0) - r;
}

float shape(vec2 p) {
  return roundRect(p, uHalf, uRadius);
}

float field(vec2 p) {
  return roundRect(p, uHalf, uFieldRadius);
}

float dim(float k) {
  return pow(clamp(k, 0.0, 1.0), 1.0 / 2.2);
}

vec3 dim(vec3 k) {
  return pow(clamp(k, 0.0, 1.0), vec3(1.0 / 2.2));
}

float height(vec2 p, float bevel) {
  float t = pow(clamp(-shape(p) / max(bevel, 1e-3), 0.0, 1.0), 1.0 / 1.4);
  return sqrt(1.0 - (1.0 - t) * (1.0 - t));
}

// 边缘折光采样：仅在 bend 非零（即外周薄倒角带内）触发轻微边缘色散，中心高原区 R/G/B 严格同点采样
vec3 bent(vec2 p, vec2 bend, float split) {
  if (dot(bend, bend) < 1e-6 || split < 1e-4) {
    return backdrop(toUv(p + bend));
  }
  return vec3(
    backdrop(toUv(p + bend * (1.0 + split))).r,
    backdrop(toUv(p + bend)).g,
    backdrop(toUv(p + bend * (1.0 - split))).b
  );
}

// 前景文字/图标/状态条单次折光采样：中心高原严格单点采样保持原生 2x/3x 锐利度，仅极薄外缘呈现细腻棱镜折光
vec4 fgBent(vec2 p, vec2 bend, float split) {
  if (dot(bend, bend) < 1e-6 || split < 1e-4) {
    return texture(uFront, toUv(p + bend));
  }
  vec4 r = texture(uFront, toUv(p + bend * (1.0 + split)));
  vec4 g = texture(uFront, toUv(p + bend));
  vec4 b = texture(uFront, toUv(p + bend * (1.0 - split)));
  float a = max(g.a, (r.a + g.a + b.a) / 3.0);
  return vec4(r.r, g.g, b.b, clamp(a, 0.0, 1.0));
}

// 上游 tabLens 光学折射（供阶段 2 MobileBottomDock 消费）
float tabProfile(float within, float band) {
  float t = clamp(within / max(band, 1e-4), 0.0, 1.0);
  return 1.0 - sqrt(t * (2.0 - t));
}

vec3 tabField(vec2 p, vec2 h) {
  float r = min(h.x, h.y);
  vec2 v = p - clamp(p, r - h, h - r);
  float l = length(v);
  return vec3(l > 1e-4 ? v / l : vec2(0.0, -1.0), l - r);
}

vec2 tabUv(vec2 p) {
  return toUv(uCenter + p * uCssPx * uTabPx);
}

vec3 tabSeen(vec2 p, vec2 h) {
  vec3 f = tabField(p, h);
  if (f.z >= 0.0) return backdrop(tabUv(p));
  float within = -f.z;
  float size = 2.0 * min(h.x, h.y);
  float inner = min(60.0, 0.15 * size) * uTab.x * tabProfile(within, min(0.1 * size, 20.0) * uTab.x);
  float below = 9.0 * uTab.y * tabProfile(within + inner, 36.0);
  vec3 ground = backdrop(tabUv(p + f.xy * (below * uTab.x - inner)));
  // 浮起态仅对底层玻璃面施加极轻纯净晶面提亮（顶部柔和穹顶光泽），落位进入交叉窗口前完全收敛至静息胶囊色 uColor，绝不雾化前景文字与图标
  float clearLift = smoothstep(0.18, 0.72, 1.0 - uFrost) * uStrength;
  float domeLift = (1.0 - smoothstep(-1.0, 0.25, p.y / max(h.y, 1.0))) * mix(0.10, 0.08, uIsDark);
  ground = mix(ground, mix(vec3(1.0), uColor, uIsDark * 0.5), (mix(0.10, 0.14, uIsDark) + domeLift) * clearLift);
  float restFill = smoothstep(0.0, 0.74, uFrost);
  ground = mix(ground, uColor, restFill);
  float material = 0.2 * size * uTab.x * tabProfile(within, 0.16 * size);
  float content = 17.5 * uTab.x * tabProfile(within + material, 11.2);
  vec4 label = texture(uFront, tabUv((p - f.xy * (material + content)) / max(uTab.z, 1e-3)));
  label.rgb = min(
    label.rgb + label.a * uTab.w * 0.62 * (1.0 - uFrost) * max(ground - 0.06, 0.0),
    vec3(label.a)
  );
  return label.rgb + ground * (1.0 - label.a);
}

vec3 tabLens(vec2 p) {
  vec2 h = uHalf / (uCssPx * uTabPx);
  float px = uDevicePx / (uCssPx * uTabPx);
  vec3 f = tabField(p, h);
  vec2 n = f.xy;
  float depth = max(-f.z, 0.0);
  vec3 seen = tabSeen(p, h);
  if (depth < 14.0 && uDisp > 0.001) {
    vec2 way = mat2(-0.258819, 0.965926, 0.965926, 0.258819) * n * (2.0 * min(h.x, h.y) * uTab.x / 57.0);
    vec3 w1 = tabSeen(p + way, h);
    vec3 c1 = tabSeen(p - way, h);
    vec3 w2 = tabSeen(p + 2.0 * way, h);
    vec3 c2 = tabSeen(p - 2.0 * way, h);
    vec3 w3 = tabSeen(p + 3.0 * way, h);
    vec3 c3 = tabSeen(p - 3.0 * way, h);
    vec3 parted = vec3(
      (w1.r + 2.0 * w2.r + 3.0 * w3.r) / 6.0,
      (3.0 * seen.g + 2.0 * (w1.g + c1.g) + w2.g + c2.g) / 9.0,
      (c1.b + 2.0 * c2.b + 3.0 * c3.b) / 6.0
    );
    float dispWeight = clamp(uDisp / 0.14, 0.0, 1.25) * 0.52;
    seen = mix(seen, parted, (1.0 - depth / 14.0) * smoothstep(0.0, px, depth) * uTab.x * dispWeight);
  }
  return seen;
}

void main() {
  if (uAlpha <= 0.001) {
    discard;
  }

  vec2 fragCss = vUv * uCanvasSize;
  vec2 local = fragCss / uUnit - uCenter;
  float dist = shape(local);

  float aa = max(fwidth(dist), uDevicePx * 0.75);
  float mask = 1.0 - smoothstep(-aa, aa, dist);

  // 外围轻柔贴地阴影（离画布边缘平滑衰减，零硬裁切边）
  float borderPx = min(min(fragCss.x, fragCss.y), min(uCanvasSize.x - fragCss.x, uCanvasSize.y - fragCss.y));
  float ny = local.y / max(uHalf.y, 1e-3);
  float nx = local.x / max(uHalf.x, 1e-3);

  float restFill = smoothstep(0.0, 0.74, uFrost);
  float clearPhase = smoothstep(0.18, 0.72, 1.0 - uFrost);

  float sh = 0.0;
  if (mask < 1.0) {
    float edgeFade = smoothstep(0.0, 10.0, borderPx);
    if (uShadow > 0.0) {
      float vFade = smoothstep(-0.1, 0.9, ny) * 0.92 + 0.08;
      float outside = smoothstep(-4.0, 14.0, dist);
      float nearSh = 1.0 - smoothstep(-6.0, max(uShadowSoft, 1.0), shape(local - vec2(0.0, uShadowOffset)));
      float farSh = 1.0 - smoothstep(-10.0, max(uShadowSoft * 1.5, 1.5), shape(local - vec2(0.0, uShadowOffset * 1.6)));
      sh = clamp((nearSh + farSh) * uShadow * vFade * outside, 0.0, 0.65) * edgeFade;
    }
    // 静息态贴合投影（仅普通分段启用；tabLens 底栏静息胶囊无外投影，避免落位退场阴影跳变）
    float restSoft = 4.0 * uCssPx;
    float restSh =
      uTab.x > 0.0
        ? 0.0
        : (1.0 - smoothstep(-1.0 * uCssPx, restSoft, shape(local - vec2(0.0, 1.2 * uCssPx)))) *
          mix(0.055, 0.22, uIsDark) *
          smoothstep(-0.5 * uCssPx, 1.5 * uCssPx, dist) *
          restFill *
          edgeFade;
    sh = max(sh, restSh);
  }

  vec4 outsideCol = vec4(0.0, 0.0, 0.0, 1.0 - dim(1.0 - sh));
  if (mask <= 0.0) {
    if (outsideCol.a * uAlpha <= 0.001) discard;
    fragColor = outsideCol * uAlpha;
    return;
  }

  float bevel = max(uBevel, 2.0);
  float e = 1.25;
  float h = height(local, bevel);
  vec2 grad = vec2(height(local + vec2(e, 0.0), bevel) - h, height(local + vec2(0.0, e), bevel) - h) / e;
  vec3 normal = normalize(vec3(-grad * 42.0, 1.0));
  float depth = clamp(1.0 - h, 0.0, 1.0);
  float edge = 1.0 - smoothstep(0.0, bevel * uEdgeBand, -dist);
  vec2 dir = normalize(vec2(shape(local + vec2(e, 0.0)) - dist, shape(local + vec2(0.0, e)) - dist) + 1e-6);

  vec2 magnified = local / (uMag * h + 1.0);
  vec2 bend = vec2(0.0);
  float bendEdge = edge;
  float split = uDisp * 0.35;
  vec3 glass;

  if (uTab.x > 0.0) {
    glass = tabLens(local / (uCssPx * uTabPx));
  } else {
    vec2 bendDir = dir;
    if (uBand > 0.0) {
      float fd = field(local);
      bendDir = normalize(vec2(field(local + vec2(e, 0.0)) - fd, field(local + vec2(0.0, e)) - fd) + 1e-6);
      bendEdge = 1.0 - smoothstep(0.0, uBand, -fd);
    }
    bend = -bendDir * uRefract * pow(bendEdge, uBendCurve);
    glass = bent(uCenter + magnified, bend, split);
  }

  // 非 tabLens 模式下：glass 仅含底层背景，需叠加轻盈光学微光与静息胶囊融合；
  // tabLens 模式下前景文字/图标已由 tabSeen 澄澈合成，严禁在此覆盖雾面或压暗文字
  if (uTab.x <= 0.0) {
    // 顶部极轻光学深度吸收（保留清透立体感，避免浅色模式中心发灰发闷）
    float top = (1.0 - smoothstep(-0.05, 0.75, ny)) * (1.0 - nx * 0.12) * uTopRefl * 0.6 + uTopBase;
    glass *= dim(1.0 - vec3(1.0, 1.0, 0.86) * top);

    // 浮起态清透液态玻璃本体微光层（亮色轻盈白晶通透、暗色高光珠光通透），
    // 落位进入交叉窗口前完全收敛至静息胶囊外观，消除普通分段与侧栏的落位闪跳
    float liftTint = mix(0.26, 0.24, uIsDark) * clearPhase * uStrength;
    glass = mix(glass, uColor, liftTint);
    float domeSheen = (1.0 - smoothstep(-1.0, -0.14, ny)) * mix(0.14, 0.11, uIsDark) * clearPhase * uStrength;
    glass = mix(glass, vec3(1.0), domeSheen);

    // 静息态融合：落位进入交叉窗口前完全收敛至 CSS .lg-seg-thumb-liquid 的 180deg 顶部高光渐变与底色
    vec3 restPill = uColor;
    float restTopSheen = (1.0 - smoothstep(-1.0, 0.16, ny)) * mix(0.32, 0.14, uIsDark);
    restPill = mix(restPill, vec3(1.0), restTopSheen);
    glass = mix(glass, restPill, restFill);
  }

  // 严格贴缘的轻薄内折射阴影（仅收敛于外周薄倒角带，绝不渗入中心文字区导致发灰）
  float up = clamp(-dir.y, 0.0, 1.0);
  float right = clamp(dir.x, 0.0, 1.0);
  float left = clamp(-dir.x, 0.0, 1.0);
  float down = clamp(dir.y, 0.0, 1.0);
  float innerBand = smoothstep(bevel * -0.18, bevel * -0.02, dist);
  glass *= dim(1.0 - innerBand * (up + left * 0.45 + right * 0.35 + down * 0.2) * uInner * 1.9);
  float deepBand = smoothstep(bevel * -0.28, bevel * -0.05, dist);
  glass *= dim(1.0 - deepBand * (left * 0.55 + right * 0.25) * uInner * 1.2);

  // 锐利细边缘镜面高光 + 克制菲涅耳（对角掠光感，严格收敛在 1–2px 玻璃外沿）
  float fresnel = pow(clamp(1.0 - normal.z, 0.0, 1.0), 5.0);
  float rimW = max(uDevicePx * 1.15, 1.05) * uRimWidth;
  float rimLine = 1.0 - smoothstep(0.0, rimW * 1.55, abs(dist + rimW * 1.5));
  float fall = exp(-(local.y / 36.0) * (local.y / 36.0));
  float studio = up * up * 0.82 + left * left * fall * 0.55 + right * right * fall * 0.65 + down * down * 0.35;
  float lightCos = dot(dir, uLightDir);
  float facing = clamp(lightCos, 0.0, 1.0);
  float away = clamp(-lightCos, 0.0, 1.0);
  float aimed = facing * facing * 0.92 + away * away * 0.52;
  float lean = uLightMix * 0.45;
  float rimDir = mix(studio, aimed, lean);
  float front = mix(max(up, right), facing, lean);

  vec3 rimCol = uIsVdsf > 0.5
    ? mix(vec3(1.0), mix(vec3(0.18, 0.85, 0.96), uAccentRgb, 0.45), 0.32)
    : vec3(1.0);
  glass += rimCol * (rimLine * rimDir * uRim + fresnel * front * uFresnel * step(0.001, uRim));

  // 浮起态 0.65px 极细晶边轮廓线（落位交叉窗口前平滑消隐，杜绝亮/暗主题亮环突灭）
  float hairlinePhase = smoothstep(0.22, 0.70, 1.0 - uFrost);
  float edgeHairline = smoothstep(-0.75 * uCssPx - aa, -0.75 * uCssPx + aa, dist) * hairlinePhase * uStrength;
  vec3 hairlineCol = mix(vec3(0.12, 0.16, 0.24), vec3(1.0), uIsDark);
  glass = mix(glass, hairlineCol, edgeHairline * mix(0.15, 0.22, uIsDark));

  // 可选按压/落位微光（与上游 GLOW 同源）
  if (uGlow.w > 0.0) {
    vec2 gd = (local - uGlow.xy) / max(uGlow.z, 1.0);
    float glowAt = uGlow.w * exp(-dot(gd, gd));
    float glassL = max(dot(glass, vec3(0.2126, 0.7152, 0.0722)), 1e-4);
    glass *= pow(glassL, 1.0 / (1.0 + glowAt)) / glassL;
  }

  // 底部微弱暖焦散（仅落于底缘薄弧）
  glass += vec3(1.0, 0.94, 0.88) * smoothstep(0.76, 0.98, depth) * down * uCaustic;

  // 静息态 0.5px 极细外轮廓与 1px 顶沿冰晶高光（随 restFill 在交叉窗口前就位，与静息 CSS 胶囊 1:1 衔接）
  if (uFrost > 0.001) {
    float restTopLine = (1.0 - smoothstep(0.0, 1.2 * uCssPx, abs(dist + 0.6 * uCssPx))) * up;
    float restTopAlpha = uTab.x > 0.0 ? mix(0.36, 0.16, uIsDark) : mix(0.65, 0.22, uIsDark);
    glass = mix(glass, vec3(1.0), restTopLine * restTopAlpha * restFill);
    if (uRestBorder.a > 0.001) {
      float borderMask = smoothstep(-0.65 * uCssPx - aa, -0.65 * uCssPx + aa, dist);
      glass = mix(glass, uRestBorder.rgb, borderMask * uRestBorder.a * restFill);
    }
  }

  vec4 col = mix(outsideCol, vec4(clamp(glass, 0.0, 1.0), 1.0), mask);

  // 前景文字/图标/状态条单次合成：中心零双绘发粗、1:1 原生锐利度，交叉窗口前完全无边缘衰减以与 DOM 1:1 衔接
  if (uTab.x <= 0.0) {
    float fgMask = (1.0 - smoothstep(0.62, 0.98, bendEdge) * clearPhase) * mask;
    vec4 fg = fgBent(uCenter + magnified, bend, split * (1.0 - uFrost)) * fgMask;
    col = fg + col * (1.0 - fg.a);
  }

  fragColor = col * uAlpha;
}
`;

export function compileShader(
  gl: WebGL2RenderingContext,
  type: number,
  source: string,
): WebGLShader | null {
  const shader = gl.createShader(type);
  if (!shader) return null;
  gl.shaderSource(shader, source);
  gl.compileShader(shader);
  if (!gl.getShaderParameter(shader, gl.COMPILE_STATUS)) {
    gl.deleteShader(shader);
    return null;
  }
  return shader;
}

export function createLinearClampTexture(gl: WebGL2RenderingContext): WebGLTexture | null {
  const tex = gl.createTexture();
  if (!tex) return null;
  if (typeof gl.activeTexture === 'function' && typeof gl.TEXTURE0 === 'number') {
    gl.activeTexture(gl.TEXTURE0);
  }
  gl.bindTexture(gl.TEXTURE_2D, tex);
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR);
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.LINEAR);
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
  const pixel = new Uint8Array([0, 0, 0, 0]);
  gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, 1, 1, 0, gl.RGBA, gl.UNSIGNED_BYTE, pixel);
  return tex;
}

export function setUnpackPremultiplyAlpha(gl: WebGL2RenderingContext, premultiply: boolean): void {
  if (
    typeof gl.pixelStorei === 'function' &&
    typeof gl.UNPACK_PREMULTIPLY_ALPHA_WEBGL === 'number'
  ) {
    gl.pixelStorei(gl.UNPACK_PREMULTIPLY_ALPHA_WEBGL, premultiply);
  }
}

export function getLoseContextExt(gl: WebGL2RenderingContext): {
  loseContext?: () => void;
  restoreContext?: () => void;
} | null {
  try {
    return gl.getExtension('WEBGL_lose_context') as {
      loseContext?: () => void;
      restoreContext?: () => void;
    } | null;
  } catch {
    return null;
  }
}

export function resolveTexImageSourceSize(source: TexImageSource): {
  width: number;
  height: number;
} {
  if ('videoWidth' in source && 'videoHeight' in source) {
    return {
      width: source.videoWidth || source.width || 0,
      height: source.videoHeight || source.height || 0,
    };
  }
  if ('naturalWidth' in source && 'naturalHeight' in source) {
    return {
      width: source.naturalWidth || source.width || 0,
      height: source.naturalHeight || source.height || 0,
    };
  }
  if ('width' in source && 'height' in source) {
    return {
      width: Number(source.width) || 0,
      height: Number(source.height) || 0,
    };
  }
  return { width: 0, height: 0 };
}

export function uploadTextureInPlaceOrAllocate(
  gl: WebGL2RenderingContext,
  textureUnit: number,
  texture: WebGLTexture,
  source: TexImageSource,
  lastWidth: number,
  lastHeight: number,
): { width: number; height: number } {
  const { width, height } = resolveTexImageSourceSize(source);
  if (width <= 0 || height <= 0) {
    return { width: lastWidth, height: lastHeight };
  }
  gl.activeTexture(textureUnit);
  gl.bindTexture(gl.TEXTURE_2D, texture);
  // 同尺寸刷新改走 texSubImage2D，避免 Metal / ANGLE 重分配纹理显存引发帧抖动
  if (width === lastWidth && height === lastHeight && typeof gl.texSubImage2D === 'function') {
    gl.texSubImage2D(gl.TEXTURE_2D, 0, 0, 0, gl.RGBA, gl.UNSIGNED_BYTE, source);
    return { width, height };
  }
  gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, gl.RGBA, gl.UNSIGNED_BYTE, source);
  return { width, height };
}
