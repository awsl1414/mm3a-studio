import type { PropArtworkId } from './types';

export interface SvgGradientStop {
  readonly offset: string;
  readonly color: string;
  readonly opacity?: number;
}

export interface SvgLinearGradSpec {
  readonly idSuffix: string;
  readonly x1: string;
  readonly y1: string;
  readonly x2: string;
  readonly y2: string;
  readonly stops: readonly SvgGradientStop[];
}

export interface SvgRadialGradSpec {
  readonly idSuffix: string;
  readonly cx: string;
  readonly cy: string;
  readonly r: string;
  readonly stops: readonly SvgGradientStop[];
}

export type SvgPrimitive =
  | {
      readonly tag: 'rect';
      readonly x: number;
      readonly y: number;
      readonly width: number;
      readonly height: number;
      readonly rx?: number;
      readonly fill?: string;
      readonly stroke?: string;
      readonly strokeWidth?: number;
      readonly opacity?: number;
      readonly transform?: string;
    }
  | {
      readonly tag: 'circle';
      readonly cx: number;
      readonly cy: number;
      readonly r: number;
      readonly fill?: string;
      readonly stroke?: string;
      readonly strokeWidth?: number;
      readonly strokeDasharray?: string;
      readonly opacity?: number;
    }
  | {
      readonly tag: 'ellipse';
      readonly cx: number;
      readonly cy: number;
      readonly rx: number;
      readonly ry: number;
      readonly fill?: string;
      readonly stroke?: string;
      readonly strokeWidth?: number;
      readonly opacity?: number;
      readonly transform?: string;
    }
  | {
      readonly tag: 'path';
      readonly d: string;
      readonly fill?: string;
      readonly stroke?: string;
      readonly strokeWidth?: number;
      readonly strokeLinecap?: 'round' | 'butt' | 'square';
      readonly strokeLinejoin?: 'round' | 'miter' | 'bevel';
      readonly strokeDasharray?: string;
      readonly opacity?: number;
      readonly transform?: string;
    }
  | {
      readonly tag: 'polygon';
      readonly points: string;
      readonly fill?: string;
      readonly stroke?: string;
      readonly strokeWidth?: number;
      readonly opacity?: number;
    }
  | {
      readonly tag: 'line';
      readonly x1: number;
      readonly y1: number;
      readonly x2: number;
      readonly y2: number;
      readonly stroke: string;
      readonly strokeWidth?: number;
      readonly strokeLinecap?: 'round' | 'butt' | 'square';
      readonly opacity?: number;
    };

export interface PropArtworkSpec {
  readonly id: PropArtworkId;
  readonly viewBox: string;
  readonly linearGradients?: readonly SvgLinearGradSpec[];
  readonly radialGradients?: readonly SvgRadialGradSpec[];
  readonly shapes: readonly SvgPrimitive[];
}

/** 将声明式渐变引用 `grad:<suffix>` 绑定到当前道具唯一 SVG ID 作用域，防止多道具 ID 冲突。 */
export function resolveArtworkPaint(paint: string | undefined, gid: string): string | undefined {
  if (!paint) return undefined;
  if (paint.startsWith('grad:')) {
    return `url(#${gid}-${paint.slice(5)})`;
  }
  return paint;
}

/**
 * 全部 15 个节日专属精绘互动道具矢量艺术库（22 种独立造型，零通用图标复用，零 SVG 滤镜模糊）。
 */
