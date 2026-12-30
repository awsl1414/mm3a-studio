import type { GlassSurfaceMode } from '../types';

export type SurfaceMaterialId = GlassSurfaceMode | (string & {});

/**
 * 可扩展表面光学材质规格（与交互动效注册表 100% 正交解耦）：
 * 仅描述表面模糊、透光、折射与样式类名，绝不干涉弹簧物理或交互动效管线。
 */
export interface SurfaceMaterialSpec {
  readonly id: SurfaceMaterialId;
  readonly supportsRefraction: boolean;
  readonly supportsBlur: boolean;
  readonly supportsOpticalIntensity: boolean;
  readonly thumbClass: string;
  readonly cardThumbClass: string;
  readonly loupeClass: string;
  readonly labelKey: string;
  readonly descriptionKey: string;
  readonly order: number;
}

export class SurfaceMaterialRegistry {
  private readonly specs = new Map<string, SurfaceMaterialSpec>();

  register(spec: SurfaceMaterialSpec): this {
    this.specs.set(spec.id, spec);
    return this;
  }

  get(id: string): SurfaceMaterialSpec | undefined {
    return this.specs.get(id);
  }

  has(id: string): boolean {
    return this.specs.has(id);
  }

  list(): readonly SurfaceMaterialSpec[] {
    return [...this.specs.values()].sort((a, b) => a.order - b.order);
  }

  resolve(id: string, fallbackId: GlassSurfaceMode = 'liquid'): SurfaceMaterialSpec {
    const matched = this.specs.get(id);
    if (matched) return matched;
    const fallback = this.specs.get(fallbackId);
    if (fallback) return fallback;
    const first = this.specs.values().next().value;
    if (first) return first;
    return BUILTIN_SURFACE_MATERIALS[2];
  }
}

export const BUILTIN_SURFACE_MATERIALS: readonly SurfaceMaterialSpec[] = [
  {
    id: 'off',
    supportsRefraction: false,
    supportsBlur: false,
    supportsOpticalIntensity: false,
    thumbClass: 'lg-seg-thumb-off',
    cardThumbClass: 'lg-card-thumb-off',
    loupeClass: 'lg-lab-loupe-off',
    labelKey: 'common.glassSurface.modes.off.label',
    descriptionKey: 'common.glassSurface.modes.off.desc',
    order: 0,
  },
  {
    id: 'frosted',
    supportsRefraction: false,
    supportsBlur: true,
    supportsOpticalIntensity: true,
    thumbClass: 'lg-seg-thumb-frosted',
    cardThumbClass: 'lg-card-thumb-frosted',
    loupeClass: 'lg-lab-loupe-frosted',
    labelKey: 'common.glassSurface.modes.frosted.label',
    descriptionKey: 'common.glassSurface.modes.frosted.desc',
    order: 1,
  },
  {
    id: 'liquid',
    supportsRefraction: true,
    supportsBlur: true,
    supportsOpticalIntensity: true,
    thumbClass: 'lg-seg-thumb-liquid',
    cardThumbClass: 'lg-card-thumb-liquid',
    loupeClass: 'lg-lab-loupe-liquid',
    labelKey: 'common.glassSurface.modes.liquid.label',
    descriptionKey: 'common.glassSurface.modes.liquid.desc',
    order: 2,
  },
] as const;

export function createSurfaceMaterialRegistry(
  initialSpecs: readonly SurfaceMaterialSpec[] = BUILTIN_SURFACE_MATERIALS,
): SurfaceMaterialRegistry {
  const registry = new SurfaceMaterialRegistry();
  for (const spec of initialSpecs) {
    registry.register(spec);
  }
  return registry;
}

/** 全局唯一表面材质注册表，默认预注册哑光实色（off）、经典磨砂（frosted）与液态玻璃（liquid）。 */
export const surfaceMaterialRegistry = createSurfaceMaterialRegistry();
