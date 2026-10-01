import * as Y from 'yjs';
import type { AppInfo, AttachmentInfo, Backend, Backlink, SearchHit, TagCount, WorkspaceInfo } from './Backend';
import { MockIndex } from './mockIndex';

const INDEX_DELAY_MS = 300;

export class MockBackend implements Backend {
  readonly kind = 'mock';
  #docs = new Map<string, Uint8Array[]>();
  #subscribers = new Map<string, Map<string, (update: Uint8Array) => void>>();
  #attachments = new Map<string, { bytes: Uint8Array; mime: string; url: string | null }>();
  #workspace: WorkspaceInfo = { id: crypto.randomUUID(), name: 'My Notes' };
  #index = new MockIndex();
  #unindexed = new Set<string>();
  #indexListeners = new Set<() => void>();
  #indexTimer: ReturnType<typeof setTimeout> | undefined;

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
    this.#unindexed.add(docId);
    this.#scheduleIndex();
  }

  async deleteDoc(docId: string): Promise<void> {
    checkId(docId);
    this.#docs.delete(docId);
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

  async openExternal(url: string): Promise<void> {
    window.open(url, '_blank', 'noopener');
  }

  async setWindowTheme(): Promise<void> {}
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
