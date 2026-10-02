import type { JSONContent } from '@tiptap/core';
import * as Y from 'yjs';
import type { Backend, SyncStatus, WorkspaceInfo } from '../backend';
import { initDatabase } from '../database/schema';
import { distinctUsers, Presence, presenceUser, type Peer, type PresenceUser } from '../sync/presence.svelte';
import { SyncedDoc } from '../sync/SyncedDoc';
import { dailyNotes, JOURNAL_ICON, JOURNAL_TITLE, liveJournal, newestFirstIndex } from './journal';
import {
  ancestors,
  buildTree,
  compareSiblings,
  createPage,
  deletePageForever,
  isTrashed,
  movePage,
  pagesMap,
  readPages,
  readSettings,
  restorePage,
  setIcon,
  setKind,
  settingsMap,
  setTitle,
  subtreeIds,
  trashedPages,
  trashPage,
  type PageKind,
  type PageMeta,
  type SettingKey,
  type WorkspaceSettings,
} from './pages';
import { copyPageDoc, fillVariables, readContent, templateVars, transformContent, writeContent, type TemplateVars } from './templates';

export interface NewFromTemplate {
  parentId?: string | null;
  index?: number;
  title?: string;
  date?: string;
  now?: Date;
}

export interface NewWithContent {
  id?: string;
  parentId?: string | null;
  index?: number;
  title: string;
  icon?: string;
  kind?: PageKind;
  content?: JSONContent;
}

export class Workspace {
  pages = $state.raw<PageMeta[]>([]);
  byId = $derived(new Map(this.pages.map((p) => [p.id, p])));
  tree = $derived(buildTree(this.pages));
  trash = $derived(trashedPages(this.pages));
  settings = $state.raw<WorkspaceSettings>({ journalId: null, dailyTemplateId: null, welcomed: false });
  templates = $derived(
    this.pages.filter((p) => p.kind === 'template' && !isTrashed(this.byId, p.id)).sort((a, b) => displayTitle(a).localeCompare(displayTitle(b))),
  );
  journalId = $derived(liveJournal(this.byId, this.settings.journalId));
  dailyNotes = $derived(dailyNotes(this.pages, this.byId, this.journalId));
  syncStatus = $state.raw<SyncStatus | null>(null);
  presence = $state.raw<Presence | null>(null);
  peers = $derived<Peer[]>(this.presence?.peers ?? []);
  collaborators = $derived(distinctUsers(this.peers));
  readonly canEdit: boolean;
  readonly shared: boolean;
  readonly me: PresenceUser | null;
  #listeners = new Set<() => void>();
  #stopStatus: () => void = () => {};

