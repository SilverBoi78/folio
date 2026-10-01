import { getContext, setContext } from 'svelte';
import { SvelteSet } from 'svelte/reactivity';
import { dropTarget, stepTarget, type DropZone } from './components/tree';
import type { Workspace } from './workspace/workspace.svelte';

const LAST_PAGE_KEY = 'folio.lastPage';
const EXPANDED_KEY = 'folio.expanded';
const KEY = Symbol('app-ui');

export type PageAction =
  | 'add-subpage'
  | 'rename'
  | 'icon'
  | 'up'
  | 'down'
  | 'indent'
  | 'outdent'
  | 'trash'
  | 'restore'
  | 'delete-forever';

/** UI state shared by the sidebar, top bar and page: what's open, menus, drag and drop. */
export class AppUi {
  currentId = $state<string | null>(null);
  expanded = new SvelteSet<string>(readJson<string[]>(EXPANDED_KEY) ?? []);
  renamingId = $state<string | null>(null);
  menu = $state<{ pageId: string; anchor: HTMLElement; inTree: boolean } | null>(null);
  iconPicker = $state<{ pageId: string; anchor: HTMLElement } | null>(null);
  drag = $state<{ id: string; overId: string | null; zone: DropZone | null } | null>(null);
  /** Asks the open page to focus its title (after creating a page). */
  focusTitleFor = $state<string | null>(null);

  constructor(readonly workspace: Workspace) {
    const last = readJson<string>(LAST_PAGE_KEY);
    const usable = (id: string | null) => !!id && workspace.byId.has(id);
    this.currentId = usable(last) ? last : (workspace.tree[0]?.page.id ?? null);
  }

  open(id: string | null) {
    this.currentId = id;
    if (id) {
      for (const a of this.workspace.ancestors(id)) this.expanded.add(a.id);
      this.#saveExpanded();
    }
    writeJson(LAST_PAGE_KEY, id);
  }

  /** Creates a page (under `parentId` when given), opens it and focuses its title. */
  newPage(parentId: string | null = null) {
    const id = this.workspace.create(parentId);
    if (parentId) this.expanded.add(parentId);
    this.open(id);
    this.focusTitleFor = id;
  }

  toggleExpanded(id: string) {
    if (this.expanded.has(id)) this.expanded.delete(id);
    else this.expanded.add(id);
    this.#saveExpanded();
  }

  drop(dragId: string, targetId: string | null, zone: DropZone) {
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
    switch (action) {
      case 'add-subpage':
        this.newPage(pageId);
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
          this.open(pageId); // the open page went to the trash with its parent: show where it went
        }
        break;
      case 'restore':
        ws.restore(pageId);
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
    writeJson(EXPANDED_KEY, [...this.expanded]);
  }
}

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
  } catch {
    // Storage unavailable: only this session remembers it.
  }
}
