import { generateNKeysBetween } from 'fractional-indexing';
import * as Y from 'yjs';
import type { DbRow, Query } from '../database/query';
import { addProperty, initDatabase, readProperties, rowProps, type PropValue } from '../database/schema';
import { createPage, readPages } from '../workspace/pages';
import type {
  AppInfo,
  AttachmentInfo,
  Backend,
  Backlink,
  ExportFormat,
  ExportResult,
  ImportResult,
  MirrorStatus,
  SearchHit,
  TagCount,
  TaskEntry,
  WorkspaceInfo,
} from './Backend';
import { MockIndex } from './mockIndex';

const INDEX_DELAY_MS = 300;
const MOCK_FOLDER = '~/Documents';
const MIRROR_OFF: MirrorStatus = { folder: null, lastSynced: null, pages: 0, error: null, conflicts: [] };

export class MockBackend implements Backend {
  readonly kind = 'mock';
  #docs = new Map<string, Uint8Array[]>();
  #subscribers = new Map<string, Map<string, (update: Uint8Array) => void>>();
  #attachments = new Map<string, { bytes: Uint8Array; mime: string; url: string | null }>();
  #workspace: WorkspaceInfo = { id: crypto.randomUUID(), name: 'My Notes' };
  #index = new MockIndex();
  #edited = new Map<string, number>();
  #unindexed = new Set<string>();
  #indexListeners = new Set<() => void>();
  #indexTimer: ReturnType<typeof setTimeout> | undefined;
  #mirror: MirrorStatus = { ...MIRROR_OFF };
  #mirrorListeners = new Set<(status: MirrorStatus) => void>();
  readonly exports: { target: string; format: ExportFormat }[] = [];

  constructor({ blank = false }: { blank?: boolean } = {}) {
    if (blank) {
      const meta = new Y.Doc();
      meta.getMap('settings').set('welcomed', true);
      this.#docs.set(this.#workspace.id, [Y.encodeStateAsUpdate(meta)]);
    }
  }

  async appInfo(): Promise<AppInfo> {
    return { version: '0.1.0-mock', protocolVersion: 1, dataDir: null };
  }

