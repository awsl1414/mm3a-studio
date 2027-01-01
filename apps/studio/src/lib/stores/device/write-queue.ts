interface QueuedWriteLane {
  inFlight: boolean;
  pendingTask: (() => Promise<boolean>) | null;
  pendingResolvers: Array<(ok: boolean) => void>;
}

/** 按命令域 key 串行化的单飞 latest-wins 写入队列，防止快速连点乱序或读旧值。 */
export class LatestWriteQueue {
  private readonly lanes = new Map<string, QueuedWriteLane>();

  enqueue(key: string, task: () => Promise<boolean>): Promise<boolean> {
    let lane = this.lanes.get(key);
    if (!lane) {
      lane = { inFlight: false, pendingTask: null, pendingResolvers: [] };
      this.lanes.set(key, lane);
    }
    if (lane.inFlight) {
      lane.pendingTask = task;
      return new Promise<boolean>((resolve) => {
        lane.pendingResolvers.push(resolve);
      });
    }
    lane.inFlight = true;
    return new Promise<boolean>((resolveFirst) => {
      void (async () => {
        let currentTask: (() => Promise<boolean>) | null = task;
        let currentResolvers: Array<(ok: boolean) => void> = [resolveFirst];
        try {
          while (currentTask !== null) {
            const exec = currentTask;
            const resolvers = currentResolvers;
            currentTask = null;
            currentResolvers = [];
            let ok = false;
            try {
              ok = await exec();
            } catch {
              ok = false;
            }
            for (const resolve of resolvers) resolve(ok);
            if (lane.pendingTask !== null) {
              currentTask = lane.pendingTask;
              currentResolvers = lane.pendingResolvers;
              lane.pendingTask = null;
              lane.pendingResolvers = [];
            }
          }
        } finally {
          lane.inFlight = false;
          if (lane.pendingResolvers.length > 0) {
            const leftover = lane.pendingResolvers;
            lane.pendingResolvers = [];
            lane.pendingTask = null;
            for (const resolve of leftover) resolve(false);
          }
        }
      })();
    });
  }

  hasPending(key: string): boolean {
    return this.lanes.get(key)?.pendingTask != null;
  }

  clearPending(): void {
    for (const lane of this.lanes.values()) {
      lane.pendingTask = null;
      const resolvers = lane.pendingResolvers;
      lane.pendingResolvers = [];
      for (const resolve of resolvers) resolve(false);
    }
  }
}

export interface ThrottledSliderLaneOptions {
  throttleMs: number;
  getPending: () => number | null;
  setPending: (value: number | null) => void;
  send: (value: number, persist: boolean) => Promise<boolean>;
}

/**
 * 统一的高频滑块 single-flight + 序列号 + 拖动指针锁 + 节流队列：
 * 拖动期间仅写 RAM 临时态（`persist: false`），松手提交时才按策略持久化。
 */
export class ThrottledSliderLane {
  private readonly opts: ThrottledSliderLaneOptions;
  private timer: ReturnType<typeof setTimeout> | null = null;
  private seq = 0;
  private lastDispatchedSeq = 0;
  private dragging = false;
  private inFlight = false;
  private queued: { value: number; seq: number; persist: boolean } | null = null;
  private flushPromise: Promise<boolean> | null = null;

  constructor(opts: ThrottledSliderLaneOptions) {
    this.opts = opts;
  }

  get isDragging(): boolean {
    return this.dragging;
  }

  get isInFlight(): boolean {
    return this.inFlight;
  }

  beginDrag(): void {
    this.dragging = true;
  }

  cancelForExternalOverride(): void {
    this.dragging = false;
    this.queued = null;
    this.seq += 1;
    this.lastDispatchedSeq = this.seq;
    this.clearTimer();
  }

  clear(): void {
    this.dragging = false;
    this.queued = null;
    this.clearTimer();
    this.opts.setPending(null);
  }

  private clearTimer(): void {
    if (this.timer) {
      clearTimeout(this.timer);
      this.timer = null;
    }
  }

  preview(value: number): void {
    this.opts.setPending(value);
    this.seq += 1;
    if (this.timer) return;
    this.timer = setTimeout(() => {
      this.timer = null;
      const pending = this.opts.getPending();
      if (pending !== null) {
        void this.dispatch(pending, this.seq, false);
      }
    }, this.opts.throttleMs);
  }

  commit(value: number, persist: boolean): Promise<boolean> {
    this.dragging = false;
    this.clearTimer();
    this.opts.setPending(value);
    return this.dispatch(value, ++this.seq, persist);
  }

  async endDrag(persistOnFlush: boolean): Promise<void> {
    this.dragging = false;
    const pending = this.opts.getPending();
    if (this.timer) {
      this.clearTimer();
      if (pending !== null) {
        await this.dispatch(pending, this.seq, persistOnFlush);
      }
      return;
    }
    if (this.inFlight) {
      if (pending !== null && (this.seq > this.lastDispatchedSeq || persistOnFlush)) {
        this.queued = { value: pending, seq: this.seq, persist: persistOnFlush };
      }
      await this.flushPromise;
      return;
    }
    if (pending !== null) {
      if (this.lastDispatchedSeq < this.seq || persistOnFlush) {
        await this.dispatch(pending, this.seq, persistOnFlush);
      } else {
        this.opts.setPending(null);
      }
    }
  }

  private dispatch(value: number, seq: number, persist: boolean): Promise<boolean> {
    if (this.inFlight) {
      this.queued = { value, seq, persist };
      return this.flushPromise ?? Promise.resolve(true);
    }
    this.inFlight = true;
    const promise = (async (): Promise<boolean> => {
      let lastOk = true;
      let next: { value: number; seq: number; persist: boolean } | null = { value, seq, persist };
      try {
        while (next) {
          const current = next;
          this.queued = null;
          this.lastDispatchedSeq = current.seq;
          lastOk = await this.opts.send(current.value, current.persist);
          const pending = this.opts.getPending();
          if (this.queued) {
            next = this.queued;
          } else if (this.seq > current.seq && pending !== null && !this.timer) {
            next = { value: pending, seq: this.seq, persist: false };
          } else {
            next = null;
          }
        }
      } finally {
        this.inFlight = false;
        this.flushPromise = null;
        if (this.lastDispatchedSeq === this.seq && !this.dragging && !this.timer) {
          this.opts.setPending(null);
        }
      }
      return lastOk;
    })();
    this.flushPromise = promise;
    return promise;
  }
}
