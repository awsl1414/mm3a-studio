/**
 * 浏览器侧纯文本/JSON 文件下载工具，隔离 DOM Blob 生命周期。
 */
export function downloadTextFile(
  content: string,
  fileName: string,
  mimeType = 'application/json;charset=utf-8',
): string {
  if (typeof document !== 'undefined' && typeof URL !== 'undefined') {
    const blob = new Blob([content], { type: mimeType });
    const url = URL.createObjectURL(blob);
    const link = document.createElement('a');
    link.href = url;
    link.download = fileName;
    link.style.display = 'none';
    document.body.appendChild(link);
    link.click();
    link.remove();
    setTimeout(() => URL.revokeObjectURL(url), 1_000);
  }
  return fileName;
}

export function downloadBackupJson(jsonText: string, now: Date = new Date()): string {
  const dateStamp = now.toISOString().slice(0, 10);
  const fileName = `mm3a-studio-backup-${dateStamp}.json`;
  return downloadTextFile(jsonText, fileName, 'application/json;charset=utf-8');
}
