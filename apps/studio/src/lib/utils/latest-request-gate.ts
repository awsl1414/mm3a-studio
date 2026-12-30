/**
 * 统一异步读查询竞态门控（单调递增序号 + 可选 AbortController）。
 *
 * 用于防止乱序返回的旧响应覆盖新状态，并确保在较新请求仍处于 in-flight 时，
 * 旧请求的 `finally` 不会提前清空 `loading` 标志。
 */
export interface LatestRequestTicket {
  readonly seq: number;
  readonly signal: AbortSignal;
  isCurrent(): boolean;
}

export class LatestRequestGate {
  private seq = 0;
  private activeController: AbortController | null = null;

  /**
   * 申请下一张单调序号令牌；若已有前序请求控制器，立即触发 `abort()` 通知底层取消。
   */
  next(): LatestRequestTicket {
    if (this.activeController) {
      this.activeController.abort();
    }
    const nextSeq = ++this.seq;
    const controller = new AbortController();
    this.activeController = controller;

    return {
      seq: nextSeq,
      signal: controller.signal,
      isCurrent: () => this.seq === nextSeq,
    };
  }

  isLatest(token: number | LatestRequestTicket): boolean {
    const targetSeq = typeof token === 'number' ? token : token.seq;
    return targetSeq > 0 && targetSeq === this.seq;
  }

  /**
   * 主动失效所有在途请求（如登出、组件销毁或条件重置），
   * 触发当前控制器取消并推进序号，确保旧响应不再落地。
   */
  invalidate(): void {
    if (this.activeController) {
      this.activeController.abort();
      this.activeController = null;
    }
    this.seq += 1;
  }

  /**
   * 当对应令牌结算完成时释放控制器引用（不影响当前序号，仅做资源回收）。
   */
  settle(token: number | LatestRequestTicket): void {
    if (this.isLatest(token)) {
      this.activeController = null;
    }
  }

  get currentSeq(): number {
    return this.seq;
  }
}
