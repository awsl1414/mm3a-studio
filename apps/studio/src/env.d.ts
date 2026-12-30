/// <reference types="vite/client" />

/**
 * 构建期形态裁剪开关：由 vite.config.ts / vitest.config.ts 注入。
 * 为 true 时 Rolldown 死代码消除将彻底剥离桌面专属视图、氛围粒子与桌宠图集。
 */
declare const __MM3A_MOBILE_BUILD__: boolean;
