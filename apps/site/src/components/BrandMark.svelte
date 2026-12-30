<script lang="ts">
interface Props {
  size?: number;
  className?: string;
}

let { size = 30, className = '' }: Props = $props();
</script>

<!-- 单一模块化的品牌标识组件，后续可直接替换为 W40 新版 BrandMark SVG 资产 -->
<svg
  width={size}
  height={size}
  viewBox="0 0 36 36"
  fill="none"
  aria-hidden="true"
  class={['shrink-0', className]}
>
  <rect
    x="2"
    y="2"
    width="32"
    height="32"
    rx="9"
    fill="#181f33"
    stroke="#2c3756"
    stroke-width="1.5"
  />
  <circle cx="18" cy="21" r="7.5" stroke="#eef2ff" stroke-width="1.6" />
  <circle cx="18" cy="21" r="3" fill="#222b45" stroke="#f59e0b" stroke-width="1.3" />
  <circle cx="18" cy="9.5" r="2.6" stroke="#98a6c7" stroke-width="1.4" />
  <circle cx="27.5" cy="8.5" r="2.2" fill="#38bdf8" />
</svg>
