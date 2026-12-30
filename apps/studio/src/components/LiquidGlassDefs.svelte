<script lang="ts">
import { getDisplacementMapDataUrl, resolveOpticalFilterParams } from '../lib/liquid-optics';
import { glassStore } from '../lib/stores';

// 程序化生成超椭圆胶囊法线位移图（LRU 缓存，零外部资产，100% 合规于现有 CSP `img-src data:`）。
let capsuleRestMap = $derived(
  getDisplacementMapDataUrl({
    width: 144,
    height: 44,
    cornerRadius: 22,
    bevelRatio: 0.34,
    lensMagnify: 0,
  }),
);

let capsuleActiveMap = $derived(
  getDisplacementMapDataUrl({
    width: 144,
    height: 44,
    cornerRadius: 22,
    bevelRatio: 0.38,
    lensMagnify: 0.13,
  }),
);

let loupeMap = $derived(
  getDisplacementMapDataUrl({
    width: 160,
    height: 88,
    cornerRadius: 28,
    bevelRatio: 0.35,
    lensMagnify: 0.11,
  }),
);

let restParams = $derived(
  resolveOpticalFilterParams({
    mode: glassStore.mode,
    intensity: glassStore.intensity,
    motion: 0,
    variant: 'capsule',
  }),
);

let activeParams = $derived(
  resolveOpticalFilterParams({
    mode: glassStore.mode,
    intensity: glassStore.intensity,
    motion: 1,
    variant: 'capsule',
  }),
);

let loupeParams = $derived(
  resolveOpticalFilterParams({
    mode: glassStore.mode,
    intensity: glassStore.intensity,
    motion: 0.55,
    variant: 'loupe',
  }),
);
</script>

<!--
  零占位程序化超椭圆光学折射 SVG 滤镜组（macOS 26/27 WKWebView & Chromium 双端 2x Retina 像素级生效）。
  重要规范：
  1. 绝不设 `width="0" height="0"` 或 `opacity: 0`（WebKit 会跳过 `<defs>` 内 `feImage` 数据 URI 解码），
     改为屏幕外 `1px x 1px` 隐藏定位；
  2. 采用默认 primitiveUnits="userSpaceOnUse" 配合 feImage 100% 边界，确保 feDisplacementMap
     的 scale 严格以 CSS px 解释（避免 objectBoundingBox 下 scale>1 触发数千像素溢出与 RGB 噪点）。
  - `#mm3a-lens-capsule`：滑块静息态（1-pass 轻柔边缘折光）；
  - `#mm3a-lens-capsule-active`：滑块滑动/拖动瞬间（3-pass RGB 棱镜色散 R=1.14x / G=1.0x / B=0.86x + 高幅 Snell 折射）；
  - `#mm3a-lens-loupe`：光学实验室可拖曳透镜（实时响应三档强度阶梯跃变）。
-->
<svg
  class="lg-defs-svg"
  width="1"
  height="1"
  aria-hidden="true"
  focusable="false"
>
  <defs>
    <filter
      id="mm3a-lens-capsule"
      filterUnits="objectBoundingBox"
      x="-8%"
      y="-12%"
      width="116%"
      height="124%"
      color-interpolation-filters="sRGB"
    >
      <feImage
        href={capsuleRestMap.dataUrl}
        x="0%"
        y="0%"
        width="100%"
        height="100%"
        preserveAspectRatio="none"
        result="dispMap"
      />
      <feDisplacementMap
        in="SourceGraphic"
        in2="dispMap"
        scale={restParams.scaleBase}
        xChannelSelector="R"
        yChannelSelector="G"
      />
    </filter>

    <filter
      id="mm3a-lens-capsule-active"
      filterUnits="objectBoundingBox"
      x="-12%"
      y="-16%"
      width="124%"
      height="132%"
      color-interpolation-filters="sRGB"
    >
      <feImage
        href={capsuleActiveMap.dataUrl}
        x="0%"
        y="0%"
        width="100%"
        height="100%"
        preserveAspectRatio="none"
        result="dispMap"
      />
      <feDisplacementMap
        in="SourceGraphic"
        in2="dispMap"
        scale={activeParams.scaleR}
        xChannelSelector="R"
        yChannelSelector="G"
        result="rDisp"
      />
      <feColorMatrix
        in="rDisp"
        type="matrix"
        values="1 0 0 0 0  0 0 0 0 0  0 0 0 0 0  0 0 0 1 0"
        result="rChan"
      />
      <feDisplacementMap
        in="SourceGraphic"
        in2="dispMap"
        scale={activeParams.scaleG}
        xChannelSelector="R"
        yChannelSelector="G"
        result="gDisp"
      />
      <feColorMatrix
        in="gDisp"
        type="matrix"
        values="0 0 0 0 0  0 1 0 0 0  0 0 0 0 0  0 0 0 1 0"
        result="gChan"
      />
      <feDisplacementMap
        in="SourceGraphic"
        in2="dispMap"
        scale={activeParams.scaleB}
        xChannelSelector="R"
        yChannelSelector="G"
        result="bDisp"
      />
      <feColorMatrix
        in="bDisp"
        type="matrix"
        values="0 0 0 0 0  0 0 0 0 0  0 0 1 0 0  0 0 0 1 0"
        result="bChan"
      />
      <feBlend in="rChan" in2="gChan" mode="screen" result="rg" />
      <feBlend in="rg" in2="bChan" mode="screen" result="rgb" />
      <feComposite in="rgb" in2="gDisp" operator="in" />
    </filter>

    <filter
      id="mm3a-lens-loupe"
      filterUnits="objectBoundingBox"
      x="-10%"
      y="-14%"
      width="120%"
      height="128%"
      color-interpolation-filters="sRGB"
    >
      <feImage
        href={loupeMap.dataUrl}
        x="0%"
        y="0%"
        width="100%"
        height="100%"
        preserveAspectRatio="none"
        result="dispMap"
      />
      <feDisplacementMap
        in="SourceGraphic"
        in2="dispMap"
        scale={loupeParams.scaleR}
        xChannelSelector="R"
        yChannelSelector="G"
        result="rDisp"
      />
      <feColorMatrix
        in="rDisp"
        type="matrix"
        values="1 0 0 0 0  0 0 0 0 0  0 0 0 0 0  0 0 0 1 0"
        result="rChan"
      />
      <feDisplacementMap
        in="SourceGraphic"
        in2="dispMap"
        scale={loupeParams.scaleG}
        xChannelSelector="R"
        yChannelSelector="G"
        result="gDisp"
      />
      <feColorMatrix
        in="gDisp"
        type="matrix"
        values="0 0 0 0 0  0 1 0 0 0  0 0 0 0 0  0 0 0 1 0"
        result="gChan"
      />
      <feDisplacementMap
        in="SourceGraphic"
        in2="dispMap"
        scale={loupeParams.scaleB}
        xChannelSelector="R"
        yChannelSelector="G"
        result="bDisp"
      />
      <feColorMatrix
        in="bDisp"
        type="matrix"
        values="0 0 0 0 0  0 0 0 0 0  0 0 1 0 0  0 0 0 1 0"
        result="bChan"
      />
      <feBlend in="rChan" in2="gChan" mode="screen" result="rg" />
      <feBlend in="rg" in2="bChan" mode="screen" result="rgb" />
      <feComposite in="rgb" in2="gDisp" operator="in" />
    </filter>
  </defs>
</svg>

<style>
  .lg-defs-svg {
    position: fixed;
    left: -9999px;
    top: -9999px;
    width: 1px;
    height: 1px;
    overflow: hidden;
    pointer-events: none;
  }
</style>
