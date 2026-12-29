import { isTauriRuntime, type StudioTransport, TauriStudioTransport } from './transport';

/**
 * 生产构建严格使用 `TauriStudioTransport`；仅在 `import.meta.env.DEV` 且无 Tauri 原生容器时
 * 通过动态导入延迟加载 `MockStudioTransport`，确保生产包 `dist/` 零 Mock/调试夹具残留。
 */
export async function resolveStudioTransport(): Promise<StudioTransport> {
  if (isTauriRuntime()) {
    return new TauriStudioTransport();
  }
  if (import.meta.env.DEV) {
    const { MockStudioTransport } = await import('./mock-transport');
    return new MockStudioTransport('V2Full');
  }
  return new TauriStudioTransport();
}
