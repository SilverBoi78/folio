/// <reference types="node" />
import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { describe, expect, it } from 'vitest';
import * as Y from 'yjs';
import {
  ancestors,
  breakCycles,
  buildTree,
  createPage,
  deletePagesForever,
  movePage,
  readPages,
  restorePage,
  setIcon,
  setTitle,
  trashedPages,
  trashPage,
  watchPages,
  type PageMeta,
  type TreeNode,
} from './pages';

function shape(nodes: TreeNode[]): unknown[] {
  return nodes.flatMap((n) => (n.children.length ? [n.page.title, shape(n.children)] : [n.page.title]));
}

function workspace(...titles: string[]): Y.Doc {
  const doc = new Y.Doc();
  for (const t of titles) createPage(doc, { id: t, title: t });
  return doc;
}

const tree = (doc: Y.Doc) => shape(buildTree(readPages(doc)));

describe('page tree', () => {
  it('creates pages at the end, or at an index', () => {
    const doc = workspace('A', 'B');
    createPage(doc, { id: 'C', title: 'C', index: 1 });
    createPage(doc, { id: 'A1', title: 'A1', parentId: 'A' });
    expect(tree(doc)).toEqual(['A', ['A1'], 'C', 'B']);
  });

  it('renames and sets icons', () => {
    const doc = workspace('A');
    setTitle(doc, 'A', 'Alpha');
    setIcon(doc, 'A', '🚀');
    expect(readPages(doc)[0]).toMatchObject({ title: 'Alpha', icon: '🚀', kind: 'page', trashedAt: null });
  });

  it('moves pages between parents and positions', () => {
    const doc = workspace('A', 'B', 'C');
    expect(movePage(doc, 'C', null, 0)).toBe(true);
    expect(tree(doc)).toEqual(['C', 'A', 'B']);
    expect(movePage(doc, 'A', 'B', 0)).toBe(true);
    expect(tree(doc)).toEqual(['C', 'B', ['A']]);
    expect(movePage(doc, 'C', 'B', 1)).toBe(true);
    expect(tree(doc)).toEqual(['B', ['A', 'C']]);
  });

  it('refuses to move a page inside itself', () => {
    const doc = workspace('A');
    createPage(doc, { id: 'A1', title: 'A1', parentId: 'A' });
    expect(movePage(doc, 'A', 'A', 0)).toBe(false);
    expect(movePage(doc, 'A', 'A1', 0)).toBe(false);
    expect(tree(doc)).toEqual(['A', ['A1']]);
  });

  it('lists ancestors root first', () => {
    const doc = workspace('A');
    createPage(doc, { id: 'B', title: 'B', parentId: 'A' });
    createPage(doc, { id: 'C', title: 'C', parentId: 'B' });
    const byId = new Map(readPages(doc).map((p) => [p.id, p]));
    expect(ancestors(byId, 'C').map((p) => p.id)).toEqual(['A', 'B']);
  });

  it('shows pages with a missing parent at the top level', () => {
    const doc = workspace('A');
    createPage(doc, { id: 'orphan', title: 'orphan', parentId: 'gone' });
    expect(tree(doc)).toEqual(['A', 'orphan']);
  });

  it('keeps sibling order when concurrent inserts pick the same key', () => {
    const base = workspace('A', 'B');
    const alice = new Y.Doc();
    const bob = new Y.Doc();
    Y.applyUpdate(alice, Y.encodeStateAsUpdate(base));
    Y.applyUpdate(bob, Y.encodeStateAsUpdate(base));
    createPage(alice, { id: 'x', title: 'x', index: 1 });
    createPage(bob, { id: 'y', title: 'y', index: 1 });
    Y.applyUpdate(alice, Y.encodeStateAsUpdate(bob));
    expect(tree(alice)).toEqual(['A', 'x', 'y', 'B']);

    createPage(alice, { id: 'z', title: 'z', index: 2 });
    expect(tree(alice)).toEqual(['A', 'x', 'z', 'y', 'B']);
  });

  it('merges a concurrent rename and move', () => {
    const base = workspace('A', 'B');
    const alice = new Y.Doc();
    const bob = new Y.Doc();
    Y.applyUpdate(alice, Y.encodeStateAsUpdate(base));
    Y.applyUpdate(bob, Y.encodeStateAsUpdate(base));
    setTitle(alice, 'B', 'Renamed');
    movePage(bob, 'B', 'A', 0);
    Y.applyUpdate(alice, Y.encodeStateAsUpdate(bob));
    Y.applyUpdate(bob, Y.encodeStateAsUpdate(alice));
    expect(tree(alice)).toEqual(['A', ['Renamed']]);
    expect(tree(bob)).toEqual(tree(alice));
  });
});