export const PROP_ARTWORK_CATALOG: Readonly<Record<PropArtworkId, PropArtworkSpec>> = {
  // 1. 春节 · 烫金福字红包
  'fu-red-packet': {
    id: 'fu-red-packet',
    viewBox: '0 0 48 48',
    linearGradients: [
      {
        idSuffix: 'body',
        x1: '0%',
        y1: '0%',
        x2: '100%',
        y2: '100%',
        stops: [
          { offset: '0%', color: '#f43f5e' },
          { offset: '55%', color: '#dc2626' },
          { offset: '100%', color: '#881337' },
        ],
      },
      {
        idSuffix: 'gold',
        x1: '0%',
        y1: '0%',
        x2: '100%',
        y2: '100%',
        stops: [
          { offset: '0%', color: '#fef9c3' },
          { offset: '52%', color: '#facc15' },
          { offset: '100%', color: '#b45309' },
        ],
      },
    ],
    shapes: [
      {
        tag: 'rect',
        x: 10,
        y: 6,
        width: 28,
        height: 34,
        rx: 5,
        fill: 'grad:body',
        stroke: 'grad:gold',
        strokeWidth: 1.2,
      },
      { tag: 'path', d: 'M10 15 Q24 24 38 15 L38 12 Q24 20.5 10 12 Z', fill: 'grad:gold' },
      {
        tag: 'rect',
        x: 17.5,
        y: 17.5,
        width: 13,
        height: 13,
        rx: 1.5,
        fill: 'grad:gold',
        transform: 'rotate(45 24 24)',
      },
      {
        tag: 'rect',
        x: 19.6,
        y: 19.6,
        width: 8.8,
        height: 8.8,
        rx: 1,
        fill: '#b91c1c',
        transform: 'rotate(45 24 24)',
      },
      {
        tag: 'path',
        d: 'M22 21 H26 M24 21 V27 M21.5 24.5 H26.5',
        stroke: '#fef08a',
        strokeWidth: 1.5,
        strokeLinecap: 'round',
      },
      {
        tag: 'line',
        x1: 24,
        y1: 40,
        x2: 24,
        y2: 45,
        stroke: '#f59e0b',
        strokeWidth: 2,
        strokeLinecap: 'round',
      },
      {
        tag: 'rect',
        x: 13,
        y: 8.5,
        width: 8,
        height: 1.8,
        rx: 0.9,
        fill: '#ffffff',
        opacity: 0.42,
      },
    ],
  },

  // 1b. 春节 · 流苏宫灯
  'palace-lantern': {
    id: 'palace-lantern',
    viewBox: '0 0 48 48',
    radialGradients: [
      {
        idSuffix: 'glow',
        cx: '45%',
        cy: '40%',
        r: '62%',
        stops: [
          { offset: '0%', color: '#fef08a' },
          { offset: '55%', color: '#ef4444' },
          { offset: '100%', color: '#991b1b' },
        ],
      },
    ],
    shapes: [
      {
        tag: 'line',
        x1: 24,
        y1: 3,
        x2: 24,
        y2: 9,
        stroke: '#fbbf24',
        strokeWidth: 2,
        strokeLinecap: 'round',
      },
      { tag: 'rect', x: 16, y: 8, width: 16, height: 3.6, rx: 1.6, fill: '#f59e0b' },
      {
        tag: 'path',
        d: 'M15 11.6 L11 22 L15 33.4 H33 L37 22 L33 11.6 Z',
        fill: 'grad:glow',
        stroke: '#fbbf24',
        strokeWidth: 1.2,
      },
      {
        tag: 'line',
        x1: 24,
        y1: 11.6,
        x2: 24,
        y2: 33.4,
        stroke: '#fde047',
        strokeWidth: 1,
        opacity: 0.7,
      },
      { tag: 'rect', x: 16.5, y: 33, width: 15, height: 3.4, rx: 1.5, fill: '#f59e0b' },
      {
        tag: 'path',
        d: 'M21 36.4 L19.5 44 M24 36.4 V45 M27 36.4 L28.5 44',
        stroke: '#fbbf24',
        strokeWidth: 1.6,
        strokeLinecap: 'round',
      },
    ],
  },

  // 2. 元宵节 · 暖光孔明灯
  'kongming-lantern': {
    id: 'kongming-lantern',
    viewBox: '0 0 48 48',
    radialGradients: [
      {
        idSuffix: 'core',
        cx: '50%',
        cy: '68%',
        r: '65%',
        stops: [
          { offset: '0%', color: '#fef9c3' },
          { offset: '42%', color: '#fbbf24' },
          { offset: '78%', color: '#ea580c' },
          { offset: '100%', color: '#9a3412' },
        ],
      },
    ],
    shapes: [
      {
        tag: 'path',
        d: 'M11 17 Q24 4 37 17 L33 36 Q24 38.5 15 36 Z',
        fill: 'grad:core',
        stroke: '#fde68a',
        strokeWidth: 1.1,
      },
      {
        tag: 'path',
        d: 'M17 12 Q24 22 18 36 M31 12 Q24 22 30 36',
        fill: 'none',
        stroke: '#fef08a',
        strokeWidth: 0.9,
        opacity: 0.45,
      },
      {
        tag: 'ellipse',
        cx: 24,
        cy: 36.2,
        rx: 9,
        ry: 2.3,
        fill: '#7c2d12',
        stroke: '#fbbf24',
        strokeWidth: 1,
      },
      { tag: 'ellipse', cx: 24, cy: 35.2, rx: 3.4, ry: 4.5, fill: '#fef9c3' },
      { tag: 'circle', cx: 24, cy: 35.4, r: 1.6, fill: '#ffffff' },
      { tag: 'ellipse', cx: 18, cy: 19, rx: 2.4, ry: 4.8, fill: '#ffffff', opacity: 0.25 },
    ],
  },

  // 3. 中秋节 · 玉兔月饼礼盒
  'mooncake-box': {
    id: 'mooncake-box',
    viewBox: '0 0 48 48',
    radialGradients: [
      {
        idSuffix: 'cake',
        cx: '38%',
        cy: '34%',
        r: '68%',
        stops: [
          { offset: '0%', color: '#fef08a' },
          { offset: '55%', color: '#f59e0b' },
          { offset: '100%', color: '#92400e' },
        ],
      },
    ],
    shapes: [
      {
        tag: 'circle',
        cx: 24,
        cy: 24,
        r: 16.5,
        fill: 'grad:cake',
        stroke: '#fef3c7',
        strokeWidth: 2,
        strokeDasharray: '4.5 2.5',
      },
      {
        tag: 'circle',
        cx: 24,
        cy: 24,
        r: 12.2,
        fill: 'none',
        stroke: '#78350f',
        strokeWidth: 1.2,
        opacity: 0.55,
      },
      { tag: 'path', d: 'M27 16 A8 8 0 1 0 27 32 A6 6 0 1 1 27 16 Z', fill: '#fef9c3' },
      { tag: 'ellipse', cx: 28.5, cy: 25, rx: 3.2, ry: 2.4, fill: '#fef9c3' },
      {
        tag: 'ellipse',
        cx: 26.8,
        cy: 21.6,
        rx: 0.9,
        ry: 2.5,
        fill: '#fef9c3',
        transform: 'rotate(-18 26.8 21.6)',
      },
      {
        tag: 'ellipse',
        cx: 28.8,
        cy: 21.4,
        rx: 0.9,
        ry: 2.4,
        fill: '#fef9c3',
        transform: 'rotate(8 28.8 21.4)',
      },
    ],
  },

  // 4. 七夕节 · 银羽折纸喜鹊
  'origami-magpie': {
    id: 'origami-magpie',
    viewBox: '0 0 48 48',
    linearGradients: [
      {
        idSuffix: 'wing',
        x1: '0%',
        y1: '0%',
        x2: '100%',
        y2: '100%',
        stops: [
          { offset: '0%', color: '#f8fafc' },
          { offset: '55%', color: '#a5b4fc' },
          { offset: '100%', color: '#4f46e5' },
        ],
      },
    ],
    shapes: [
      { tag: 'polygon', points: '7,29 22,19 36,11 28,25', fill: 'grad:wing' },
      { tag: 'polygon', points: '22,19 41,21 29,28', fill: '#e0e7ff' },
      { tag: 'polygon', points: '17,24 27,25 22,38', fill: '#6366f1' },
      { tag: 'polygon', points: '36,11 43,13 38,16', fill: '#f472b6' },
      { tag: 'circle', cx: 35.5, cy: 13.8, r: 1.1, fill: '#1e1b4b' },
      {
        tag: 'polygon',
        points: '11,11 12.2,13.5 14.8,14.7 12.2,15.9 11,18.4 9.8,15.9 7.2,14.7 9.8,13.5',
        fill: '#fde047',
      },
    ],
  },

  // 4b. 七夕节 · 星河许愿瓶
  'star-wish-bottle': {
    id: 'star-wish-bottle',
    viewBox: '0 0 48 48',
    linearGradients: [
      {
        idSuffix: 'glass',
        x1: '0%',
        y1: '0%',
        x2: '100%',
        y2: '100%',
        stops: [
          { offset: '0%', color: '#c4b5fd', opacity: 0.92 },
          { offset: '55%', color: '#6366f1', opacity: 0.78 },
          { offset: '100%', color: '#ec4899', opacity: 0.88 },
        ],
      },
    ],
    shapes: [
      { tag: 'rect', x: 19, y: 7, width: 10, height: 5, rx: 1.5, fill: '#d97706' },
      { tag: 'rect', x: 18, y: 12, width: 12, height: 3.5, rx: 1.2, fill: '#e0e7ff' },
      {
        tag: 'path',
        d: 'M18 15.5 C12 20, 12 36, 17 40 H31 C36 36, 36 20, 30 15.5 Z',
        fill: 'grad:glass',
        stroke: '#e0e7ff',
        strokeWidth: 1.3,
      },
      {
        tag: 'polygon',
        points: '24,21 25.6,25 29.5,26.5 25.6,28 24,32 22.4,28 18.5,26.5 22.4,25',
        fill: '#fef08a',
      },
      { tag: 'circle', cx: 19.5, cy: 33.5, r: 1.5, fill: '#f9a8d4' },
      { tag: 'circle', cx: 29, cy: 22.5, r: 1.3, fill: '#7dd3fc' },
    ],
  },

  // 5. 端午节 · 丝线翡翠立体粽
  'emerald-zongzi': {
    id: 'emerald-zongzi',
    viewBox: '0 0 48 48',
    linearGradients: [
      {
        idSuffix: 'leaf',
        x1: '0%',
        y1: '0%',
        x2: '100%',
        y2: '100%',
        stops: [
          { offset: '0%', color: '#6ee7b7' },
          { offset: '55%', color: '#10b981' },
          { offset: '100%', color: '#065f46' },
        ],
      },
    ],
    shapes: [
      {
        tag: 'path',
        d: 'M24 7 C28 7, 40 29, 38.5 35 C37 40, 11 40, 9.5 35 C8 29, 20 7, 24 7 Z',
        fill: 'grad:leaf',
        stroke: '#a7f3d0',
        strokeWidth: 1.1,
      },
      { tag: 'path', d: 'M24 7 L29 38', stroke: '#047857', strokeWidth: 1.3, opacity: 0.55 },
      {
        tag: 'path',
        d: 'M13 31 Q24 25 36 30',
        fill: 'none',
        stroke: '#fef3c7',
        strokeWidth: 2.2,
        strokeLinecap: 'round',
      },
      {
        tag: 'path',
        d: 'M18 18 Q24 26 29 37',
        fill: 'none',
        stroke: '#f59e0b',
        strokeWidth: 1.8,
        strokeLinecap: 'round',
      },
      { tag: 'circle', cx: 23.5, cy: 27, r: 2.4, fill: '#fde68a' },
      {
        tag: 'path',
        d: 'M21 13 L15.5 24',
        stroke: '#d1fae5',
        strokeWidth: 1.6,
        strokeLinecap: 'round',
        opacity: 0.6,
      },
    ],
  },

  // 5b. 端午节 · 翠玉刺绣香囊
  'fragrant-sachet': {
    id: 'fragrant-sachet',
    viewBox: '0 0 48 48',
    linearGradients: [
      {
        idSuffix: 'silk',
        x1: '0%',
        y1: '0%',
        x2: '100%',
        y2: '100%',
        stops: [
          { offset: '0%', color: '#2dd4bf' },
          { offset: '55%', color: '#0d9488' },
          { offset: '100%', color: '#115e59' },
        ],
      },
    ],
    shapes: [
      {
        tag: 'line',
        x1: 24,
        y1: 4,
        x2: 24,
        y2: 11,
        stroke: '#fbbf24',
        strokeWidth: 1.8,
        strokeLinecap: 'round',
      },
      { tag: 'circle', cx: 24, cy: 11.5, r: 2.4, fill: '#ef4444' },
      {
        tag: 'path',
        d: 'M17 13 H31 L36 27 Q24 38 12 27 Z',
        fill: 'grad:silk',
        stroke: '#fde68a',
        strokeWidth: 1.2,
      },
      { tag: 'polygon', points: '24,18 28.5,24 24,30 19.5,24', fill: '#fde68a', opacity: 0.85 },
      {
        tag: 'path',
        d: 'M22 34 L20.5 43 M24 34.5 V44 M26 34 L27.5 43',
        stroke: '#f59e0b',
        strokeWidth: 1.6,
        strokeLinecap: 'round',
      },
    ],
  },

  // 6. 圣诞节 · 3D 丝带礼盒
  'ribbon-gift-box': {
    id: 'ribbon-gift-box',
    viewBox: '0 0 48 48',
    linearGradients: [
      {
        idSuffix: 'box',
        x1: '0%',
        y1: '0%',
        x2: '100%',
        y2: '100%',
        stops: [
          { offset: '0%', color: '#fb7185' },
          { offset: '60%', color: '#e11d48' },
          { offset: '100%', color: '#881337' },
        ],
      },
      {
        idSuffix: 'rib',
        x1: '0%',
        y1: '0%',
        x2: '100%',
        y2: '100%',
        stops: [
          { offset: '0%', color: '#fef9c3' },
          { offset: '55%', color: '#facc15' },
          { offset: '100%', color: '#d97706' },
        ],
      },
    ],
    shapes: [
      { tag: 'rect', x: 9, y: 20, width: 30, height: 21, rx: 4, fill: 'grad:box' },
      { tag: 'rect', x: 7, y: 14, width: 34, height: 7.5, rx: 2.5, fill: '#f43f5e' },
      { tag: 'rect', x: 21.2, y: 14, width: 5.6, height: 27, rx: 1, fill: 'grad:rib' },
      { tag: 'rect', x: 9, y: 28, width: 30, height: 4.5, fill: 'grad:rib', opacity: 0.92 },
      {
        tag: 'path',
        d: 'M24 14 C18 6, 10 8.5, 14.5 14 C17 15.5, 21 15, 24 14 Z',
        fill: 'grad:rib',
      },
      {
        tag: 'path',
        d: 'M24 14 C30 6, 38 8.5, 33.5 14 C31 15.5, 27 15, 24 14 Z',
        fill: 'grad:rib',
      },
      { tag: 'circle', cx: 24, cy: 14.2, r: 2.6, fill: '#fef9c3' },
      {
        tag: 'rect',
        x: 10.5,
        y: 15.4,
        width: 10,
        height: 1.8,
        rx: 0.9,
        fill: '#ffffff',
        opacity: 0.45,
      },
    ],
  },

  // 6b. 圣诞节 · 薄荷拐杖糖
  'candy-cane': {
    id: 'candy-cane',
    viewBox: '0 0 48 48',
    shapes: [
      {
        tag: 'path',
        d: 'M20 40 V17 C20 10, 32 10, 32 18',
        fill: 'none',
        stroke: '#f8fafc',
        strokeWidth: 7.5,
        strokeLinecap: 'round',
      },
      {
        tag: 'path',
        d: 'M20 40 V17 C20 10, 32 10, 32 18',
        fill: 'none',
        stroke: '#e11d48',
        strokeWidth: 7.5,
        strokeLinecap: 'round',
        strokeDasharray: '4.5 5.5',
      },
      {
        tag: 'path',
        d: 'M18.5 38 V17 C18.5 12, 27 11.5, 30 15',
        fill: 'none',
        stroke: '#ffffff',
        strokeWidth: 1.4,
        strokeLinecap: 'round',
        opacity: 0.65,
      },
      { tag: 'circle', cx: 20, cy: 25, r: 2.8, fill: '#10b981' },
      { tag: 'circle', cx: 22.8, cy: 25.5, r: 1.6, fill: '#fde047' },
    ],
  },

  // 7. 万圣夜 · 烛眼南瓜灯
  'jack-o-lantern': {
    id: 'jack-o-lantern',
    viewBox: '0 0 48 48',
    linearGradients: [
      {
        idSuffix: 'pk',
        x1: '0%',
        y1: '0%',
        x2: '100%',
        y2: '100%',
        stops: [
          { offset: '0%', color: '#fb923c' },
          { offset: '62%', color: '#ea580c' },
          { offset: '100%', color: '#7c3aed' },
        ],
      },
    ],
    shapes: [
      {
        tag: 'path',
        d: 'M24 13 C24 8.5, 27.5 6.5, 30 8.5',
        fill: 'none',
        stroke: '#34d399',
        strokeWidth: 3,
        strokeLinecap: 'round',
      },
      { tag: 'ellipse', cx: 16, cy: 27, rx: 8.5, ry: 11.5, fill: 'grad:pk' },
      { tag: 'ellipse', cx: 32, cy: 27, rx: 8.5, ry: 11.5, fill: 'grad:pk' },
      {
        tag: 'ellipse',
        cx: 24,
        cy: 27,
        rx: 8.6,
        ry: 12.6,
        fill: '#f97316',
        stroke: '#fdba74',
        strokeWidth: 0.9,
      },
      { tag: 'polygon', points: '17,23 21.5,25.5 17,27', fill: '#fef08a' },
      { tag: 'polygon', points: '31,23 26.5,25.5 31,27', fill: '#fef08a' },
      {
        tag: 'path',
        d: 'M17.5 31.5 L20.5 33.8 L24 31.8 L27.5 33.8 L30.5 31.5',
        fill: 'none',
        stroke: '#fef08a',
        strokeWidth: 2,
        strokeLinecap: 'round',
        strokeLinejoin: 'round',
      },
    ],
  },

  // 7b. 万圣夜 · 幽灵星糖
  'spectral-candy': {
    id: 'spectral-candy',
    viewBox: '0 0 48 48',
    linearGradients: [
      {
        idSuffix: 'wrap',
        x1: '0%',
        y1: '0%',
        x2: '100%',
        y2: '100%',
        stops: [
          { offset: '0%', color: '#c084fc' },
          { offset: '55%', color: '#7c3aed' },
          { offset: '100%', color: '#ea580c' },
        ],
      },
    ],
    shapes: [
      { tag: 'polygon', points: '7,15 16,22 11,30', fill: '#fb923c' },
      { tag: 'polygon', points: '41,33 32,26 37,18', fill: '#c084fc' },
      {
        tag: 'ellipse',
        cx: 24,
        cy: 24,
        rx: 11.5,
        ry: 8.8,
        fill: 'grad:wrap',
        transform: 'rotate(-24 24 24)',
      },
      {
        tag: 'path',
        d: 'M16 25 Q23 18 31 22',
        fill: 'none',
        stroke: '#fef08a',
        strokeWidth: 2.2,
        strokeLinecap: 'round',
      },
    ],
  },

  // 8. 元旦 · 烫金香槟礼炮
  'champagne-popper': {
    id: 'champagne-popper',
    viewBox: '0 0 48 48',
    linearGradients: [
      {
        idSuffix: 'cone',
        x1: '0%',
        y1: '100%',
        x2: '100%',
        y2: '0%',
        stops: [
          { offset: '0%', color: '#b45309' },
          { offset: '50%', color: '#f59e0b' },
          { offset: '100%', color: '#fef08a' },
        ],
      },
    ],
    shapes: [
      {
        tag: 'polygon',
        points: '11,39 20,16 34,30',
        fill: 'grad:cone',
        stroke: '#fef3c7',
        strokeWidth: 1.1,
      },
      {
        tag: 'ellipse',
        cx: 27,
        cy: 23,
        rx: 9.8,
        ry: 3.4,
        fill: '#fef9c3',
        transform: 'rotate(45 27 23)',
      },
      { tag: 'circle', cx: 34, cy: 12, r: 2.8, fill: '#fde047' },
      { tag: 'circle', cx: 40, cy: 18, r: 2.1, fill: '#7dd3fc' },
      {
        tag: 'polygon',
        points: '27,8 28.2,10.8 31,12 28.2,13.2 27,16 25.8,13.2 23,12 25.8,10.8',
        fill: '#fef08a',
      },
    ],
  },

  // 9. 国庆节 · 金秋礼花星徽
  'golden-firework-emblem': {
    id: 'golden-firework-emblem',
    viewBox: '0 0 48 48',
    linearGradients: [
      {
        idSuffix: 'emblem',
        x1: '0%',
        y1: '0%',
        x2: '100%',
        y2: '100%',
        stops: [
          { offset: '0%', color: '#fef08a' },
          { offset: '52%', color: '#f59e0b' },
          { offset: '100%', color: '#dc2626' },
        ],
      },
    ],
    shapes: [
      {
        tag: 'circle',
        cx: 24,
        cy: 24,
        r: 16,
        fill: '#b91c1c',
        stroke: '#fde047',
        strokeWidth: 1.8,
      },
      {
        tag: 'polygon',
        points:
          '24,10 27.6,19.4 37.6,20 29.6,26.2 32.4,36 24,30.2 15.6,36 18.4,26.2 10.4,20 20.4,19.4',
        fill: 'grad:emblem',
      },
      { tag: 'circle', cx: 24, cy: 24, r: 3.4, fill: '#fef9c3' },
    ],
  },

  // 9b. 国庆节 · 金秋红枫挂饰
  'autumn-maple-charm': {
    id: 'autumn-maple-charm',
    viewBox: '0 0 48 48',
    linearGradients: [
      {
        idSuffix: 'maple',
        x1: '0%',
        y1: '0%',
        x2: '100%',
        y2: '100%',
        stops: [
          { offset: '0%', color: '#fde047' },
          { offset: '45%', color: '#f97316' },
          { offset: '100%', color: '#dc2626' },
        ],
      },
    ],
    shapes: [
      {
        tag: 'path',
        d: 'M24 7 L27.5 17 L36 14 L32 23 L40 26 L30 31 L32 37 L24 33 L16 37 L18 31 L8 26 L16 23 L12 14 L20.5 17 Z',
        fill: 'grad:maple',
        stroke: '#fef08a',
        strokeWidth: 1,
      },
      {
        tag: 'path',
        d: 'M24 12 V32 M24 23 L15 20 M24 23 L33 20',
        fill: 'none',
        stroke: '#fef9c3',
        strokeWidth: 1.1,
        strokeLinecap: 'round',
        opacity: 0.72,
      },
      {
        tag: 'line',
        x1: 24,
        y1: 33,
        x2: 24,
        y2: 43,
        stroke: '#b45309',
        strokeWidth: 2,
        strokeLinecap: 'round',
      },
      { tag: 'circle', cx: 24, cy: 23, r: 1.8, fill: '#fef9c3', opacity: 0.85 },
    ],
  },

  // 10. 情人节 · 火漆黑胶情书
  'wax-love-letter': {
    id: 'wax-love-letter',
    viewBox: '0 0 48 48',
    linearGradients: [
      {
        idSuffix: 'env',
        x1: '0%',
        y1: '0%',
        x2: '100%',
        y2: '100%',
        stops: [
          { offset: '0%', color: '#fff1f2' },
          { offset: '60%', color: '#fecdd3' },
          { offset: '100%', color: '#fda4af' },
        ],
      },
    ],
    shapes: [
      {
        tag: 'rect',
        x: 7,
        y: 12,
        width: 34,
        height: 24,
        rx: 4,
        fill: 'grad:env',
        stroke: '#f43f5e',
        strokeWidth: 1.3,
      },
      {
        tag: 'path',
        d: 'M8 14 L24 26 L40 14',
        fill: 'none',
        stroke: '#e11d48',
        strokeWidth: 1.4,
        strokeLinejoin: 'round',
      },
      {
        tag: 'circle',
        cx: 24,
        cy: 25,
        r: 5.8,
        fill: '#be123c',
        stroke: '#fde68a',
        strokeWidth: 1.1,
      },
      {
        tag: 'path',
        d: 'M24 28.2 C21 26, 20.4 23.6, 21.8 22.4 C22.8 21.6, 23.7 22.2, 24 23 C24.3 22.2, 25.2 21.6, 26.2 22.4 C27.6 23.6, 27 26, 24 28.2 Z',
        fill: '#fef9c3',
      },
    ],
  },

  // 11. 520 告白日 · 虹彩玻璃心棱镜
  'glass-heart-prism': {
    id: 'glass-heart-prism',
    viewBox: '0 0 48 48',
    linearGradients: [
      {
        idSuffix: 'prism',
        x1: '0%',
        y1: '0%',
        x2: '100%',
        y2: '100%',
        stops: [
          { offset: '0%', color: '#67e8f9' },
          { offset: '48%', color: '#f472b6' },
          { offset: '100%', color: '#a855f7' },
        ],
      },
    ],
    shapes: [
      {
        tag: 'path',
        d: 'M24 40 L9 24 L15 11 L24 16 L33 11 L39 24 Z',
        fill: 'grad:prism',
        stroke: '#e0f2fe',
        strokeWidth: 1.4,
      },
      {
        tag: 'path',
        d: 'M24 16 V40 M9 24 L24 26 L39 24 M15 11 L24 26 L33 11',
        fill: 'none',
        stroke: '#ffffff',
        strokeWidth: 1,
        opacity: 0.6,
      },
      { tag: 'polygon', points: '15,13 19,17 14,22', fill: '#ffffff', opacity: 0.35 },
    ],
  },

  // 12. 愚人节 · 0.00 dB 声学校准魔方
  'flat-calibration-cube': {
    id: 'flat-calibration-cube',
    viewBox: '0 0 48 48',
    linearGradients: [
      {
        idSuffix: 'top',
        x1: '0%',
        y1: '0%',
        x2: '100%',
        y2: '100%',
        stops: [
          { offset: '0%', color: '#67e8f9' },
          { offset: '100%', color: '#0ea5e9' },
        ],
      },
      {
        idSuffix: 'side',
        x1: '0%',
        y1: '0%',
        x2: '100%',
        y2: '100%',
        stops: [
          { offset: '0%', color: '#f472b6' },
          { offset: '100%', color: '#7c3aed' },
        ],
      },
    ],
    shapes: [
      {
        tag: 'polygon',
        points: '24,7 39,15 24,23 9,15',
        fill: 'grad:top',
        stroke: '#e0f2fe',
        strokeWidth: 1,
      },
      {
        tag: 'polygon',
        points: '9,15 24,23 24,40 9,32',
        fill: 'grad:side',
        stroke: '#f9a8d4',
        strokeWidth: 1,
      },
      {
        tag: 'polygon',
        points: '39,15 24,23 24,40 39,32',
        fill: '#1e293b',
        stroke: '#38bdf8',
        strokeWidth: 1,
      },
      {
        tag: 'line',
        x1: 11,
        y1: 24,
        x2: 37,
        y2: 24,
        stroke: '#34d399',
        strokeWidth: 2,
        strokeLinecap: 'round',
      },
      { tag: 'circle', cx: 24, cy: 24, r: 2.3, fill: '#fef08a' },
    ],
  },

  // 13. 劳动节 · 复古黑胶唱片
  'vintage-vinyl-disc': {
    id: 'vintage-vinyl-disc',
    viewBox: '0 0 48 48',
    radialGradients: [
      {
        idSuffix: 'disc',
        cx: '38%',
        cy: '35%',
        r: '68%',
        stops: [
          { offset: '0%', color: '#334155' },
          { offset: '55%', color: '#0f172a' },
          { offset: '100%', color: '#020617' },
        ],
      },
    ],
    shapes: [
      {
        tag: 'circle',
        cx: 24,
        cy: 24,
        r: 17.5,
        fill: 'grad:disc',
        stroke: '#fbbf24',
        strokeWidth: 1.2,
      },
      {
        tag: 'circle',
        cx: 24,
        cy: 24,
        r: 13.5,
        fill: 'none',
        stroke: '#64748b',
        strokeWidth: 0.9,
        opacity: 0.5,
      },
      {
        tag: 'circle',
        cx: 24,
        cy: 24,
        r: 10.2,
        fill: 'none',
        stroke: '#64748b',
        strokeWidth: 0.9,
        opacity: 0.5,
      },
      { tag: 'circle', cx: 24, cy: 24, r: 6.4, fill: '#f59e0b', stroke: '#fef3c7', strokeWidth: 1 },
      { tag: 'circle', cx: 24, cy: 24, r: 2.0, fill: '#0f172a' },
      {
        tag: 'path',
        d: 'M13 15 A14 14 0 0 1 21 10',
        fill: 'none',
        stroke: '#fef3c7',
        strokeWidth: 1.6,
        strokeLinecap: 'round',
        opacity: 0.65,
      },
    ],
  },

  // 14. 儿童节 · 薄膜虹彩肥皂泡
  'rainbow-soap-bubble': {
    id: 'rainbow-soap-bubble',
    viewBox: '0 0 48 48',
    radialGradients: [
      {
        idSuffix: 'film',
        cx: '32%',
        cy: '28%',
        r: '72%',
        stops: [
          { offset: '0%', color: '#ffffff', opacity: 0.85 },
          { offset: '42%', color: '#7dd3fc', opacity: 0.45 },
          { offset: '75%', color: '#f9a8d4', opacity: 0.55 },
          { offset: '100%', color: '#a78bfa', opacity: 0.85 },
        ],
      },
    ],
    shapes: [
      {
        tag: 'circle',
        cx: 24,
        cy: 24,
        r: 16.5,
        fill: 'grad:film',
        stroke: '#e0f2fe',
        strokeWidth: 1.5,
      },
      {
        tag: 'path',
        d: 'M14 18 A11 11 0 0 1 22 11.5',
        fill: 'none',
        stroke: '#ffffff',
        strokeWidth: 2.4,
        strokeLinecap: 'round',
        opacity: 0.88,
      },
      { tag: 'circle', cx: 31.5, cy: 31.5, r: 2.2, fill: '#fef08a', opacity: 0.78 },
      {
        tag: 'polygon',
        points: '25,20 26.3,23 29.3,24.2 26.3,25.4 25,28.4 23.7,25.4 20.7,24.2 23.7,23',
        fill: '#ffffff',
        opacity: 0.9,
      },
    ],
  },

  // 14b. 儿童节 · 折纸飞机
  'origami-airplane': {
    id: 'origami-airplane',
    viewBox: '0 0 48 48',
    linearGradients: [
      {
        idSuffix: 'paper',
        x1: '0%',
        y1: '0%',
        x2: '100%',
        y2: '100%',
        stops: [
          { offset: '0%', color: '#e0f2fe' },
          { offset: '55%', color: '#38bdf8' },
          { offset: '100%', color: '#0284c7' },
        ],
      },
    ],
    shapes: [
      { tag: 'polygon', points: '42,10 8,22 21,27', fill: 'grad:paper' },
      { tag: 'polygon', points: '42,10 21,27 25,39', fill: '#f472b6' },
      { tag: 'polygon', points: '42,10 21,27 32,33', fill: '#7dd3fc' },
      {
        tag: 'path',
        d: 'M6 36 Q12 33 17 31',
        fill: 'none',
        stroke: '#fde047',
        strokeWidth: 1.8,
        strokeLinecap: 'round',
        strokeDasharray: '2.5 3.5',
      },
    ],
  },

  // 15. 1024 程序员节 · 鎏金走线 PCB 音频芯片徽章
  'pcb-audio-chip': {
    id: 'pcb-audio-chip',
    viewBox: '0 0 48 48',
    linearGradients: [
      {
        idSuffix: 'pcb',
        x1: '0%',
        y1: '0%',
        x2: '100%',
        y2: '100%',
        stops: [
          { offset: '0%', color: '#065f46' },
          { offset: '65%', color: '#0f172a' },
          { offset: '100%', color: '#083344' },
        ],
      },
    ],
    shapes: [
      {
        tag: 'rect',
        x: 11,
        y: 11,
        width: 26,
        height: 26,
        rx: 4,
        fill: 'grad:pcb',
        stroke: '#22d3ee',
        strokeWidth: 1.5,
      },
      {
        tag: 'rect',
        x: 16.5,
        y: 16.5,
        width: 15,
        height: 15,
        rx: 2,
        fill: '#0f172a',
        stroke: '#fbbf24',
        strokeWidth: 1.2,
      },
      {
        tag: 'path',
        d: 'M19 24 L21.5 20.5 L24 27.5 L26.5 22 L29 24',
        fill: 'none',
        stroke: '#34d399',
        strokeWidth: 1.8,
        strokeLinecap: 'round',
        strokeLinejoin: 'round',
      },
      {
        tag: 'path',
        d: 'M16 7 V11 M21 7 V11 M27 7 V11 M32 7 V11 M16 37 V41 M21 37 V41 M27 37 V41 M32 37 V41 M7 16 H11 M7 24 H11 M7 32 H11 M37 16 H41 M37 24 H41 M37 32 H41',
        stroke: '#fbbf24',
        strokeWidth: 1.8,
        strokeLinecap: 'round',
      },
    ],
  },
};

export function getPropArtwork(id: PropArtworkId): PropArtworkSpec {
  return PROP_ARTWORK_CATALOG[id];
}
