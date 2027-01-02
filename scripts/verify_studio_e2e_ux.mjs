#!/usr/bin/env node
/**
 * MM3A Studio 端到端实操点击 + 多分辨率视觉/动效/对比度自动化测试套件（薄入口）。
 *
 * 模块分工：`scripts/e2e/`
 *   - runner.mjs                 CLI 参数解析、预检构建、预览/浏览器生命周期与报告输出
 *   - assertions.mjs             视口/点击/拖拽/截图原语、液滴滑移遥测与几何/对比度断言
 *   - desktop-suites.mjs         主窗 7 页巡检、设置与液态玻璃、灯光/固件/自动化/调试台
 *   - peq-community.mjs          全屏 1920×1080 排布、8 段 PEQ 与 AI 听感调音助手
 *   - popover-mascot.mjs         托盘浮窗 360×520、透明桌宠 260×280 与移动端底栏 390×844
 *   - mobile-touch-suite.mjs     真实 CDP 触摸手势（Android 412×915 / 360×800 底栏拖选与 44px 滑块）
 *   - ota-lock-suite.mjs         桌面/移动/托盘跨窗 OTA 锁定与裸分段几何防回归
 *   - business-journeys-suite.mjs 轨道热切换能力降级与蓝牙多特性并发忠告交织旅程
 *
 * 100% 离线安全：严格运行在本地预览 + MockStudioTransport 模拟环境，绝不访问真机。
 */

import process from 'node:process';
import { runE2eUxSuite } from './e2e/runner.mjs';

runE2eUxSuite(process.argv.slice(2)).catch((err) => {
  console.error('[UI-E2E] 运行异常:', err);
  process.exit(1);
});
