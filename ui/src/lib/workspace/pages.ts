import { generateKeyBetween, generateNKeysBetween } from 'fractional-indexing';
import * as Y from 'yjs';

const KINDS = ['page', 'database', 'template'] as const;

export type PageKind = (typeof KINDS)[number];

export interface PageMeta {
  id: string;
  title: string;
  icon: string;
  parentId: string | null;
  order: string;
  kind: PageKind;
  createdAt: number;
  trashedAt: number | null;
}

export interface WorkspaceSettings {
  journalId: string | null;
  dailyTemplateId: string | null;
  welcomed: boolean;
}

export type SettingKey = keyof WorkspaceSettings;

export interface TreeNode {
  page: PageMeta;
  children: TreeNode[];
}

export function pagesMap(doc: Y.Doc): Y.Map<Y.Map<unknown>> {
  return doc.getMap('pages');
}

export function settingsMap(doc: Y.Doc): Y.Map<unknown> {
  return doc.getMap('settings');
}

export function readSettings(doc: Y.Doc): WorkspaceSettings {
  const map = settingsMap(doc);
  const id = (key: string) => (typeof map.get(key) === 'string' && map.get(key) ? (map.get(key) as string) : null);
  return { journalId: id('journalId'), dailyTemplateId: id('dailyTemplateId'), welcomed: map.get('welcomed') === true };
}

export function readPages(doc: Y.Doc): PageMeta[] {
  const pages: PageMeta[] = [];
  for (const [id, entry] of pagesMap(doc)) {
    if (entry instanceof Y.Map) pages.push(readPage(id, entry));
  }
  return breakCycles(pages);
}

function readPage(id: string, entry: Y.Map<unknown>): PageMeta {
  const parentId = entry.get('parentId');
  return {
    id,
    title: str(entry.get('title')),
    icon: str(entry.get('icon')),
    parentId: typeof parentId === 'string' ? parentId : null,
    order: str(entry.get('order')),
    kind: KINDS.find((k) => k === entry.get('kind')) ?? 'page',
    createdAt: num(entry.get('createdAt')) ?? 0,
    trashedAt: num(entry.get('trashedAt')),
  };
}

export function watchPages(doc: Y.Doc, onPages: (pages: PageMeta[]) => void) {
  const map = pagesMap(doc);
  const read = new Map<string, PageMeta>();
  let cut = new Set<string>();

  const reread = (id: string): boolean => {
    const before = read.get(id);
    const entry = map.get(id);
    if (!(entry instanceof Y.Map)) return read.delete(id);
    const page = readPage(id, entry);
    read.set(id, page);
    return !before || before.parentId !== page.parentId;
  };
  const publish = (moved: boolean) => {
    const pages = [...read.values()];
    if (moved) cut = cycleBreaks(pages);
    onPages(withoutParents(pages, cut));
  };

  for (const id of map.keys()) reread(id);
  publish(true);
  map.observeDeep((events) => {
    const changed = new Set<string>();
    for (const event of events) {
      if (event.target === map) event.changes.keys.forEach((_, id) => changed.add(id));
      else changed.add(String(event.path[0]));
    }
    let moved = false;
    for (const id of changed) moved = reread(id) || moved;
    publish(moved);
  });
}

type Linked = { id: string; parentId: string | null };

export function breakCycles<T extends Linked>(pages: T[]): T[] {
  return withoutParents(pages, cycleBreaks(pages));
}

function withoutParents<T extends Linked>(pages: T[], cut: Set<string>): T[] {
  return cut.size ? pages.map((p) => (cut.has(p.id) ? { ...p, parentId: null } : p)) : pages;
}

