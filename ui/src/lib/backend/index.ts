import { isTauri } from '@tauri-apps/api/core';
import type { Backend } from './Backend';
import { MockBackend } from './MockBackend';
import { TauriBackend } from './TauriBackend';

export type {
  AppInfo,
  AttachmentInfo,
  Backend,
  Backlink,
  DbQuery,
  DbRow,
  ExportFormat,
  ExportResult,
  ImportResult,
  MirrorStatus,
  SearchHit,
  Segment,
  TagCount,
  TaskEntry,
  WorkspaceInfo,
} from './Backend';

export function createBackend(): Backend {
  if (isTauri()) return new TauriBackend();
  const mock = new MockBackend({ blank: new URLSearchParams(window.location.search).has('blank') });
  (window as { folioMock?: MockBackend }).folioMock = mock;
  return mock;
}