describe('trash', () => {
  it('hides a trashed page and its children, and restores them', () => {
    const doc = workspace('A', 'B');
    createPage(doc, { id: 'A1', title: 'A1', parentId: 'A' });
    trashPage(doc, 'A', 100);
    expect(tree(doc)).toEqual(['B']);
    expect(trashedPages(readPages(doc)).map((p) => p.id)).toEqual(['A']);

    restorePage(doc, 'A');
    expect(tree(doc)).toEqual(['A', ['A1'], 'B']);
    expect(trashedPages(readPages(doc))).toEqual([]);
  });

  it('restores to the top level when the parent is still in the trash', () => {
    const doc = workspace('A', 'B');
    createPage(doc, { id: 'A1', title: 'A1', parentId: 'A' });
    trashPage(doc, 'A1', 1);
    trashPage(doc, 'A', 2);
    restorePage(doc, 'A1');
    expect(tree(doc)).toEqual(['B', 'A1']);
  });

  it('deletes a page and its descendants forever', () => {
    const doc = workspace('A', 'B');
    createPage(doc, { id: 'A1', title: 'A1', parentId: 'A' });
    createPage(doc, { id: 'A1a', title: 'A1a', parentId: 'A1' });
    trashPage(doc, 'A');
    expect(deletePagesForever(doc, 'A').sort()).toEqual(['A', 'A1', 'A1a']);
    expect(readPages(doc).map((p) => p.id)).toEqual(['B']);
  });

  it('deletes several trashed pages in one step, even when one is inside another', () => {
    const doc = workspace('A', 'B', 'C');
    createPage(doc, { id: 'A1', title: 'A1', parentId: 'A' });
    let changes = 0;
    doc.on('update', () => changes++);
    expect(deletePagesForever(doc, 'A1', 'A', 'B').sort()).toEqual(['A', 'A1', 'B']);
    expect(readPages(doc).map((p) => p.id)).toEqual(['C']);
    expect(changes).toBe(1);
  });

  it('lists the newest trashed page first', () => {
    const doc = workspace('A', 'B');
    trashPage(doc, 'A', 1);
    trashPage(doc, 'B', 2);
    expect(trashedPages(readPages(doc)).map((p) => p.id)).toEqual(['B', 'A']);
  });
});

interface CycleCase {
  name: string;
  pages: Record<string, string | null>;
  parents: Record<string, string | null>;
}

const cycleCases: CycleCase[] = JSON.parse(
  readFileSync(resolve(process.cwd(), '../crates/core/fixtures/tree-cycles.json'), 'utf8'),
);

describe('page loops from concurrent moves', () => {
  it.each(cycleCases.map((c) => [c.name, c] as const))('%s', (_, c) => {
    const pages = Object.entries(c.pages).map(([id, parentId]) => ({ id, parentId }));
    const fixed = Object.fromEntries(breakCycles(pages).map((p) => [p.id, p.parentId]));
    expect(fixed).toEqual(c.parents);
  });

  it('keeps every page in the tree when two devices move pages into each other', () => {
    const a = new Y.Doc();
    createPage(a, { id: 'p1', title: 'One' });
    createPage(a, { id: 'p2', title: 'Two' });
    const b = new Y.Doc();
    Y.applyUpdate(b, Y.encodeStateAsUpdate(a));

    expect(movePage(a, 'p1', 'p2', 0)).toBe(true);
    expect(movePage(b, 'p2', 'p1', 0)).toBe(true);
    Y.applyUpdate(a, Y.encodeStateAsUpdate(b));
    Y.applyUpdate(b, Y.encodeStateAsUpdate(a));

    for (const doc of [a, b]) {
      const tree = buildTree(readPages(doc));
      expect(tree.map((n) => n.page.id)).toEqual(['p1']);
      expect(tree[0].children.map((n) => n.page.id)).toEqual(['p2']);
    }
    expect(movePage(a, 'p1', 'p2', 0)).toBe(false);
  });
});

describe('watching pages', () => {
  const sorted = (pages: PageMeta[]) => [...pages].sort((a, b) => (a.id < b.id ? -1 : 1));

  it('always matches a full read, whatever changes locally or arrives from elsewhere', () => {
    let seed = 7;
    const random = (n: number) => (seed = (seed * 48271) % 2147483647) % n;
    const docs = [new Y.Doc(), new Y.Doc()];
    const seen: PageMeta[][] = [[], []];
    docs.forEach((doc, i) => watchPages(doc, (pages) => (seen[i] = pages)));
    for (let step = 0; step < 400; step++) {
      const doc = docs[random(2)];
      const ids = readPages(doc).map((p) => p.id);
      const id = ids[random(ids.length || 1)];
      const other = ids[random(ids.length || 1)] ?? null;
      const action = random(8);
      if (!id || action === 0) createPage(doc, { id: `p${step}`, title: `Page ${step}`, parentId: other });
      else if (action === 1) setTitle(doc, id, `Renamed ${step}`);
      else if (action === 2) setIcon(doc, id, String(step));
      else if (action === 3) trashPage(doc, id, step);
      else if (action === 4) restorePage(doc, id);
      else if (action === 5 && ids.length > 12) deletePagesForever(doc, id);
      else movePage(doc, id, other, random(4));
      if (random(5) === 0) {
        const updates = docs.map((d) => Y.encodeStateAsUpdate(d));
        Y.applyUpdate(docs[0], updates[1]);
        Y.applyUpdate(docs[1], updates[0]);
      }
      docs.forEach((d, i) => expect(sorted(seen[i])).toEqual(sorted(readPages(d))));
    }
  });

  it('keeps the same object for every page that did not change', () => {
    const doc = workspace('A', 'B');
    let pages: PageMeta[] = [];
    watchPages(doc, (next) => (pages = next));
    const [a, b] = pages;
    setTitle(doc, 'A', 'Renamed');
    expect(pages[0]).not.toBe(a);
    expect(pages[1]).toBe(b);
  });
});
