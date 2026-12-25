import { getContext, setContext } from 'svelte';
import { SvelteSet } from 'svelte/reactivity';
import type { Abilities, AccountInfo, Folio, TagCount, TaskEntry, WorkspaceInfo } from './backend';
import { dropTarget, stepTarget, type DropZone } from './components/tree';
import { today } from './dates';
import { message } from './errors';
import { normalizeTag } from './index/tags';
import { exportPage, printPage, sharePage } from './portability';
import { SyncedDoc } from './sync/SyncedDoc';
import { pagePlace, Tabs, type Place } from './tabs.svelte';
import { closeTopLayer } from './touch/layers';
import { setTaskChecked } from './tasks/tasks';
import { displayTitle, type Workspace } from './workspace/workspace.svelte';

const LAST_PAGE_KEY = 'folio.lastPage';
const TABS_KEY = 'folio.tabs';
const EXPANDED_KEY = 'folio.expanded';
const RECENT_KEY = 'folio.recent';
const RECENT_LIMIT = 30;
const TOAST_MS = 4000;
const KEY = Symbol('app-ui');
const READ_ONLY = 'You can only view this workspace.';

export type Dialog =
  | { kind: 'sign-in' }
  | { kind: 'invite'; link?: string; scan?: boolean }
  | { kind: 'new-workspace' }
  | { kind: 'share' }
  | { kind: 'account'; account: AccountInfo }
  | { kind: 'transfer'; pageId?: string; from?: string; to?: string };

export interface AppUiOptions {
  folio?: Folio | null;
  workspaces?: () => WorkspaceInfo[];
  switchTo?: (id: string) => Promise<void>;
}

export type PageAction =
  | 'open-in-new-tab'
  | 'add-subpage'
  | 'add-database'
  | 'rename'
  | 'icon'
  | 'up'
  | 'down'
  | 'indent'
  | 'outdent'
  | 'trash'
  | 'restore'
  | 'delete-forever'
  | 'export-markdown'
  | 'export-html'
  | 'share-text'
  | 'share-file'
  | 'print'
  | 'make-template'
  | 'unmake-template'
  | 'use-template'
  | 'transfer';

export class AppUi {
  tabs: Tabs;
  expanded: SvelteSet<string>;
  renamingId = $state<string | null>(null);
  menu = $state<{ pageId: string; anchor: HTMLElement; inTree: boolean } | null>(null);
  iconPicker = $state<{ pageId: string; anchor: HTMLElement } | null>(null);
  drag = $state<{ id: string; overId: string | null; zone: DropZone | null } | null>(null);
  focusTitleFor = $state<string | null>(null);
  focusBodyFor = $state<string | null>(null);
  revealTask = $state<{ pageId: string; position: number } | null>(null);
  recent = $state<string[]>([]);
  palette = $state<'pages' | 'commands' | null>(null);
  scrollTops = new Map<string, number>();
  returning = false;
  flushPage: () => Promise<void> = async () => {};
  titleHidden = $state(false);
  tags = $state.raw<TagCount[]>([]);
  tagFilter = $state<string | null>(null);
  taggedPages = $state.raw<string[]>([]);
  toast = $state<string | null>(null);
  sidebarRequests = $state(0);
  dialog = $state<Dialog | null>(null);
  dock = $state.raw<HTMLElement | null>(null);
  onStep: (opened: boolean) => void = () => {};
  readonly folio: Folio | null;
  readonly #workspaces: () => WorkspaceInfo[];
  readonly #switchTo: (id: string) => Promise<void>;
  #toastTimer: ReturnType<typeof setTimeout> | undefined;
  #indexRequest = 0;
  #daily: Promise<void> | null = null;

  constructor(
    readonly workspace: Workspace,
    { folio = null, workspaces = () => [workspace.info], switchTo = async () => {} }: AppUiOptions = {},
  ) {
    this.folio = folio;
    this.#workspaces = workspaces;
    this.#switchTo = switchTo;
    this.expanded = new SvelteSet<string>(readJson<string[]>(workspace.storageKey(EXPANDED_KEY)) ?? []);
    this.recent = readJson<string[]>(workspace.storageKey(RECENT_KEY)) ?? [];
    const last = readJson<string>(workspace.storageKey(LAST_PAGE_KEY));
    const usable = (id: string | null) => !!id && workspace.byId.has(id);
    const current = usable(last) ? last : (workspace.tree[0]?.page.id ?? null);
    const open = (readJson<string[]>(workspace.storageKey(TABS_KEY)) ?? []).filter(usable);
    if (current && !open.includes(current)) open.push(current);
    this.tabs = new Tabs(open.map(pagePlace), open.indexOf(current ?? ''));
    if (current) this.recent = [current, ...this.recent.filter((id) => id !== current)];
    workspace.presence?.set('page', this.currentId);
  }

