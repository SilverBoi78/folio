import { isTauri } from '@tauri-apps/api/core';
import type { Backend } from './Backend';
import { MockBackend } from './MockBackend';
import { TauriBackend } from './TauriBackend';

export type {
  AppInfo,
  AttachmentInfo,
  Backend,
  Backlink,
  ExportFormat,
  ExportResult,
  ImportResult,
  MirrorStatus,
  SearchHit,
  Segment,
  TagCount,
  WorkspaceInfo,
} from './Backend';

export function createBackend(): Backend {
  return isTauri() ? new TauriBackend() : new MockBackend();
}
