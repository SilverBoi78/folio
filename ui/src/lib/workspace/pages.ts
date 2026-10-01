// The page tree, stored in the workspace meta doc (PLAN.md, "Data model").
//
// `pages` is a Y.Map from page id to a Y.Map of that page's fields. Each page
// keeps its own parent id and a fractional-index `order` key instead of living
// in nested arrays, so concurrent moves can never duplicate a page. Each field
// is its own map entry, so a rename and a move made at the same time both win.

import { generateKeyBetween, generateNKeysBetween } from 'fractional-indexing';
import * as Y from 'yjs';

export type PageKind = 'page' | 'database' | 'template';

export interface PageMeta {
  id: string;
  title: string;
  /** An emoji, or '' for the default page icon. */
  icon: string;
  parentId: string | null;
  order: string;
  kind: PageKind;
  createdAt: number;
  /** When the page itself was moved to the trash (its children go with it). */
  trashedAt: number | null;
}

export interface TreeNode {
  page: PageMeta;
  children: TreeNode[];
}

export function pagesMap(doc: Y.Doc): Y.Map<Y.Map<unknown>> {
  return doc.getMap('pages');
}

/** A plain snapshot of every page, including trashed ones. */
export function readPages(doc: Y.Doc): PageMeta[] {
  const pages: PageMeta[] = [];
  for (const [id, entry] of pagesMap(doc)) {
    if (!(entry instanceof Y.Map)) continue;
    pages.push({
      id,
      title: str(entry.get('title')),
      icon: str(entry.get('icon')),
      parentId: typeof entry.get('parentId') === 'string' ? (entry.get('parentId') as string) : null,
      order: str(entry.get('order')),
      kind: (['page', 'database', 'template'] as const).find((k) => k === entry.get('kind')) ?? 'page',
      createdAt: num(entry.get('createdAt')) ?? 0,
      trashedAt: num(entry.get('trashedAt')),
    });
  }
  return pages;
}

/** Siblings are sorted by order key; ties (from concurrent inserts) by id. */
export function compareSiblings(a: PageMeta, b: PageMeta): number {
  if (a.order !== b.order) return a.order < b.order ? -1 : 1;
  return a.id < b.id ? -1 : a.id > b.id ? 1 : 0;
}

/**
 * The live (not trashed) pages as a tree. Pages whose parent no longer exists
 * show at the top level, so nothing is ever unreachable.
 */
export function buildTree(pages: PageMeta[]): TreeNode[] {
  const byId = new Map(pages.map((p) => [p.id, p]));
  const nodes = new Map<string, TreeNode>();
  for (const p of pages) if (!isTrashed(byId, p.id)) nodes.set(p.id, { page: p, children: [] });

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

/** Whether a page is in the trash, directly or because an ancestor is. */
export function isTrashed(byId: Map<string, PageMeta>, id: string): boolean {
  const seen = new Set<string>();
  for (let p = byId.get(id); p && !seen.has(p.id); p = p.parentId ? byId.get(p.parentId) : undefined) {
    if (p.trashedAt !== null) return true;
    seen.add(p.id);
  }
  return false;
}

/** Ancestors of a page, root first (not including the page itself). */
export function ancestors(byId: Map<string, PageMeta>, id: string): PageMeta[] {
  const chain: PageMeta[] = [];
  const seen = new Set([id]);
  for (let p = parentOf(byId, id); p && !seen.has(p.id); p = parentOf(byId, p.id)) {
    chain.unshift(p);
    seen.add(p.id);
  }
  return chain;
}

/** The ids of a page and everything below it. */
export function subtreeIds(pages: PageMeta[], id: string): string[] {
  const children = new Map<string, string[]>();
  for (const p of pages) {
    if (p.parentId) children.set(p.parentId, [...(children.get(p.parentId) ?? []), p.id]);
  }
  const out: string[] = [];
  const visit = (pid: string) => {
    if (out.includes(pid)) return;
    out.push(pid);
    children.get(pid)?.forEach(visit);
  };
  visit(id);
  return out;
}

export interface NewPage {
  id: string;
  parentId?: string | null;
  /** Position among the parent's live children; defaults to the end. */
  index?: number;
  title?: string;
  icon?: string;
  now?: number;
}

export function createPage(doc: Y.Doc, { id, parentId = null, index, title = '', icon = '', now = Date.now() }: NewPage) {
  doc.transact(() => {
    const order = orderAt(doc, parentId, index ?? Infinity, id);
    const entry = new Y.Map<unknown>();
    pagesMap(doc).set(id, entry);
    entry.set('title', title);
    entry.set('icon', icon);
    entry.set('parentId', parentId);
    entry.set('order', order);
    entry.set('kind', 'page');
    entry.set('createdAt', now);
    entry.set('trashedAt', null);
  });
}

export function setTitle(doc: Y.Doc, id: string, title: string) {
  const entry = pagesMap(doc).get(id);
  if (entry && entry.get('title') !== title) entry.set('title', title);
}

export function setIcon(doc: Y.Doc, id: string, icon: string) {
  pagesMap(doc).get(id)?.set('icon', icon);
}

/**
 * Moves a page under `parentId` (null for the top level) at `index` among
 * that parent's live children. Returns false, changing nothing, when the move
 * would put a page inside itself.
 */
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

/**
 * Takes a page out of the trash. If its old parent is gone or still in the
 * trash, it comes back at the top level instead of staying hidden.
 */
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

/** Removes a page and everything below it from the tree. Returns the removed ids. */
export function deletePageForever(doc: Y.Doc, id: string): string[] {
  const ids = subtreeIds(readPages(doc), id);
  doc.transact(() => ids.forEach((pid) => pagesMap(doc).delete(pid)));
  return ids;
}

/** The pages placed in the trash directly, newest first. */
export function trashedPages(pages: PageMeta[]): PageMeta[] {
  return pages.filter((p) => p.trashedAt !== null).sort((a, b) => (b.trashedAt ?? 0) - (a.trashedAt ?? 0));
}

/**
 * An order key for position `index` among the live children of `parentId`
 * (ignoring `movingId` itself). If the neighbors' keys collide, which only
 * happens after concurrent inserts, the siblings are renumbered first.
 */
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
