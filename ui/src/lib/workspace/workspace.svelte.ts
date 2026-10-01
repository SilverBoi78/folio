import * as Y from 'yjs';
import type { Backend, WorkspaceInfo } from '../backend';
import { initDatabase } from '../database/schema';
import { SyncedDoc } from '../sync/SyncedDoc';
import {
  ancestors,
  buildTree,
  createPage,
  deletePageForever,
  isTrashed,
  movePage,
  pagesMap,
  readPages,
  restorePage,
  setIcon,
  setTitle,
  trashedPages,
  trashPage,
  type PageMeta,
} from './pages';

export class Workspace {
  pages = $state.raw<PageMeta[]>([]);
  byId = $derived(new Map(this.pages.map((p) => [p.id, p])));
  tree = $derived(buildTree(this.pages));
  trash = $derived(trashedPages(this.pages));
  #listeners = new Set<() => void>();

  private constructor(
    readonly info: WorkspaceInfo,
    readonly meta: SyncedDoc,
    readonly backend: Backend,
  ) {
    this.#refresh();
    pagesMap(meta.doc).observeDeep(() => this.#refresh());
  }

  static async open(backend: Backend): Promise<Workspace> {
    const info = await backend.localWorkspace();
    return new Workspace(info, await SyncedDoc.open(backend, info.id), backend);
  }

  get doc() {
    return this.meta.doc;
  }

  create(parentId: string | null = null, index?: number, title = ''): string {
    const id = crypto.randomUUID();
    createPage(this.doc, { id, parentId, index, title });
    return id;
  }

  async createDatabase(parentId: string | null = null, title = '', index?: number): Promise<string> {
    const id = crypto.randomUUID();
    const doc = new Y.Doc();
    initDatabase(doc);
    await this.backend.applyUpdate(id, Y.encodeStateAsUpdate(doc));
    doc.destroy();
    createPage(this.doc, { id, parentId, index, title, kind: 'database' });
    await this.meta.flush();
    return id;
  }

  rename(id: string, title: string) {
    setTitle(this.doc, id, title);
  }

  setIcon(id: string, icon: string) {
    setIcon(this.doc, id, icon);
  }

  move(id: string, parentId: string | null, index: number): boolean {
    return movePage(this.doc, id, parentId, index);
  }

  trashPage(id: string) {
    trashPage(this.doc, id);
  }

  restore(id: string) {
    restorePage(this.doc, id);
  }

  async deleteForever(id: string) {
    const ids = deletePageForever(this.doc, id);
    await Promise.all(ids.map((pid) => this.backend.deleteDoc(pid)));
  }

  async emptyTrash() {
    const ids = this.trash.map((p) => p.id);
    for (const id of ids) await this.deleteForever(id);
  }

  isTrashed(id: string): boolean {
    return isTrashed(this.byId, id);
  }

  ancestors(id: string): PageMeta[] {
    return ancestors(this.byId, id);
  }

  path(id: string): string {
    return this.ancestors(id).map(displayTitle).join(' › ');
  }

  findByTitle(title: string): string | null {
    const wanted = title.trim().toLowerCase();
    if (!wanted) return null;
    const match = this.pages.find((p) => p.title.trim().toLowerCase() === wanted && !this.isTrashed(p.id));
    return match?.id ?? null;
  }

  whenPage(id: string, timeoutMs = 5000): Promise<boolean> {
    if (this.byId.has(id)) return Promise.resolve(true);
    return new Promise((resolve) => {
      const done = (found: boolean) => {
        clearTimeout(timer);
        off();
        resolve(found);
      };
      const off = this.onChange(() => {
        if (this.pages.some((p) => p.id === id)) done(true);
      });
      const timer = setTimeout(() => done(false), timeoutMs);
    });
  }

  onChange(listener: () => void): () => void {
    this.#listeners.add(listener);
    return () => this.#listeners.delete(listener);
  }

  #refresh() {
    this.pages = readPages(this.doc);
    for (const listener of this.#listeners) listener();
  }
}

export function displayTitle(page: Pick<PageMeta, 'title'> | undefined): string {
  return page?.title.trim() || 'Untitled';
}