  private constructor(
    readonly info: WorkspaceInfo,
    readonly meta: SyncedDoc,
    readonly backend: Backend,
  ) {
    this.canEdit = info.role !== 'viewer';
    this.shared = info.kind === 'shared';
    this.me = this.shared ? presenceUser(info.user) : null;
    this.syncStatus = info.status;
    this.#refresh();
    pagesMap(meta.doc).observeDeep(() => this.#refresh());
    this.settings = readSettings(meta.doc);
    settingsMap(meta.doc).observe(() => (this.settings = readSettings(meta.doc)));
  }

  static async open(backend: Backend): Promise<Workspace> {
    const info = await backend.workspace();
    const ws = new Workspace(info, await SyncedDoc.open(backend, info.id), backend);
    ws.#stopStatus = backend.onSyncStatus((status) => {
      ws.syncStatus = status;
      ws.presence?.onStatus(status);
    });
    if (ws.me) {
      try {
        ws.presence = await Presence.open(backend, info.id, ws.meta.doc, ws.me, ws.syncStatus);
      } catch (e) {
        console.warn('Folio: presence is unavailable', e);
      }
    }
    return ws;
  }

  async close() {
    this.#stopStatus();
    this.presence?.close();
    await this.meta.close();
  }

  storageKey(base: string): string {
    return this.shared ? `${base}:${this.info.id}` : base;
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

  async createWithContent({ id = crypto.randomUUID(), parentId = null, index, title, icon = '', kind = 'page', content }: NewWithContent): Promise<string> {
    if (content) {
      const doc = new Y.Doc();
      writeContent(doc, content);
      await this.backend.applyUpdate(id, Y.encodeStateAsUpdate(doc));
      doc.destroy();
    }
    createPage(this.doc, { id, parentId, index, title, icon, kind });
    return id;
  }

  async createFromTemplate(templateId: string, { parentId = null, index, title, date, now = new Date() }: NewFromTemplate = {}): Promise<string> {
    const template = this.byId.get(templateId);
    if (!template) throw new Error('that template no longer exists');
    const blank = templateVars(now, '', date);
    const name = title ?? fillVariables(template.title, blank).trim();
    const id = crypto.randomUUID();
    await this.#copySubtree(templateId, id, { ...blank, title: name }, { parentId, index, title: name });
    await this.meta.flush();
    return id;
  }

  async templateContent(templateId: string, intoPageId: string, now = new Date()): Promise<JSONContent[]> {
    const title = displayTitle(this.byId.get(intoPageId));
    return this.#copySubtree(templateId, intoPageId, templateVars(now, title), null);
  }

  async #copySubtree(
    templateId: string,
    rootId: string,
    vars: TemplateVars,
    root: { parentId: string | null; index?: number; title: string } | null,
  ): Promise<JSONContent[]> {
    const template = this.byId.get(templateId);
    if (!template) throw new Error('that template no longer exists');
    const ids = new Map<string, string>();
    for (const pid of subtreeIds(this.pages, templateId)) {
      if (!isTrashed(this.byId, pid) || pid === templateId) ids.set(pid, pid === templateId ? rootId : crypto.randomUUID());
    }
    const load = async (pid: string) => {
      const doc = new Y.Doc();
      Y.applyUpdate(doc, await this.backend.loadDoc(pid));
      return doc;
    };
    let rootContent: JSONContent[] = [];
    for (const [from, to] of ids) {
      const src = await load(from);
      if (from === templateId && !root) {
        const content = readContent(src);
        rootContent = content ? (transformContent(content, vars, ids).content ?? []) : [];
      } else {
        const copy = copyPageDoc(src, vars, ids);
        await this.backend.applyUpdate(to, Y.encodeStateAsUpdate(copy));
        copy.destroy();
      }
      src.destroy();
    }
    const depth = (pid: string) => ancestors(this.byId, pid).length;
    const children = [...ids.keys()]
      .filter((pid) => pid !== templateId)
      .map((pid) => this.byId.get(pid)!)
      .sort((a, b) => depth(a.id) - depth(b.id) || compareSiblings(a, b));
    this.doc.transact(() => {
      if (root) {
        createPage(this.doc, { id: rootId, parentId: root.parentId, index: root.index, title: root.title, icon: template.icon });
      }
      for (const page of children) {
        createPage(this.doc, {
          id: ids.get(page.id)!,
          parentId: ids.get(page.parentId ?? '') ?? rootId,
          title: fillVariables(page.title, vars),
          icon: page.icon,
          kind: page.kind,
        });
      }
    });
    return rootContent;
  }

  setKind(id: string, kind: PageKind) {
    setKind(this.doc, id, kind);
  }

  setSetting<K extends SettingKey>(key: K, value: WorkspaceSettings[K]) {
    if (value === null) settingsMap(this.doc).delete(key);
    else settingsMap(this.doc).set(key, value);
  }

  ensureJournal(): string {
    const existing = this.journalId;
    if (existing) return existing;
    const id = crypto.randomUUID();
    this.doc.transact(() => {
      createPage(this.doc, { id, title: JOURNAL_TITLE, icon: JOURNAL_ICON });
      this.setSetting('journalId', id);
    });
    return id;
  }

  async createDailyNote(date: string, now = new Date()): Promise<string> {
    const journal = this.ensureJournal();
    const existing = this.dailyNotes.get(date);
    if (existing) return existing;
    const index = newestFirstIndex(this.pages, this.byId, journal, date);
    const templateId = this.settings.dailyTemplateId;
    if (templateId && this.byId.get(templateId)?.kind === 'template' && !this.isTrashed(templateId)) {
      return this.createFromTemplate(templateId, { parentId: journal, index, title: date, date, now });
    }
    const id = this.create(journal, index, date);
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
