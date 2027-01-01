import { isValidAvatarDataUrl } from '../../mascot-avatar';
import { normalizeCommandError, type StudioTransport } from '../../transport';
import type { AvatarErrorCode } from '../../types';
import type { LogsStore } from '../logs.svelte';
import { ASSISTANT_AVATAR_BLOB_ID } from './helpers';

export function updateCustomAssistantAvatar(params: {
  dataUrl: string | null;
  transport: StudioTransport | null;
  logs: LogsStore;
  setAvatar: (dataUrl: string | null) => void;
  setErrorCode: (code: AvatarErrorCode | null) => void;
  onUpdated: (custom: boolean) => void;
}): boolean {
  const { dataUrl, transport, logs } = params;
  params.setErrorCode(null);
  if (dataUrl !== null && !isValidAvatarDataUrl(dataUrl)) {
    params.setErrorCode('invalid_data_url');
    return false;
  }
  params.setAvatar(dataUrl);
  params.onUpdated(dataUrl !== null);
  if (dataUrl === null) {
    void transport?.storageDeleteAssetBlob?.('assistant_avatar', null).catch((err) => {
      logs.push(
        'WARN',
        'AVATAR',
        `delete avatar blob failed: ${normalizeCommandError(err).message}`,
      );
    });
  } else if (transport?.storagePutAssetBlob) {
    void transport
      .storagePutAssetBlob(ASSISTANT_AVATAR_BLOB_ID, 'assistant_avatar', dataUrl)
      .catch((err) => {
        const normalized = normalizeCommandError(err);
        const reason =
          typeof normalized.details?.reason === 'string' ? normalized.details.reason : '';
        params.setErrorCode(
          reason === 'storage_blob_too_large' ? 'file_too_large' : 'storage_write_failed',
        );
        logs.push('WARN', 'AVATAR', `put avatar blob failed: ${normalized.message}`);
      });
  }
  return true;
}
