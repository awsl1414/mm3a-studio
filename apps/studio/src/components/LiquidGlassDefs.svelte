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
    bevelRatio: 0.35,
    lensMagnify: 0.09,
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
  - `#mm3a-lens-capsule`：滑块静息态（柔和/均衡走 1-pass 零开销，通透档启用 3-pass RGB 微色散）；
  - `#mm3a-lens-capsule-active`：滑块滑动/拖动瞬间（3-pass RGB 棱镜色散 + 高幅 Snell 边缘折射）；
  - `#mm3a-lens-loupe`：光学实验室可拖曳透镜（实时响应三档强度阶梯跃变）；
  - `#mm3a-liquid-refract`：向后兼容轻量折射别名。
-->
<svg
  class="pointer-events-none fixed h-0 w-0 overflow-hidden opacity-0"
  width="0"
  height="0"
  aria-hidden="true"
  focusable="false"
>
  <defs>
    <filter
      id="mm3a-lens-capsule"
      x="-10%"
      y="-14%"
      width="120%"
      height="128%"
      color-interpolation-filters="sRGB"
      primitiveUnits="objectBoundingBox"
    >
      <feImage
        href={capsuleRestMap.dataUrl}
        x="0"
        y="0"
        width="1"
        height="1"
        preserveAspectRatio="none"
        result="dispMap"
      />
      {#if restParams.useRgbDispersion}
        <feDisplacementMap
          in="SourceGraphic"
          in2="dispMap"
          scale={restParams.scaleR}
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
          scale={restParams.scaleG}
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
          scale={restParams.scaleB}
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
        <feBlend in="rg" in2="bChan" mode="screen" />
      {:else}
        <feDisplacementMap
          in="SourceGraphic"
          in2="dispMap"
          scale={restParams.scaleBase}
          xChannelSelector="R"
          yChannelSelector="G"
        />
      {/if}
    </filter>

    <filter
      id="mm3a-lens-capsule-active"
      x="-12%"
      y="-18%"
      width="124%"
      height="136%"
      color-interpolation-filters="sRGB"
      primitiveUnits="objectBoundingBox"
    >
      <feImage
        href={capsuleActiveMap.dataUrl}
        x="0"
        y="0"
        width="1"
        height="1"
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
      <feBlend in="rg" in2="bChan" mode="screen" />
    </filter>

    <filter
      id="mm3a-lens-loupe"
      x="-12%"
      y="-16%"
      width="124%"
      height="132%"
      color-interpolation-filters="sRGB"
      primitiveUnits="objectBoundingBox"
    >
      <feImage
        href={loupeMap.dataUrl}
        x="0"
        y="0"
        width="1"
        height="1"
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
      <feBlend in="rg" in2="bChan" mode="screen" />
    </filter>

    <filter
      id="mm3a-liquid-refract"
      x="-8%"
      y="-8%"
      width="116%"
      height="116%"
      color-interpolation-filters="sRGB"
      primitiveUnits="objectBoundingBox"
    >
      <feImage
        href={capsuleRestMap.dataUrl}
        x="0"
        y="0"
        width="1"
        height="1"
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
  </defs>
</svg>
