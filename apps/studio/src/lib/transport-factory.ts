import { isTauriRuntime, type StudioTransport, TauriStudioTransport } from './transport';

/**
 * 默认生产构建严格使用 `TauriStudioTransport`；仅在 `import.meta.env.DEV` 或显式 `MM3A_DEV_BUNDLE=1` 下
 * 动态延迟加载 `MockStudioTransport`（仅非 Tauri 浏览器预览）与 `TracingStudioTransport`（开发态追踪/故障注入），
 * 确保桌面真运行时始终走原生 `TauriStudioTransport` 且默认生产包 `dist/` 零 Mock/调试夹具残留。
 */
export async function resolveStudioTransport(): Promise<StudioTransport> {
  let transport: StudioTransport;

  if (isTauriRuntime()) {
    transport = new TauriStudioTransport();
  } else if (import.meta.env.DEV || __MM3A_DEV_BUNDLE__) {
    const { MockStudioTransport } = await import('./mock-transport');
    transport = new MockStudioTransport('V2Full');
  } else {
    transport = new TauriStudioTransport();
  }

  if (import.meta.env.DEV || __MM3A_DEV_BUNDLE__) {
    const { createDevTracingTransport } = await import('./dev');
    return createDevTracingTransport(transport);
  }

  return transport;
}
