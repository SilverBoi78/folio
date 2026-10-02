import { describe, expect, it } from 'vitest';
import * as Y from 'yjs';
import { buildTree, createPage, movePage, readPages, type TreeNode } from '../workspace/pages';
import { dropTarget, rowWindow, stepTarget, treeKey, typeAhead, visibleRows, type TreeRow } from './tree';

function setup() {
  const doc = new Y.Doc();
  for (const id of ['A', 'B', 'C']) createPage(doc, { id, title: id });
  createPage(doc, { id: 'B1', title: 'B1', parentId: 'B' });
  createPage(doc, { id: 'B2', title: 'B2', parentId: 'B' });
  return doc;
}

const tree = (doc: Y.Doc) => buildTree(readPages(doc));
const shape = (nodes: TreeNode[]): unknown[] =>
  nodes.flatMap((n) => (n.children.length ? [n.page.id, shape(n.children)] : [n.page.id]));

function apply(doc: Y.Doc, id: string, target: ReturnType<typeof dropTarget>) {
  expect(target).not.toBeNull();
  movePage(doc, id, target!.parentId, target!.index);
}

describe('drop targets', () => {
  it('drops before and after siblings', () => {
    const doc = setup();
    apply(doc, 'C', dropTarget(tree(doc), 'C', 'A', 'before'));
    expect(shape(tree(doc))).toEqual(['C', 'A', 'B', ['B1', 'B2']]);
    apply(doc, 'C', dropTarget(tree(doc), 'C', 'B1', 'after'));
    expect(shape(tree(doc))).toEqual(['A', 'B', ['B1', 'C', 'B2']]);
  });

  it('moves down within the same parent', () => {
    const doc = setup();
    apply(doc, 'A', dropTarget(tree(doc), 'A', 'B', 'after'));
    expect(shape(tree(doc))).toEqual(['B', ['B1', 'B2'], 'A', 'C']);
  });

  it('drops inside a page as its last child', () => {
    const doc = setup();
    apply(doc, 'A', dropTarget(tree(doc), 'A', 'B', 'inside'));
    expect(shape(tree(doc))).toEqual(['B', ['B1', 'B2', 'A'], 'C']);
  });

  it('ignores dropping a page on itself', () => {
    expect(dropTarget(tree(setup()), 'A', 'A', 'inside')).toBeNull();
  });
});

describe('step moves', () => {
  it('moves up and down among siblings', () => {
    const doc = setup();
    apply(doc, 'C', stepTarget(tree(doc), 'C', 'up'));
    expect(shape(tree(doc))).toEqual(['A', 'C', 'B', ['B1', 'B2']]);
    apply(doc, 'A', stepTarget(tree(doc), 'A', 'down'));
    expect(shape(tree(doc))).toEqual(['C', 'A', 'B', ['B1', 'B2']]);
    expect(stepTarget(tree(doc), 'C', 'up')).toBeNull();
  });

  it('indents into the previous sibling and outdents after the parent', () => {
    const doc = setup();
    apply(doc, 'C', stepTarget(tree(doc), 'C', 'indent'));
    expect(shape(tree(doc))).toEqual(['A', 'B', ['B1', 'B2', 'C']]);
    apply(doc, 'B1', stepTarget(tree(doc), 'B1', 'outdent'));
    expect(shape(tree(doc))).toEqual(['A', 'B', ['B2', 'C'], 'B1']);
    expect(stepTarget(tree(doc), 'A', 'indent')).toBeNull();
    expect(stepTarget(tree(doc), 'A', 'outdent')).toBeNull();
  });
});

describe('visible rows and keyboard moves', () => {
  const rowsOf = (doc: Y.Doc, open: string[]) => visibleRows(tree(doc), new Set(open));
  const ids = (rows: TreeRow[]) => rows.map((r) => r.node.page.id);

  it('lists only expanded branches, with level and position', () => {
    const doc = setup();
    expect(ids(rowsOf(doc, []))).toEqual(['A', 'B', 'C']);
    const rows = rowsOf(doc, ['B']);
    expect(ids(rows)).toEqual(['A', 'B', 'B1', 'B2', 'C']);
    expect(rows.map((r) => [r.depth, r.posinset, r.setsize, r.parentId])).toEqual([
      [0, 1, 3, null],
      [0, 2, 3, null],
      [1, 1, 2, 'B'],
      [1, 2, 2, 'B'],
      [0, 3, 3, null],
    ]);
  });

  it('moves like a tree view', () => {
    const doc = setup();
    const open = new Set(['B']);
    const rows = visibleRows(tree(doc), open);
    expect(treeKey(rows, 0, 'ArrowDown', open)).toEqual({ focus: 1 });
    expect(treeKey(rows, 4, 'ArrowDown', open)).toBeNull();
    expect(treeKey(rows, 0, 'ArrowUp', open)).toBeNull();
    expect(treeKey(rows, 3, 'Home', open)).toEqual({ focus: 0 });
    expect(treeKey(rows, 0, 'End', open)).toEqual({ focus: 4 });
    expect(treeKey(rows, 1, 'ArrowRight', open)).toEqual({ focus: 2 });
    expect(treeKey(rows, 1, 'ArrowLeft', open)).toEqual({ collapse: 'B' });
    expect(treeKey(rows, 3, 'ArrowLeft', open)).toEqual({ focus: 1 });
    expect(treeKey(rows, 0, 'ArrowRight', open)).toBeNull();
    expect(treeKey(rows, 0, 'ArrowLeft', open)).toBeNull();

    const closed = visibleRows(tree(doc), new Set());
    expect(treeKey(closed, 1, 'ArrowRight', new Set())).toEqual({ expand: 'B' });
    expect(treeKey(closed, 1, 'x', new Set())).toBeNull();
  });

  it('jumps to titles as you type', () => {
    const doc = setup();
    const rows = rowsOf(doc, ['B']);
    const title = (r: TreeRow) => r.node.page.title;
    expect(typeAhead(rows, 0, 'b', title)).toBe(1);
    expect(typeAhead(rows, 1, 'b', title)).toBe(2);
    expect(typeAhead(rows, 1, 'b2', title)).toBe(3);
    expect(typeAhead(rows, 4, 'a', title)).toBe(0);
    expect(typeAhead(rows, 0, 'z', title)).toBeNull();
  });

  it('renders a window of rows around the viewport', () => {
    expect(rowWindow(10_000, 32, 0, 640, 5)).toEqual([0, 25]);
    expect(rowWindow(10_000, 32, 3200, 640, 5)).toEqual([95, 125]);
    expect(rowWindow(10, 32, -200, 640, 5)).toEqual([0, 10]);
    expect(rowWindow(10, 32, 5000, 640, 5)).toEqual([10, 10]);
  });
});