  get currentId(): string | null {
    return this.tabs.place.page;
  }

  get tasksOpen(): boolean {
    return this.tabs.place.tasks;
  }

  get searchQuery(): string | null {
    return this.tabs.place.search;
  }

  get shownPage(): string | null {
    return this.tasksOpen || this.searchQuery !== null ? null : this.currentId;
  }

  get workspaces(): WorkspaceInfo[] {
    return this.#workspaces();
  }

  get can(): Abilities {
    return this.folio?.can ?? { privateNotes: true, manyServers: false, mirror: true, backButton: false, scan: false, share: false };
  }

  get canEdit(): boolean {
    return this.workspace.canEdit;
  }

  switchTo(id: string): Promise<void> {
    return this.#switchTo(id);
  }

  async flush(): Promise<void> {
    await Promise.all([this.workspace.meta.flush(), this.flushPage()]);
  }

  guard(): boolean {
    if (!this.workspace.canEdit) this.notify(READ_ONLY);
    return this.workspace.canEdit;
  }

  open(id: string | null, { newTab = false }: { newTab?: boolean } = {}) {
    if (newTab) this.tabs.add(pagePlace(id));
    if (newTab || this.tabs.go(pagePlace(id))) this.onStep(true);
    if (id) {
      for (const a of this.workspace.ancestors(id)) this.expanded.add(a.id);
      this.#saveExpanded();
    }
    this.#arrive();
  }

  openBehind(id: string) {
    this.tabs.add(pagePlace(id), false);
    this.#saveTabs();
  }

  usable = (place: Place): boolean => place.page === null || this.workspace.byId.has(place.page);

  placeName(place: Place): string {
    if (place.search !== null) return 'Search';
    if (place.tasks) return 'Tasks';
    return place.page ? displayTitle(this.workspace.byId.get(place.page)) : 'Start';
  }

  travel(direction: 'back' | 'forward') {
    if (!this.tabs.travel(direction, this.usable)) return;
    this.#arrive(true);
    this.onStep(direction === 'forward');
  }

  stepBack(): boolean {
    if (closeTopLayer()) return true;
    if (!this.tabs.travel('back', this.usable) && !this.tabs.leave()) return false;
    this.#arrive(true);
    return true;
  }

  stepForward() {
    if (this.tabs.travel('forward', this.usable)) this.#arrive(true);
  }

  newTab() {
    this.open(null, { newTab: true });
  }

  selectTab(id: number) {
    this.tabs.select(id);
    this.#arrive(true);
  }

  selectTabAt(index: number) {
    this.tabs.selectAt(index);
    this.#arrive(true);
  }

  stepTab(by: 1 | -1) {
    this.tabs.step(by);
    this.#arrive(true);
  }

  closeTab(id = this.tabs.activeId) {
    this.tabs.close(id);
    this.#arrive(true);
  }

  closeOtherTabs(id = this.tabs.activeId) {
    this.tabs.closeOthers(id);
    this.selectTab(id);
  }

  reopenTab() {
    if (this.tabs.reopen(this.usable)) this.#arrive(true);
  }

  moveTab(id: number, to: number) {
    this.tabs.move(id, to);
    this.#saveTabs();
  }

  pruneTabs() {
    this.tabs.prune(this.usable);
    this.#saveTabs();
  }

