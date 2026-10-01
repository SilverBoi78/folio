import type { DbRow, Query as DbQuery } from '../database/query';

export interface AppInfo {
  version: string;
  protocolVersion: number;
  dataDir: string | null;
}

export interface WorkspaceInfo {
  id: string;
  name: string;
}

export interface AttachmentInfo {
  id: string;
  mime: string;
  size: number;
}

export type Segment = { text: string } | { hit: string } | { link: string };

export interface SearchHit {
  pageId: string;
  snippet: Segment[];
}

export interface Backlink {
  pageId: string;
  contexts: Segment[][];
}

export interface TagCount {
  name: string;
  count: number;
}

export interface TaskEntry {
  pageId: string;
  position: number;
  text: Segment[];
  checked: boolean;
  due: string | null;
}

export type ExportFormat = 'markdown' | 'html';

export interface ExportResult {
  path: string;
  pages: number;
  images: number;
}

export interface ImportResult {
  pages: number;
  images: number;
  rootId: string | null;
  skipped: string[];
}

export interface MirrorStatus {
  folder: string | null;
  lastSynced: number | null;
  pages: number;
  error: string | null;
  conflicts: string[];
}

export type { DbQuery, DbRow };

export interface Backend {
  readonly kind: 'tauri' | 'mock';

  appInfo(): Promise<AppInfo>;

  localWorkspace(): Promise<WorkspaceInfo>;

  loadDoc(docId: string): Promise<Uint8Array>;

  openDoc(docId: string, subscriber: string, onUpdate: (update: Uint8Array) => void): Promise<Uint8Array>;

  closeDoc(docId: string, subscriber: string): Promise<void>;

  applyUpdate(docId: string, update: Uint8Array, subscriber?: string): Promise<void>;

  deleteDoc(docId: string): Promise<void>;

  putAttachment(bytes: Uint8Array): Promise<AttachmentInfo>;

  attachmentUrl(id: string): string;

  search(query: string, limit?: number): Promise<SearchHit[]>;

  backlinks(pageId: string): Promise<Backlink[]>;

  tags(): Promise<TagCount[]>;

  pagesWithTag(tag: string): Promise<string[]>;

  tasks(): Promise<TaskEntry[]>;

  queryDatabase(databaseId: string, query: DbQuery): Promise<DbRow[]>;

  pageEditedAt(pageId: string): Promise<number | null>;

  rebuildIndex(): Promise<void>;

  onIndexChanged(listener: () => void): () => void;

  exportPage(pageId: string, format: ExportFormat): Promise<ExportResult | null>;

  exportWorkspace(format: ExportFormat): Promise<ExportResult | null>;

  importFolder(): Promise<ImportResult | null>;

  mirrorStatus(): Promise<MirrorStatus>;

  chooseMirrorFolder(): Promise<MirrorStatus | null>;

  stopMirror(): Promise<void>;

  openMirrorFolder(): Promise<void>;

  onMirrorStatus(listener: (status: MirrorStatus) => void): () => void;

  print(): Promise<void>;

  openExternal(url: string): Promise<void>;

  setWindowTheme(theme: 'dark' | 'light'): Promise<void>;
}