function cycleBreaks<T extends Linked>(pages: T[]): Set<string> {
  const sorted = [...pages].sort((a, b) => (a.id < b.id ? -1 : a.id > b.id ? 1 : 0));
  const byId = new Map(sorted.map((p) => [p.id, p]));
  const cut = new Set<string>();
  const done = new Set<string>();
  for (const start of sorted) {
    const path: T[] = [];
    const onPath = new Map<string, number>();
    for (let p: T | undefined = start; p && !done.has(p.id); ) {
      const at = onPath.get(p.id);
      if (at !== undefined) {
        const loop = path.slice(at);
        cut.add(loop.reduce((min, q) => (q.id < min.id ? q : min)).id);
        break;
      }
      onPath.set(p.id, path.length);
      path.push(p);
      p = p.parentId && !cut.has(p.id) ? byId.get(p.parentId) : undefined;
    }
    for (const p of path) done.add(p.id);
  }
  return cut;
}

export function compareSiblings(a: PageMeta, b: PageMeta): number {
  if (a.order !== b.order) return a.order < b.order ? -1 : 1;
  return a.id < b.id ? -1 : a.id > b.id ? 1 : 0;
}

export function buildTree(pages: PageMeta[]): TreeNode[] {
  const byId = new Map(pages.map((p) => [p.id, p]));
  const hidden = new Map<string, boolean>();
  const isHidden = (p: PageMeta): boolean => {
    const known = hidden.get(p.id);
    if (known !== undefined) return known;
    hidden.set(p.id, false);
    const parent = p.parentId ? byId.get(p.parentId) : undefined;
    const result = p.trashedAt !== null || (!!parent && (parent.kind === 'database' || isHidden(parent)));
    hidden.set(p.id, result);
    return result;
  };
  const nodes = new Map<string, TreeNode>();
  for (const p of pages) {
    if (!isHidden(p)) nodes.set(p.id, { page: p, children: [] });
  }

  const roots: TreeNode[] = [];
  for (const node of nodes.values()) {
    const parent = node.page.parentId ? nodes.get(node.page.parentId) : undefined;
    (parent ? parent.children : roots).push(node);
  }
  const sort = (list: TreeNode[]) => {
    list.sort((a, b) => compareSiblings(a.page, b.page));
    list.forEach((n) => sort(n.children));
  };
  sort(roots);
  return roots;
}

export function isTrashed(byId: Map<string, PageMeta>, id: string): boolean {
  let steps = byId.size;
  for (let p = byId.get(id); p && steps > 0; p = p.parentId ? byId.get(p.parentId) : undefined) {
    if (p.trashedAt !== null) return true;
    steps -= 1;
  }
  return false;
}

export function insideTemplate(byId: Map<string, PageMeta>, id: string): boolean {
  return byId.get(id)?.kind === 'template' || ancestors(byId, id).some((p) => p.kind === 'template');
}

export function insideDatabase(byId: Map<string, PageMeta>, id: string): boolean {
  return ancestors(byId, id).some((p) => p.kind === 'database');
}

export function databaseOf(byId: Map<string, PageMeta>, id: string): string | null {
  const parentId = byId.get(id)?.parentId;
  return parentId && byId.get(parentId)?.kind === 'database' ? parentId : null;
}

export function ancestors(byId: Map<string, PageMeta>, id: string): PageMeta[] {
  const chain: PageMeta[] = [];
  const seen = new Set([id]);
  for (let p = parentOf(byId, id); p && !seen.has(p.id); p = parentOf(byId, p.id)) {
    chain.unshift(p);
    seen.add(p.id);
  }
  return chain;
}

export function subtreeIds(pages: PageMeta[], ...roots: string[]): string[] {
  const children = new Map<string, string[]>();
  for (const p of pages) {
    if (!p.parentId) continue;
    const siblings = children.get(p.parentId);
    if (siblings) siblings.push(p.id);
    else children.set(p.parentId, [p.id]);
  }
  const found = new Set<string>();
  const visit = (id: string) => {
    if (found.has(id)) return;
    found.add(id);
    children.get(id)?.forEach(visit);
  };
  roots.forEach(visit);
  return [...found];
}

export interface NewPage {
  id: string;
  parentId?: string | null;
  index?: number;
  title?: string;
  icon?: string;
  kind?: PageKind;
  now?: number;
}