  #arrive(returning = false) {
    const id = this.currentId;
    this.returning = returning;
    this.workspace.presence?.set('page', id);
    if (id && id !== this.recent[0]) {
      this.recent = [id, ...this.recent.filter((r) => r !== id)].slice(0, RECENT_LIMIT);
      writeJson(this.workspace.storageKey(RECENT_KEY), this.recent);
    }
    writeJson(this.workspace.storageKey(LAST_PAGE_KEY), id);
    this.#saveTabs();
  }

  #saveTabs() {
    const pages = this.tabs.list.map((t) => t.place.page).filter((page) => page !== null);
    writeJson(this.workspace.storageKey(TABS_KEY), [...new Set(pages)]);
  }

  createTitled(title: string, parentId: string | null = null): string {
    if (!this.guard()) return '';
    const id = this.workspace.create(parentId, undefined, title.trim());
    if (parentId) {
      this.expanded.add(parentId);
      this.#saveExpanded();
    }
    return id;
  }

  openSearch(query = '') {
    this.palette = null;
    const place = { page: this.currentId, search: query, tasks: false };
    if (this.searchQuery === null) {
      this.tabs.go(place);
      this.onStep(true);
    } else this.tabs.amend(place);
  }

  closeSearch() {
    if (this.tabs.canGo('back', this.usable)) this.travel('back');
    else this.open(this.currentId);
  }

  openTasks() {
    this.palette = null;
    if (this.tabs.go({ page: this.currentId, search: null, tasks: true })) this.onStep(true);
  }

  openTask(task: Pick<TaskEntry, 'pageId' | 'position'>) {
    this.revealTask = { pageId: task.pageId, position: task.position };
    this.open(task.pageId);
  }

  async setTaskDone(task: TaskEntry, checked: boolean): Promise<boolean> {
    if (!this.guard()) return false;
    try {
      const synced = await SyncedDoc.open(this.workspace.backend, task.pageId);
      try {
        if (setTaskChecked(synced.doc, task, checked)) return true;
      } finally {
        await synced.close();
      }
      this.notify('That task changed on its page. Open the page to check it off.');
    } catch (e) {
      this.notify(`Couldn't update the task: ${message(e)}`);
    }
    return false;
  }

  openDaily(date = today()): Promise<void> {
    if (!this.workspace.canEdit) {
      const existing = this.workspace.dailyNotes.get(date);
      if (existing) this.open(existing);
      else this.notify(`There's no daily note for ${date}, and you can only view this workspace.`);
      return Promise.resolve();
    }
    this.#daily ??= (async () => {
      try {
        const id = await this.workspace.createDailyNote(date);
        const journal = this.workspace.journalId;
        if (journal) {
          this.expanded.add(journal);
          this.#saveExpanded();
        }
        this.open(id);
        this.focusBodyFor = id;
      } catch (e) {
        this.notify(`Couldn't open the daily note: ${message(e)}`);
      } finally {
        this.#daily = null;
      }
    })();
    return this.#daily;
  }

  async newFromTemplate(templateId: string, parentId: string | null = null): Promise<string | null> {
    if (!this.guard()) return null;
    try {
      const id = await this.workspace.createFromTemplate(templateId, { parentId });
      if (parentId) this.expanded.add(parentId);
      this.expand(id);
      this.open(id);
      this.focusTitleFor = id;
      return id;
    } catch (e) {
      this.notify(`Couldn't use that template: ${message(e)}`);
      return null;
    }
  }

  filterByTag(tag: string | null) {
    this.tagFilter = tag === null ? null : normalizeTag(tag);
    this.taggedPages = [];
    if (this.tagFilter) this.sidebarRequests++;
    void this.refreshIndexed();
  }

  async refreshIndexed() {
    const request = ++this.#indexRequest;
    const backend = this.workspace.backend;
    const filter = this.tagFilter;
    try {
      const [tags, tagged] = await Promise.all([backend.tags(), filter ? backend.pagesWithTag(filter) : []]);
      if (request !== this.#indexRequest) return;
      this.tags = tags;
      this.taggedPages = tagged;
    } catch (e) {
      if (request === this.#indexRequest) this.notify(`Couldn't load tags: ${message(e)}`);
    }
  }

  async rebuildIndex() {
    try {
      await this.workspace.backend.rebuildIndex();
      this.notify('Search index rebuilt.');
    } catch (e) {
      this.notify(`Couldn't rebuild the search index: ${message(e)}`);
    }
  }

  notify(message: string) {
    this.toast = message;
    clearTimeout(this.#toastTimer);
    this.#toastTimer = setTimeout(() => (this.toast = null), TOAST_MS);
  }

  newPage(parentId: string | null = null) {
    if (!this.guard()) return;
    const id = this.workspace.create(parentId);
    if (parentId) this.expanded.add(parentId);
    this.open(id);
    this.focusTitleFor = id;
  }

  async newDatabase(parentId: string | null = null, open = true): Promise<string | null> {
    if (!this.guard()) return null;
    try {
      const id = await this.workspace.createDatabase(parentId);
      if (parentId) {
        this.expanded.add(parentId);
        this.#saveExpanded();
      }
      if (open) {
        this.open(id);
        this.focusTitleFor = id;
      }
      return id;
    } catch (e) {
      this.notify(`Couldn't create the database: ${message(e)}`);
      return null;
    }
  }

  expand(id: string) {
    this.expanded.add(id);
    this.#saveExpanded();
  }

  toggleExpanded(id: string) {
    if (this.expanded.has(id)) this.expanded.delete(id);
    else this.expanded.add(id);
    this.#saveExpanded();
  }

  drop(dragId: string, targetId: string | null, zone: DropZone) {
    if (!this.guard()) return;
    const target =
      targetId === null ? { parentId: null, index: Infinity } : dropTarget(this.workspace.tree, dragId, targetId, zone);
    if (!target) return;
    if (this.workspace.move(dragId, target.parentId, target.index) && target.parentId) {
      this.expanded.add(target.parentId);
      this.#saveExpanded();
    }
  }

  async run(action: PageAction, pageId: string, anchor?: HTMLElement) {
    const ws = this.workspace;
    this.menu = null;
    if (!READ_ONLY_ACTIONS.includes(action) && !this.guard()) return;
    switch (action) {
      case 'open-in-new-tab':
        this.open(pageId, { newTab: true });
        break;
      case 'add-subpage':
        this.newPage(pageId);
        break;
      case 'add-database':
        await this.newDatabase(pageId);
        break;
      case 'rename':
        this.renamingId = pageId;
        break;
      case 'icon':
        if (anchor) this.iconPicker = { pageId, anchor };
        break;
      case 'up':
      case 'down':
      case 'indent':
      case 'outdent': {
        const target = stepTarget(ws.tree, pageId, action);
        if (target && ws.move(pageId, target.parentId, target.index) && target.parentId) {
          this.expanded.add(target.parentId);
          this.#saveExpanded();
        }
        break;
      }
      case 'trash':
        ws.trashPage(pageId);
        if (this.currentId && ws.isTrashed(this.currentId) && this.currentId !== pageId) {
          this.open(pageId);
        }
        break;
      case 'restore':
        ws.restore(pageId);
        break;
      case 'export-markdown':
        await exportPage(this, pageId, 'markdown');
        break;
      case 'export-html':
        await exportPage(this, pageId, 'html');
        break;
      case 'share-text':
        await sharePage(this, pageId, 'markdown');
        break;
      case 'share-file':
        await sharePage(this, pageId, 'html');
        break;
      case 'print':
        if (this.currentId === pageId) await printPage(this);
        break;
      case 'make-template':
        ws.setKind(pageId, 'template');
        this.notify('This page is now a template. Use it from the New menu next to Pages, or by typing / on any page.');
        break;
      case 'unmake-template':
        ws.setKind(pageId, 'page');
        if (ws.settings.dailyTemplateId === pageId) ws.setSetting('dailyTemplateId', null);
        break;
      case 'use-template':
        await this.newFromTemplate(pageId);
        break;
      case 'transfer':
        this.dialog = { kind: 'transfer', pageId, from: ws.info.id };
        break;
      case 'delete-forever': {
        const removed = this.currentId === pageId || ws.ancestors(this.currentId ?? '').some((p) => p.id === pageId);
        await ws.deleteForever(pageId);
        if (removed) this.open(ws.tree[0]?.page.id ?? null);
        break;
      }
    }
  }

  #saveExpanded() {
    writeJson(this.workspace.storageKey(EXPANDED_KEY), [...this.expanded]);
  }
}

export const READ_ONLY_ACTIONS: PageAction[] = ['open-in-new-tab', 'share-text', 'share-file', 'export-markdown', 'export-html', 'print', 'transfer'];

export function setAppUi(ui: AppUi) {
  setContext(KEY, ui);
}

export function getAppUi(): AppUi {
  return getContext<AppUi>(KEY);
}

function readJson<T>(key: string): T | null {
  try {
    const raw = localStorage.getItem(key);
    return raw ? (JSON.parse(raw) as T) : null;
  } catch {
    return null;
  }
}

function writeJson(key: string, value: unknown) {
  try {
    localStorage.setItem(key, JSON.stringify(value));
  } catch {}
}