  async localWorkspace(): Promise<WorkspaceInfo> {
    return { ...this.#workspace };
  }

  async loadDoc(docId: string): Promise<Uint8Array> {
    checkId(docId);
    const updates = this.#docs.get(docId);
    if (!updates?.length) return Y.encodeStateAsUpdate(new Y.Doc());
    return Y.mergeUpdates(updates);
  }

  async openDoc(docId: string, subscriber: string, onUpdate: (update: Uint8Array) => void): Promise<Uint8Array> {
    checkId(docId);
    const subs = this.#subscribers.get(docId) ?? new Map();
    subs.set(subscriber, onUpdate);
    this.#subscribers.set(docId, subs);
    return this.loadDoc(docId);
  }

  async closeDoc(docId: string, subscriber: string): Promise<void> {
    this.#subscribers.get(docId)?.delete(subscriber);
  }

  async applyUpdate(docId: string, update: Uint8Array, subscriber?: string): Promise<void> {
    checkId(docId);
    Y.decodeUpdate(update);
    const copy = update.slice();
    const updates = this.#docs.get(docId) ?? [];
    updates.push(copy);
    this.#docs.set(docId, updates);
    for (const [id, onUpdate] of this.#subscribers.get(docId) ?? []) {
      if (id !== subscriber) onUpdate(copy);
    }
    this.#edited.set(docId, Date.now());
    this.#unindexed.add(docId);
    this.#scheduleIndex();
  }

  async deleteDoc(docId: string): Promise<void> {
    checkId(docId);
    this.#docs.delete(docId);
    this.#edited.delete(docId);
    this.#subscribers.delete(docId);
    this.#unindexed.delete(docId);
    this.#index.remove(docId);
    this.#notifyIndex();
  }

  async putAttachment(bytes: Uint8Array): Promise<AttachmentInfo> {
    const mime = sniffImage(bytes);
    if (!mime) throw new Error('only PNG, JPEG, GIF, WebP and AVIF images can be attached');
    const digest = await crypto.subtle.digest('SHA-256', bytes.slice());
    const id = [...new Uint8Array(digest)].map((b) => b.toString(16).padStart(2, '0')).join('');
    if (!this.#attachments.has(id)) this.#attachments.set(id, { bytes: bytes.slice(), mime, url: null });
    return { id, mime, size: bytes.byteLength };
  }

  attachmentUrl(id: string): string {
    const a = this.#attachments.get(id);
    if (!a) return '';
    a.url ??= URL.createObjectURL(new Blob([a.bytes.slice()], { type: a.mime }));
    return a.url;
  }

  async search(query: string, limit = 30): Promise<SearchHit[]> {
    this.#flushIndex();
    return this.#index.search(query, limit);
  }

  async backlinks(pageId: string): Promise<Backlink[]> {
    this.#flushIndex();
    return this.#index.backlinks(pageId);
  }

  async tags(): Promise<TagCount[]> {
    this.#flushIndex();
    return this.#index.tags();
  }

  async pagesWithTag(tag: string): Promise<string[]> {
    this.#flushIndex();
    return this.#index.pagesWithTag(tag);
  }

  async tasks(): Promise<TaskEntry[]> {
    this.#flushIndex();
    return this.#index.tasks();
  }

  async queryDatabase(databaseId: string, query: Query): Promise<DbRow[]> {
    this.#flushIndex();
    return this.#index.databaseRows(databaseId, query, this.#edited);
  }

  async pageEditedAt(pageId: string): Promise<number | null> {
    return this.#edited.get(pageId) ?? null;
  }

  async seedDatabase(title: string, count: number): Promise<string> {
    const meta = await this.#meta();
    const before = Y.encodeStateVector(meta);
    const id = crypto.randomUUID();
    createPage(meta, { id, title, kind: 'database' });
    const db = new Y.Doc();
    initDatabase(db);
    addProperty(db, 'number', 'Points');
    addProperty(db, 'date', 'Due');
    addProperty(db, 'checkbox', 'Done');
    addProperty(db, 'text', 'Notes');
    const [status, , points, due, done, notes] = readProperties(db);
    await this.applyUpdate(id, Y.encodeStateAsUpdate(db));
    const keys = generateNKeysBetween(null, null, count);
    const rows: string[] = [];
    for (let i = 0; i < count; i++) {
      const row = crypto.randomUUID();
      rows.push(row);
      createPage(meta, { id: row, parentId: id, title: `Item ${String(i + 1).padStart(3, '0')}` });
      meta.getMap<Y.Map<unknown>>('pages').get(row)?.set('order', keys[i]);
    }
    await this.applyUpdate(this.#workspace.id, Y.encodeStateAsUpdate(meta, before));
    for (let i = 0; i < count; i++) {
      const doc = new Y.Doc();
      const values: [string, PropValue][] = [
        [status.id, status.options[i % status.options.length].id],
        [points.id, (i * 7) % 13],
        [due.id, `2026-10-${String((i % 28) + 1).padStart(2, '0')}`],
        [done.id, i % 3 === 0],
        [notes.id, `Row ${i + 1} notes`],
      ];
      for (const [key, value] of values) rowProps(doc).set(key, value);
      await this.applyUpdate(rows[i], Y.encodeStateAsUpdate(doc));
    }
    return id;
  }

  async rebuildIndex(): Promise<void> {
    this.#index = new MockIndex();
    for (const id of this.#docs.keys()) this.#unindexed.add(id);
    this.#flushIndex();
  }

  onIndexChanged(listener: () => void): () => void {
    this.#indexListeners.add(listener);
    return () => this.#indexListeners.delete(listener);
  }

  #scheduleIndex() {
    clearTimeout(this.#indexTimer);
    this.#indexTimer = setTimeout(() => this.#flushIndex(), INDEX_DELAY_MS);
  }

  #flushIndex() {
    clearTimeout(this.#indexTimer);
    if (!this.#unindexed.size) return;
    for (const id of this.#unindexed) {
      const doc = new Y.Doc();
      const updates = this.#docs.get(id);
      if (updates?.length) Y.applyUpdate(doc, Y.mergeUpdates(updates));
      this.#index.index(id, doc);
      doc.destroy();
    }
    this.#unindexed.clear();
    queueMicrotask(() => this.#notifyIndex());
  }

  #notifyIndex() {
    for (const listener of this.#indexListeners) listener();
  }

  async exportPage(pageId: string, format: ExportFormat): Promise<ExportResult | null> {
    const meta = await this.#meta();
    const title = readPages(meta).find((p) => p.id === pageId)?.title.trim() || 'Untitled';
    this.exports.push({ target: pageId, format });
    return { path: `${MOCK_FOLDER}/${title}.${format === 'markdown' ? 'md' : 'html'}`, pages: 1, images: 0 };
  }

  async exportWorkspace(format: ExportFormat): Promise<ExportResult | null> {
    const meta = await this.#meta();
    this.exports.push({ target: 'workspace', format });
    return { path: `${MOCK_FOLDER}/${this.#workspace.name}`, pages: readPages(meta).length, images: 0 };
  }

  async importFolder(): Promise<ImportResult | null> {
    const meta = await this.#meta();
    const before = Y.encodeStateVector(meta);
    const [root, welcome, ideas] = [crypto.randomUUID(), crypto.randomUUID(), crypto.randomUUID()];
    createPage(meta, { id: root, title: 'Sample vault' });
    createPage(meta, { id: welcome, parentId: root, title: 'Welcome' });
    createPage(meta, { id: ideas, parentId: root, title: 'Ideas' });
    await this.applyUpdate(welcome, pageUpdate([['Imported from Markdown. See ', ideas, ' #imported']]));
    await this.applyUpdate(ideas, pageUpdate([['Ideas live here.']]));
    await this.applyUpdate(this.#workspace.id, Y.encodeStateAsUpdate(meta, before));
    return { pages: 3, images: 0, rootId: root, skipped: [] };
  }

  async mirrorStatus(): Promise<MirrorStatus> {
    return { ...this.#mirror };
  }

  async chooseMirrorFolder(): Promise<MirrorStatus | null> {
    const meta = await this.#meta();
    this.#setMirror({
      folder: `${MOCK_FOLDER}/Folio mirror`,
      lastSynced: Date.now(),
      pages: readPages(meta).filter((p) => p.trashedAt === null).length,
      error: null,
      conflicts: [],
    });
    return { ...this.#mirror };
  }

  async stopMirror(): Promise<void> {
    this.#setMirror({ ...MIRROR_OFF });
  }

  async openMirrorFolder(): Promise<void> {}

  onMirrorStatus(listener: (status: MirrorStatus) => void): () => void {
    this.#mirrorListeners.add(listener);
    return () => this.#mirrorListeners.delete(listener);
  }

  async print(): Promise<void> {
    window.print();
  }

  #setMirror(status: MirrorStatus) {
    this.#mirror = status;
    for (const listener of this.#mirrorListeners) listener({ ...status });
  }

  async #meta(): Promise<Y.Doc> {
    const doc = new Y.Doc();
    Y.applyUpdate(doc, await this.loadDoc(this.#workspace.id));
    return doc;
  }

  async openExternal(url: string): Promise<void> {
    window.open(url, '_blank', 'noopener');
  }

  async setWindowTheme(): Promise<void> {}
}

function pageUpdate(paragraphs: string[][]): Uint8Array {
  const doc = new Y.Doc();
  const content = doc.getXmlFragment('content');
  for (const parts of paragraphs) {
    const p = new Y.XmlElement('paragraph');
    content.push([p]);
    parts.forEach((part, i) => {
      if (i % 2 === 0) {
        p.push([new Y.XmlText(part)]);
      } else {
        const link = new Y.XmlElement('pageLink');
        link.setAttribute('pageId', part);
        p.push([link]);
      }
    });
  }
  return Y.encodeStateAsUpdate(doc);
}

function checkId(docId: string) {
  if (!docId.trim()) throw new Error('document id must not be empty');
}

export function sniffImage(b: Uint8Array): string | null {
  const ascii = (from: number, to: number) => String.fromCharCode(...b.subarray(from, to));
  if (b[0] === 0x89 && ascii(1, 4) === 'PNG') return 'image/png';
  if (b[0] === 0xff && b[1] === 0xd8 && b[2] === 0xff) return 'image/jpeg';
  if (ascii(0, 6) === 'GIF87a' || ascii(0, 6) === 'GIF89a') return 'image/gif';
  if (ascii(0, 4) === 'RIFF' && ascii(8, 12) === 'WEBP') return 'image/webp';
  if (ascii(4, 8) === 'ftyp' && ['avif', 'avis'].includes(ascii(8, 12))) return 'image/avif';
  return null;
}
