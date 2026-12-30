import {
  ELASTIC_WRAP_LEADING_SPRING,
  ELASTIC_WRAP_TRAILING_SPRING,
  SMOOTH_MOTION_SPRING,
  type SpringConfig,
} from '../spring-physics';

export type BuiltinMotionStyleId = 'elastic-wrap' | 'smooth' | 'minimal';
export type MotionStyleId = BuiltinMotionStyleId | (string & {});
export type IndicatorMotionStrategy = 'elastic-wrap' | 'smooth-spring' | 'instant';

/**
 * 可扩展交互动效物理规格（与表面光学材质 100% 正交解耦）：
 * 无论表面材质处于 `off`、`frosted` 或 `liquid`，所有分段控件、卡片选择器、开关与页面切换
 * 均统一消费本规格驱动物理手感。
 */
export interface KineticMotionSpec {
  readonly id: MotionStyleId;
  readonly indicatorStrategy: IndicatorMotionStrategy;
  readonly leadingEdgeSpring: Readonly<SpringConfig>;
  readonly trailingEdgeSpring: Readonly<SpringConfig>;
  readonly enableMagneticHover: boolean;
  readonly enableSwitchElongation: boolean;
  readonly enablePressCompress: boolean;
  readonly pageTransitionMs: number;
  readonly pageTransitionOffsetPx: number;
  readonly labelKey: string;
  readonly descriptionKey: string;
  readonly order: number;
}

const INSTANT_SPRING: Readonly<SpringConfig> = {
  stiffness: 900,
  damping: 60,
};

export const BUILTIN_KINETIC_MOTIONS: readonly KineticMotionSpec[] = [
  {
    id: 'minimal',
    indicatorStrategy: 'instant',
    leadingEdgeSpring: INSTANT_SPRING,
    trailingEdgeSpring: INSTANT_SPRING,
    enableMagneticHover: false,
    enableSwitchElongation: false,
    enablePressCompress: false,
    pageTransitionMs: 0,
    pageTransitionOffsetPx: 0,
    labelKey: 'common.motionKinetics.styles.minimal.label',
    descriptionKey: 'common.motionKinetics.styles.minimal.desc',
    order: 0,
  },
  {
    id: 'smooth',
    indicatorStrategy: 'smooth-spring',
    leadingEdgeSpring: SMOOTH_MOTION_SPRING,
    trailingEdgeSpring: SMOOTH_MOTION_SPRING,
    enableMagneticHover: true,
    enableSwitchElongation: true,
    enablePressCompress: true,
    pageTransitionMs: 160,
    pageTransitionOffsetPx: 4,
    labelKey: 'common.motionKinetics.styles.smooth.label',
    descriptionKey: 'common.motionKinetics.styles.smooth.desc',
    order: 1,
  },
  {
    id: 'elastic-wrap',
    indicatorStrategy: 'elastic-wrap',
    leadingEdgeSpring: ELASTIC_WRAP_LEADING_SPRING,
    trailingEdgeSpring: ELASTIC_WRAP_TRAILING_SPRING,
    enableMagneticHover: true,
    enableSwitchElongation: true,
    enablePressCompress: true,
    pageTransitionMs: 180,
    pageTransitionOffsetPx: 6,
    labelKey: 'common.motionKinetics.styles.elasticWrap.label',
    descriptionKey: 'common.motionKinetics.styles.elasticWrap.desc',
    order: 2,
  },
] as const;

export const BUILTIN_MOTION_STYLE_IDS: readonly BuiltinMotionStyleId[] = [
  'minimal',
  'smooth',
  'elastic-wrap',
];

export const DEFAULT_MOTION_STYLE_ID: BuiltinMotionStyleId = 'elastic-wrap';

export function isBuiltinMotionStyleId(value: unknown): value is BuiltinMotionStyleId {
  return value === 'elastic-wrap' || value === 'smooth' || value === 'minimal';
}

export class MotionRegistry {
  private readonly specs = new Map<string, KineticMotionSpec>();

  register(spec: KineticMotionSpec): this {
    this.specs.set(spec.id, spec);
    return this;
  }

  get(id: string): KineticMotionSpec | undefined {
    return this.specs.get(id);
  }

  has(id: string): boolean {
    return this.specs.has(id);
  }

  list(): readonly KineticMotionSpec[] {
    return [...this.specs.values()].sort((a, b) => a.order - b.order);
  }

  resolve(
    id: string,
    fallbackId: BuiltinMotionStyleId = DEFAULT_MOTION_STYLE_ID,
  ): KineticMotionSpec {
    const matched = this.specs.get(id);
    if (matched) return matched;
    const fallback = this.specs.get(fallbackId);
    if (fallback) return fallback;
    const first = this.specs.values().next().value;
    if (first) return first;
    return (
      BUILTIN_KINETIC_MOTIONS.find((spec) => spec.id === DEFAULT_MOTION_STYLE_ID) ??
      BUILTIN_KINETIC_MOTIONS[0]
    );
  }
}

export function createMotionRegistry(
  initialSpecs: readonly KineticMotionSpec[] = BUILTIN_KINETIC_MOTIONS,
): MotionRegistry {
  const registry = new MotionRegistry();
  for (const spec of initialSpecs) {
    registry.register(spec);
  }
  return registry;
}

/** 全局唯一交互动效物理注册表，默认预注册弹性包裹（elastic-wrap）、柔和流畅（smooth）与精简瞬切（minimal）。 */
export const motionRegistry = createMotionRegistry();
