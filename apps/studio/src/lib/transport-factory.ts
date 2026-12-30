import { isTauriRuntime, type StudioTransport, TauriStudioTransport } from './transport';

/**
 * 生产构建严格使用 `TauriStudioTransport`；仅在 `import.meta.env.DEV` 分支下
 * 动态延迟加载 `MockStudioTransport`（浏览器预览）与 `TracingStudioTransport`（开发态追踪/故障注入），
 * 确保生产包 `dist/` 零 Mock/调试夹具残留。
 */
export async function resolveStudioTransport(): Promise<StudioTransport> {
  let transport: StudioTransport;

  if (isTauriRuntime()) {
    transport = new TauriStudioTransport();
  } else if (import.meta.env.DEV) {
    const { MockStudioTransport } = await import('./mock-transport');
    transport = new MockStudioTransport('V2Full');
  } else {
    transport = new TauriStudioTransport();
  }

  if (import.meta.env.DEV) {
    const { createDevTracingTransport } = await import('./dev');
    return createDevTracingTransport(transport);
  }

  return transport;
}