export function createPage(
  doc: Y.Doc,
  { id, parentId = null, index, title = '', icon = '', kind = 'page', now = Date.now() }: NewPage,
) {
  doc.transact(() => {
    const order = orderAt(doc, parentId, index ?? Infinity, id);
    const entry = new Y.Map<unknown>();
    pagesMap(doc).set(id, entry);
    entry.set('title', title);
    entry.set('icon', icon);
    entry.set('parentId', parentId);
    entry.set('order', order);
    entry.set('kind', kind);
    entry.set('createdAt', now);
    entry.set('trashedAt', null);
  });
}

export function setTitle(doc: Y.Doc, id: string, title: string) {
  const entry = pagesMap(doc).get(id);
  if (entry && entry.get('title') !== title) entry.set('title', title);
}

export function setKind(doc: Y.Doc, id: string, kind: PageKind) {
  const entry = pagesMap(doc).get(id);
  if (entry && entry.get('kind') !== kind) entry.set('kind', kind);
}

export function setIcon(doc: Y.Doc, id: string, icon: string) {
  pagesMap(doc).get(id)?.set('icon', icon);
}

export function movePage(doc: Y.Doc, id: string, parentId: string | null, index: number): boolean {
  const entry = pagesMap(doc).get(id);
  if (!entry) return false;
  const byId = new Map(readPages(doc).map((p) => [p.id, p]));
  if (parentId !== null && (parentId === id || ancestors(byId, parentId).some((p) => p.id === id))) return false;
  doc.transact(() => {
    entry.set('order', orderAt(doc, parentId, index, id));
    if ((entry.get('parentId') ?? null) !== parentId) entry.set('parentId', parentId);
  });
  return true;
}

export function trashPage(doc: Y.Doc, id: string, now = Date.now()) {
  pagesMap(doc).get(id)?.set('trashedAt', now);
}

export function restorePage(doc: Y.Doc, id: string) {
  const entry = pagesMap(doc).get(id);
  if (!entry) return;
  doc.transact(() => {
    entry.set('trashedAt', null);
    const pages = readPages(doc);
    const byId = new Map(pages.map((p) => [p.id, p]));
    const parentId = byId.get(id)?.parentId;
    if (parentId && (!byId.has(parentId) || isTrashed(byId, parentId))) {
      entry.set('order', orderAt(doc, null, Infinity, id));
      entry.set('parentId', null);
    }
  });
}

export function deletePagesForever(doc: Y.Doc, ...roots: string[]): string[] {
  const ids = subtreeIds(readPages(doc), ...roots);
  doc.transact(() => ids.forEach((pid) => pagesMap(doc).delete(pid)));
  return ids;
}

export function trashedPages(pages: PageMeta[]): PageMeta[] {
  return pages.filter((p) => p.trashedAt !== null).sort((a, b) => (b.trashedAt ?? 0) - (a.trashedAt ?? 0));
}

function orderAt(doc: Y.Doc, parentId: string | null, index: number, movingId: string): string {
  const pages = readPages(doc);
  const byId = new Map(pages.map((p) => [p.id, p]));
  const siblings = pages
    .filter((p) => (p.parentId ?? null) === parentId && p.id !== movingId && !isTrashed(byId, p.id))
    .sort(compareSiblings);
  const at = Math.max(0, Math.min(index, siblings.length));
  const before = siblings[at - 1]?.order ?? null;
  const after = siblings[at]?.order ?? null;
  if (before === null || after === null || before < after) return generateKeyBetween(before, after);

  const keys = generateNKeysBetween(null, null, siblings.length + 1);
  siblings.forEach((s, i) => pagesMap(doc).get(s.id)?.set('order', keys[i < at ? i : i + 1]));
  return keys[at];
}

function parentOf(byId: Map<string, PageMeta>, id: string): PageMeta | undefined {
  const parentId = byId.get(id)?.parentId;
  return parentId ? byId.get(parentId) : undefined;
}

function str(v: unknown): string {
  return typeof v === 'string' ? v : '';
}

function num(v: unknown): number | null {
  return typeof v === 'number' && Number.isFinite(v) ? v : null;
}
