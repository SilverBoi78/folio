import * as Y from 'yjs';
import type { AppInfo, AttachmentInfo, Backend, WorkspaceInfo } from './Backend';

/** In-memory backend for tests and for running the UI in a plain browser. */
export class MockBackend implements Backend {
  readonly kind = 'mock';
  #docs = new Map<string, Uint8Array[]>();
  #subscribers = new Map<string, Map<string, (update: Uint8Array) => void>>();
  #attachments = new Map<string, { bytes: Uint8Array; mime: string; url: string | null }>();
  #workspace: WorkspaceInfo = { id: crypto.randomUUID(), name: 'My Notes' };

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
    // Decode first so malformed updates are rejected like the real backend does.
    Y.decodeUpdate(update);
    const copy = update.slice();
    const updates = this.#docs.get(docId) ?? [];
    updates.push(copy);
    this.#docs.set(docId, updates);
    for (const [id, onUpdate] of this.#subscribers.get(docId) ?? []) {
      if (id !== subscriber) onUpdate(copy);
    }
  }

  async deleteDoc(docId: string): Promise<void> {
    checkId(docId);
    this.#docs.delete(docId);
    this.#subscribers.delete(docId);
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

  async openExternal(url: string): Promise<void> {
    window.open(url, '_blank', 'noopener');
  }

  async setWindowTheme(): Promise<void> {}
}

function checkId(docId: string) {
  if (!docId.trim()) throw new Error('document id must not be empty');
}

/** Mirrors `sniff_image` in crates/core/src/attachments.rs. */
export function sniffImage(b: Uint8Array): string | null {
  const ascii = (from: number, to: number) => String.fromCharCode(...b.subarray(from, to));
  if (b[0] === 0x89 && ascii(1, 4) === 'PNG') return 'image/png';
  if (b[0] === 0xff && b[1] === 0xd8 && b[2] === 0xff) return 'image/jpeg';
  if (ascii(0, 6) === 'GIF87a' || ascii(0, 6) === 'GIF89a') return 'image/gif';
  if (ascii(0, 4) === 'RIFF' && ascii(8, 12) === 'WEBP') return 'image/webp';
  if (ascii(4, 8) === 'ftyp' && ['avif', 'avis'].includes(ascii(8, 12))) return 'image/avif';
  return null;
}
