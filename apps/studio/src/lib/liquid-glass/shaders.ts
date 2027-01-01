/**
 * 全屏大三角形顶点着色器（GLSL ES 3.00）：
 * 零顶点缓冲分配，映射屏幕左上角 (0,0) -> 右下角 (1,1)，与 Canvas2D 纹理坐标 1:1 对齐。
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

/**
 * 3D 四次半月板高度场 + 严格 Snell 折射 + 5 通道 Cauchy 连续色散 + 速度流变剪切
 * + Schlick 菲涅耳双弧高光 + 解析悬浮投影片元着色器（GLSL ES 3.00）。
 */
export const LIQUID_GLASS_FRAGMENT_SHADER = `#version 300 es
precision highp float;

in vec2 vUv;
out vec4 fragColor;

uniform sampler2D uSceneInactive;
uniform sampler2D uSceneActive;

uniform vec2 uCanvasSize;
uniform vec2 uDropletCenter;
uniform vec2 uDropletHalfSize;
uniform float uCornerRadius;
uniform vec4 uHighlightRect;
uniform float uHighlightMix;

uniform float uAlpha;
uniform float uLift;
uniform float uMotionEnergy;
uniform vec2 uVelocityNorm;
uniform float uIntensityScale;

uniform float uIsDark;
uniform float uIsVdsf;
uniform vec3 uAccentRgb;
uniform float uBevelRatio;
uniform float uGlassThickness;
uniform float uDomeMagnify;
uniform float uDispersionGain;

float sdRoundedBox(vec2 p, vec2 b, float r) {
  vec2 q = abs(p) - b + vec2(r);
  return min(max(q.x, q.y), 0.0) + length(max(q, 0.0)) - r;
}

vec2 calcSdfNormal(vec2 p, vec2 b, float r) {
  const float eps = 0.75;
  float dx = sdRoundedBox(p + vec2(eps, 0.0), b, r) - sdRoundedBox(p - vec2(eps, 0.0), b, r);
  float dy = sdRoundedBox(p + vec2(0.0, eps), b, r) - sdRoundedBox(p - vec2(0.0, eps), b, r);
  vec2 g = vec2(dx, dy);
  float len = length(g);
  return len > 1e-4 ? g / len : vec2(0.0, -1.0);
}

vec3 sampleDualScene(vec2 samplePx) {
  vec2 uv = clamp(samplePx / uCanvasSize, vec2(0.001), vec2(0.999));
  vec3 colInact = texture(uSceneInactive, uv).rgb;
  if (uHighlightRect.z <= 0.5 || uHighlightRect.w <= 0.5 || uHighlightMix <= 0.001) {
    return colInact;
  }
  vec2 hCenter = uHighlightRect.xy + uHighlightRect.zw * 0.5;
  vec2 hHalf = uHighlightRect.zw * 0.5;
  vec2 q = abs(samplePx - hCenter) - hHalf;
  float boxDist = max(q.x, q.y);
  float inHighlight = 1.0 - smoothstep(-1.0, 1.5, boxDist);
  vec3 colAct = texture(uSceneActive, uv).rgb;
  return mix(colInact, colAct, inHighlight * uHighlightMix);
}

vec2 snellOffsetPx(vec3 N, float ior, float thicknessPx) {
  vec3 I = vec3(0.0, 0.0, -1.0);
  vec3 T = refract(I, N, 1.0 / ior);
  float denom = max(-T.z, 0.28);
  return (T.xy / denom) * thicknessPx;
}

vec3 adjustVibrance(vec3 col, float satBoost) {
  float luma = dot(col, vec3(0.2126, 0.7152, 0.0722));
  return clamp(mix(vec3(luma), col, satBoost), 0.0, 1.0);
}

void main() {
  if (uAlpha <= 0.001) {
    discard;
  }

  vec2 fragPx = vUv * uCanvasSize;
  vec2 p = fragPx - uDropletCenter;
  vec2 halfSize = max(uDropletHalfSize, vec2(4.0));
  float radius = clamp(uCornerRadius, 1.0, min(halfSize.x, halfSize.y));

  float d = sdRoundedBox(p, halfSize, radius);

  // 落位平滑光学包络：浮起或运动期维持 1.0 完整光学折射，回落静止阶段连续退火至 0.0 消除落位光学断崖
  float settleEnv = smoothstep(0.0, 0.42, clamp(uLift + uMotionEnergy * 0.25, 0.0, 1.0));

  float shadowOffsetY = (2.8 + 3.4 * uLift) * settleEnv;
  float dShadow = sdRoundedBox(p - vec2(0.0, shadowOffsetY), halfSize * 0.985, radius * 0.985);
  float shadowDecay = mix(0.165, 0.118, clamp(uLift, 0.0, 1.0));
  float shadowBaseAlpha = mix(0.085, 0.36, uIsDark) * (0.45 + 0.55 * clamp(uLift, 0.0, 1.0)) * settleEnv;
  float outerShadowAlpha =
    exp(-max(dShadow, 0.0) * shadowDecay) * shadowBaseAlpha * smoothstep(-1.0, 1.25, d);
  float contactAo =
    exp(-max(d, 0.0) * 0.72) * mix(0.042, 0.16, uIsDark) * smoothstep(-0.75, 0.75, d) * settleEnv;
  float totalShadowA = clamp(outerShadowAlpha + contactAo, 0.0, 0.58);
  vec3 shadowRgb = mix(vec3(0.075, 0.105, 0.165), vec3(0.01, 0.012, 0.02), uIsDark);

  if (d > 26.0 && totalShadowA < 0.002) {
    discard;
  }

  float bodyMask = 1.0 - smoothstep(-0.75, 0.75, d);

  if (bodyMask <= 0.001) {
    float outA = totalShadowA * uAlpha;
    fragColor = vec4(shadowRgb * outA, outA);
    return;
  }

  float minHalf = min(halfSize.x, halfSize.y);
  float bevelW = clamp(minHalf * uBevelRatio, 9.5, 22.0);
  float inward = max(-d, 0.0);
  float t = clamp(inward / bevelW, 0.0, 1.0);
  float oneMinusT = 1.0 - t;
  float quartic = max(1.0 - pow(oneMinusT, 4.0), 0.025);
  float hBevel = sqrt(quartic);

  vec2 n2d = calcSdfNormal(p, halfSize, radius);
  float rimMask = smoothstep(1.0, 0.0, t);
  float slope = (t < 1.0) ? min((2.0 * pow(oneMinusT, 3.0)) / sqrt(quartic), 3.6) : 0.0;
  float bevelSteepness = (0.72 + 0.18 * uMotionEnergy) * uIntensityScale * settleEnv;

  vec2 rNorm = p / halfSize;
  float radial = length(rNorm);
  float domeMag = uDomeMagnify * (0.65 + 0.35 * clamp(uLift, 0.0, 1.0)) * uIntensityScale * settleEnv;
  vec2 domeTilt = rNorm * domeMag * (1.0 - 0.35 * smoothstep(0.65, 1.0, radial));

  vec3 N = normalize(vec3(n2d * (slope * bevelSteepness * rimMask) + domeTilt, 1.0));

  float speed = min(length(uVelocityNorm), 1.0);
  float effThickness =
    uGlassThickness * (0.38 + 0.62 * hBevel) * (0.78 + 0.22 * clamp(uLift, 0.0, 1.0)) * uIntensityScale * settleEnv;

  float dispSpan = (0.085 + 0.095 * speed + 0.055 * uIsVdsf) * uDispersionGain * uIntensityScale * settleEnv;
  float iorR = max(1.18, 1.52 - dispSpan * 1.00);
  float iorY = max(1.22, 1.52 - dispSpan * 0.48);
  float iorG = 1.52;
  float iorC = 1.52 + dispSpan * 0.56;
  float iorB = 1.52 + dispSpan * 1.18;

  vec2 velShear = uVelocityNorm * (speed * (3.6 + 4.4 * rimMask) * uDispersionGain * settleEnv);

  vec2 offR = snellOffsetPx(N, iorR, effThickness) + velShear * 0.85;
  vec2 offY = snellOffsetPx(N, iorY, effThickness) + velShear * 0.40;
  vec2 offG = snellOffsetPx(N, iorG, effThickness);
  vec2 offC = snellOffsetPx(N, iorC, effThickness) - velShear * 0.45;
  vec2 offB = snellOffsetPx(N, iorB, effThickness) - velShear * 0.95;

  vec2 magPull = -p * (domeMag * 0.82 * (1.0 - rimMask * 0.45));

  vec3 sR = sampleDualScene(fragPx + magPull + offR);
  vec3 sY = sampleDualScene(fragPx + magPull + offY);
  vec3 sG = sampleDualScene(fragPx + magPull + offG);
  vec3 sC = sampleDualScene(fragPx + magPull + offC);
  vec3 sB = sampleDualScene(fragPx + magPull + offB);

  vec3 refracted;
  refracted.r = sR.r * 0.62 + sY.r * 0.38;
  refracted.g = sY.g * 0.22 + sG.g * 0.56 + sC.g * 0.22;
  refracted.b = sC.b * 0.36 + sB.b * 0.64;

  refracted = adjustVibrance(refracted, mix(1.0, mix(1.10, 1.18, uIsDark), settleEnv));
  // 亮色态保持清透光学折射中心，避免过曝成不透明纯白块；暗色态适度提亮保持水晶通透感
  refracted = mix(refracted, refracted * 0.992 + vec3(0.006, 0.010, 0.015), (1.0 - uIsDark) * 0.48 * settleEnv);
  refracted = mix(refracted, refracted * 1.06 + vec3(0.018), uIsDark * settleEnv);

  vec3 V = vec3(0.0, 0.0, 1.0);
  float cosTheta = clamp(dot(N, V), 0.0, 1.0);
  float fresnel = 0.04 + 0.96 * pow(1.0 - cosTheta, 3.8);

  float lightShift = clamp(uVelocityNorm.x * 0.35, -0.35, 0.35);
  vec3 L1 = normalize(vec3(-0.28 + lightShift, -0.82, 0.50));
  vec3 L2 = normalize(vec3(0.26 - lightShift, 0.78, 0.56));
  vec3 H1 = normalize(L1 + V);
  vec3 H2 = normalize(L2 + V);

  float specSharp1 = pow(max(dot(N, H1), 0.0), 52.0);
  float specBroad1 = pow(max(dot(N, H1), 0.0), 14.0);
  float specSharp2 = pow(max(dot(N, H2), 0.0), 40.0);
  float specBroad2 = pow(max(dot(N, H2), 0.0), 16.0);

  // 高光收敛至半月板倒角弧边，中心文字区保持澄澈无白雾遮挡
  float specStrength = mix(0.54, 0.52, uIsDark) * uIntensityScale * settleEnv;
  vec3 specular = vec3(1.0) * (
    (specSharp1 * 0.88 + specBroad1 * 0.16) +
    (specSharp2 * 0.48 + specBroad2 * 0.10)
  ) * specStrength * (0.08 + 0.92 * rimMask);

  float rimRing = smoothstep(-3.2, -1.0, d) * (1.0 - smoothstep(-0.85, 0.1, d));
  vec3 lightRimTint = mix(vec3(1.0), uAccentRgb, 0.10);
  vec3 rimHighlightCol = mix(
    mix(lightRimTint, vec3(1.0), uIsDark),
    mix(vec3(1.0), uAccentRgb, 0.22),
    uIsVdsf
  );
  vec3 fresnelRim = rimHighlightCol * fresnel * mix(0.36, 0.54, uIsDark) * uIntensityScale * settleEnv;

  float thinOuterContour = exp(-pow((d + 0.85) / 0.85, 2.0)) * settleEnv;
  vec3 glassCol =
    refracted + specular + fresnelRim + rimHighlightCol * (rimRing * mix(0.36, 0.34, uIsDark) * settleEnv);
  glassCol = mix(glassCol, glassCol * mix(0.90, 0.86, uIsDark), thinOuterContour * mix(0.36, 0.18, uIsDark));

  if (uIsVdsf > 0.5) {
    float sideSign = smoothstep(-0.6, 0.6, n2d.x);
    vec3 neonTint = mix(vec3(0.13, 0.83, 0.93), vec3(0.91, 0.47, 0.98), sideSign);
    glassCol += neonTint * (rimRing * 0.26 + fresnel * 0.14) * settleEnv;
  }

  glassCol = clamp(glassCol, 0.0, 1.0);

  float finalA = clamp(max(bodyMask, totalShadowA), 0.0, 1.0) * uAlpha;
  vec3 finalRgb = mix(shadowRgb, glassCol, bodyMask);
  fragColor = vec4(finalRgb * finalA, finalA);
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

export function setUnpackPremultiplyAlphaFalse(gl: WebGL2RenderingContext): void {
  if (
    typeof gl.pixelStorei === 'function' &&
    typeof gl.UNPACK_PREMULTIPLY_ALPHA_WEBGL === 'number'
  ) {
    gl.pixelStorei(gl.UNPACK_PREMULTIPLY_ALPHA_WEBGL, false);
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
