import { isTauri } from '@tauri-apps/api/core';
import type { Folio } from './Backend';
import { MockFolio } from './MockFolio';
import { TauriFolio } from './TauriBackend';

export type {
  AcceptAs,
  Accepted,
  AccountInfo,
  AppInfo,
  AttachmentInfo,
  Backend,
  Backlink,
  CreatedInvite,
  CreatedLink,
  DbQuery,
  DbRow,
  Device,
  ExportFormat,
  ExportResult,
  Folio,
  ImportResult,
  InviteDetails,
  LinkKind,
  Member,
  MirrorStatus,
  NewAccount,
  Person,
  Role,
  SearchHit,
  Segment,
  ServerCheck,
  SyncState,
  SyncStatus,
  TagCount,
  TaskEntry,
  TransferCheck,
  TransferResult,
  TransferSelection,
  TransferTarget,
  UpdateInfo,
  UpdateProgress,
  User,
  WorkspaceInfo,
} from './Backend';

export function createFolio(): Folio {
  if (isTauri()) return new TauriFolio();
  const params = new URLSearchParams(window.location.search);
  const count = (key: string) => Math.max(0, Math.min(50_000, Number(params.get(key)) || 0));
  const seed = params.has('pages') || params.has('blocks') ? { pages: count('pages'), blocks: count('blocks') } : null;
  const mock = new MockFolio({
    blank: params.has('blank'),
    seed,
    problem: params.has('broken')
      ? "Folio couldn't open the folder where your notes are kept (~/.local/share/folio): Folio isn't allowed to write there. Check the folder's permissions."
      : null,
    update: params.get('update'),
    notices: params.has('repaired')
      ? ['Folio found damage in the saved copy of “My Notes” and repaired it. Nothing was lost. The damaged file was kept as ~/.local/share/folio/folio.db.damaged-1790000000000.']
      : [],
  });
  (window as { folioMock?: MockFolio }).folioMock = mock;
  return mock;
}
