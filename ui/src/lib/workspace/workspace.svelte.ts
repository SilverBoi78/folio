import type { Backend, WorkspaceInfo } from '../backend';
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

/** Reactive view of a workspace's page tree, backed by its meta doc. */
export class Workspace {
  pages = $state.raw<PageMeta[]>([]);
  byId = $derived(new Map(this.pages.map((p) => [p.id, p])));
  tree = $derived(buildTree(this.pages));
  trash = $derived(trashedPages(this.pages));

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

  /** Creates a page and returns its id. */
  create(parentId: string | null = null, index?: number): string {
    const id = crypto.randomUUID();
    createPage(this.doc, { id, parentId, index });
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

  /** Deletes a page, its subpages and all of their content for good. */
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

  #refresh() {
    this.pages = readPages(this.doc);
  }
}

export function displayTitle(page: Pick<PageMeta, 'title'> | undefined): string {
  return page?.title.trim() || 'Untitled';
}
