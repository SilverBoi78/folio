import * as Y from 'yjs';
import type {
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
  SyncStatus,
  TagCount,
  TaskEntry,
  WorkspaceInfo,
} from '../Backend';
import { pickFolder, save } from './files';
import type { WebFolio } from './WebFolio';

type OpenDoc = { docId: string; onUpdate: (update: Uint8Array) => void; sent: Uint8Array[] };

const NO_MIRROR: MirrorStatus = { folder: null, lastSynced: null, pages: 0, error: null, conflicts: [] };
const MERGE_AFTER = 50;

export class WebBackend implements Backend {
  readonly kind = 'web';
  #docs = new Map<string, OpenDoc>();
  #presence = new Map<string, (update: Uint8Array) => void>();
  #index = new Set<() => void>();
  #status = new Set<(status: SyncStatus) => void>();
  #problems = new Set<(message: string) => void>();
  #images = new Set<(id: string) => void>();
  #looked = new Set<string>();

  constructor(
    readonly workspaceId: string,
    readonly folio: WebFolio,
  ) {}

  appInfo(): Promise<AppInfo> {
    return this.folio.appInfo();
  }

  async workspace(): Promise<WorkspaceInfo> {
    const info = (await this.folio.workspaces()).find((w) => w.id === this.workspaceId);
    if (!info) throw new Error("that workspace isn't on this device anymore");
    return info;
  }

  loadDoc(docId: string): Promise<Uint8Array> {
    return this.#bytes('loadDoc', { doc: docId });
  }

  async openDoc(docId: string, subscriber: string, onUpdate: (update: Uint8Array) => void): Promise<Uint8Array> {
    this.#docs.set(subscriber, { docId, onUpdate, sent: [] });
    return this.#bytes('openDoc', { doc: docId, subscriber });
  }

  async closeDoc(docId: string, subscriber: string): Promise<void> {
    this.#docs.delete(subscriber);
    await this.#call('closeDoc', { doc: docId, subscriber });
  }

  async applyUpdate(docId: string, update: Uint8Array, subscriber?: string): Promise<void> {
    const open = subscriber ? this.#docs.get(subscriber) : undefined;
    if (open) {
      open.sent.push(update);
      if (open.sent.length > MERGE_AFTER) open.sent = [Y.mergeUpdates(open.sent)];
    }
    this.folio.edited(this.workspaceId);
    await this.#call('applyUpdate', { doc: docId, subscriber }, update);
  }

  async deleteDoc(docId: string): Promise<void> {
    await this.#call('deleteDoc', { doc: docId });
  }

  async putAttachment(bytes: Uint8Array): Promise<AttachmentInfo> {
    const info = await this.#json<AttachmentInfo>('putAttachment', {}, bytes);
    this.folio.images.set(info.id, URL.createObjectURL(new Blob([bytes as BlobPart], { type: info.mime })));
    return info;
  }

  attachmentUrl(id: string, fresh = false): string {
    const kept = this.folio.images.get(id);
    if (kept) return kept;
    if (!this.#looked.has(id)) {
      this.#looked.add(id);
      void this.#findImage(id);
    }
    return `${this.folio.origin}/api/v1/workspaces/${this.workspaceId}/attachments/${id}${fresh ? `?r=${Date.now()}` : ''}`;
  }

  search(query: string, limit?: number): Promise<SearchHit[]> {
    return this.#json('search', { query, limit });
  }

  backlinks(pageId: string): Promise<Backlink[]> {
    return this.#json('backlinks', { doc: pageId });
  }

  tags(): Promise<TagCount[]> {
    return this.#json('tags');
  }

  pagesWithTag(tag: string): Promise<string[]> {
    return this.#json('pagesWithTag', { query: tag });
  }

  tasks(): Promise<TaskEntry[]> {
    return this.#json('tasks');
  }

  queryDatabase(databaseId: string, query: DbQuery): Promise<DbRow[]> {
    return this.#json('queryDatabase', { doc: databaseId, query });
  }

  pageEditedAt(pageId: string): Promise<number | null> {
    return this.#json('pageEditedAt', { doc: pageId });
  }

  async rebuildIndex(): Promise<void> {
    const done = new Promise<void>((resolve) => {
      const stop = this.onIndexChanged(() => {
        stop();
        resolve();
      });
    });
    await this.#call('rebuildIndex');
    await done;
  }

