/**
 * 共享微批量 Read-Then-Write 几何测量调度器。
 * 将同帧内并发挂载或尺寸变更的多个液态控件拆分为「先集中读 DOM 几何 -> 再集中写响应式状态」，
 * 避免读写交替触发级联强制同步回流（Forced Synchronous Reflow）。
 */

interface BatchMeasureEntry {
  read: () => unknown;
  write: (value: unknown) => void;
  cancelled: boolean;
}

let pendingQueue: BatchMeasureEntry[] = [];
let flushScheduled = false;

function flushBatchQueue(): void {
  flushScheduled = false;
  const batch = pendingQueue;
  pendingQueue = [];
  if (batch.length === 0) return;

  const activeEntries: BatchMeasureEntry[] = [];
  const results: unknown[] = [];

  // Phase 1: 统一执行所有纯 DOM 几何读取，零样式/DOM 写入
  for (let i = 0; i < batch.length; i += 1) {
    const entry = batch[i];
    if (entry.cancelled) continue;
    activeEntries.push(entry);
    results.push(entry.read());
  }

  // Phase 2: 统一执行所有响应式状态写入与布局更新
  for (let i = 0; i < activeEntries.length; i += 1) {
    const entry = activeEntries[i];
    if (entry.cancelled) continue;
    entry.write(results[i]);
  }
}

export function scheduleBatchMeasure<T>(read: () => T, write: (measured: T) => void): () => void {
  const entry: BatchMeasureEntry = {
    read: read as () => unknown,
    write: write as (value: unknown) => void,
    cancelled: false,
  };
  pendingQueue.push(entry);

  if (!flushScheduled) {
    flushScheduled = true;
    queueMicrotask(flushBatchQueue);
  }

  return () => {
    entry.cancelled = true;
  };
}
