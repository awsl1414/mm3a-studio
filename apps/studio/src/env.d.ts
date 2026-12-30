/// <reference types="vite/client" />

/**
 * 构建期形态裁剪开关：由 vite.config.ts / vitest.config.ts 注入。
 * 为 true 时 Rolldown 死代码消除将彻底剥离桌面专属视图、氛围粒子与桌宠图集。
 */
declare const __MM3A_MOBILE_BUILD__: boolean;

/**
 * 显式 opt-in 开发包打包开关：仅在环境变量 `MM3A_DEV_BUNDLE=1` 时为 true。
 * 默认生产构建恒为 false，确保 DevLab / Mock / 调试追踪代码被完全树摇清除。
 */
declare const __MM3A_DEV_BUNDLE__: boolean;