  onIndexChanged(listener: () => void): () => void {
    return listen(this.#index, listener);
  }

  exportPage(pageId: string, format: ExportFormat): Promise<ExportResult | null> {
    return this.#download('exportPage', { doc: pageId, format });
  }

  exportWorkspace(format: ExportFormat): Promise<ExportResult | null> {
    return this.#download('exportWorkspace', { format });
  }

  async importFolder(): Promise<ImportResult | null> {
    const folder = await pickFolder();
    if (!folder) return null;
    if (!folder.files.length) throw new Error('there are no Markdown files in that folder');
    this.folio.edited(this.workspaceId);
    return this.#json<ImportResult>('importFiles', { files: folder.files, wrapIn: folder.name }, folder.bytes);
  }

  async mirrorStatus(): Promise<MirrorStatus> {
    return NO_MIRROR;
  }

  async chooseMirrorFolder(): Promise<MirrorStatus | null> {
    return null;
  }

  async stopMirror(): Promise<void> {}

  async openMirrorFolder(): Promise<void> {}

  onMirrorStatus(): () => void {
    return () => {};
  }

  async openPresence(docId: string, onUpdate: (update: Uint8Array) => void): Promise<() => void> {
    this.#presence.set(docId, onUpdate);
    await this.#call('queryPresence', { doc: docId });
    return () => {
      if (this.#presence.get(docId) === onUpdate) this.#presence.delete(docId);
    };
  }

  async sendPresence(docId: string, update: Uint8Array): Promise<void> {
    await this.#call('sendPresence', { doc: docId }, update);
  }

  onSyncStatus(listener: (status: SyncStatus) => void): () => void {
    return listen(this.#status, listener);
  }

  onSyncProblem(listener: (message: string) => void): () => void {
    return listen(this.#problems, listener);
  }

  onAttachmentReady(listener: (id: string) => void): () => void {
    return listen(this.#images, listener);
  }

  async sharePage(): Promise<void> {
    throw new Error('sharing a page to another app needs the Folio app on your phone');
  }

  async print(): Promise<void> {
    window.print();
  }

  async openExternal(url: string): Promise<void> {
    window.open(url, '_blank', 'noopener,noreferrer');
  }

  async setWindowTheme(): Promise<void> {}

  receive(event: { type: string; doc?: string; subscriber?: string; status?: SyncStatus; message?: string }, bytes?: Uint8Array) {
    if (event.type === 'doc' && bytes) this.#docs.get(event.subscriber ?? '')?.onUpdate(bytes);
    else if (event.type === 'presence' && bytes) this.#presence.get(event.doc ?? '')?.(bytes);
    else if (event.type === 'index') this.#index.forEach((f) => f());
    else if (event.type === 'status' && event.status) this.#status.forEach((f) => f(event.status!));
    else if (event.type === 'problem' && event.message) this.#problems.forEach((f) => f(event.message!));
  }

  imageReady(id: string) {
    this.#looked.delete(id);
    this.#images.forEach((f) => f(id));
  }

  async reopen() {
    await Promise.all(
      [...this.#docs].map(async ([subscriber, open]) => {
        open.onUpdate(await this.#bytes('openDoc', { doc: open.docId, subscriber }));
        if (open.sent.length) await this.#call('applyUpdate', { doc: open.docId, subscriber }, Y.mergeUpdates(open.sent));
      }),
    );
    for (const docId of this.#presence.keys()) await this.#call('queryPresence', { doc: docId });
  }

  leave() {
    for (const [subscriber, open] of this.#docs) void this.#call('closeDoc', { doc: open.docId, subscriber }).catch(() => {});
  }

  async #findImage(id: string) {
    const bytes = await this.#call('image', { doc: id }).catch(() => null);
    if (!(bytes instanceof Uint8Array) || this.folio.images.has(id)) return;
    this.folio.images.set(id, URL.createObjectURL(new Blob([bytes as BlobPart])));
    this.#images.forEach((f) => f(id));
  }

  async #download(method: string, body: Record<string, unknown>): Promise<ExportResult | null> {
    const answer = await this.#call(method, body);
    if (!Array.isArray(answer)) return null;
    const { name, pages, images } = JSON.parse(answer[0]) as { name: string; pages: number; images: number };
    save(name, answer[1]);
    return { path: name, pages, images };
  }

  #call(method: string, body: Record<string, unknown> = {}, bytes?: Uint8Array) {
    return this.folio.call(method, { workspace: this.workspaceId, ...body }, bytes);
  }

  async #json<T>(method: string, body: Record<string, unknown> = {}, bytes?: Uint8Array): Promise<T> {
    const answer = await this.#call(method, body, bytes);
    return (typeof answer === 'string' ? JSON.parse(answer) : null) as T;
  }

  async #bytes(method: string, body: Record<string, unknown>): Promise<Uint8Array> {
    const answer = await this.#call(method, body);
    return answer instanceof Uint8Array ? answer : new Uint8Array();
  }
}

function listen<T>(set: Set<T>, listener: T): () => void {
  set.add(listener);
  return () => set.delete(listener);
}
