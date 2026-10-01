import { describe, expect, it } from 'vitest';
import * as Y from 'yjs';
import { buildTree, createPage, movePage, readPages, type TreeNode } from '../workspace/pages';
import { dropTarget, stepTarget } from './tree';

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
