import type { TreeNode } from '../workspace/pages';

export type DropZone = 'before' | 'inside' | 'after';

export interface MoveTarget {
  parentId: string | null;
  index: number;
}

export function locate(tree: TreeNode[], id: string): { parent: TreeNode | null; siblings: TreeNode[] } | null {
  const walk = (nodes: TreeNode[], parent: TreeNode | null): ReturnType<typeof locate> => {
    for (const node of nodes) {
      if (node.page.id === id) return { parent, siblings: nodes };
      const found = walk(node.children, node);
      if (found) return found;
    }
    return null;
  };
  return walk(tree, null);
}

export function zoneAt(portion: number): DropZone {
  return portion < 0.28 ? 'before' : portion > 0.72 ? 'after' : 'inside';
}

export function dropTarget(tree: TreeNode[], dragId: string, targetId: string, zone: DropZone): MoveTarget | null {
  if (dragId === targetId) return null;
  if (zone === 'inside') return { parentId: targetId, index: Infinity };
  const at = locate(tree, targetId);
  if (!at) return null;
  const ids = at.siblings.map((n) => n.page.id).filter((id) => id !== dragId);
  return { parentId: at.parent?.page.id ?? null, index: ids.indexOf(targetId) + (zone === 'after' ? 1 : 0) };
}

export function stepTarget(tree: TreeNode[], id: string, step: 'up' | 'down' | 'indent' | 'outdent'): MoveTarget | null {
  const at = locate(tree, id);
  if (!at) return null;
  const parentId = at.parent?.page.id ?? null;
  const i = at.siblings.findIndex((n) => n.page.id === id);
  switch (step) {
    case 'up':
      return i > 0 ? { parentId, index: i - 1 } : null;
    case 'down':
      return i < at.siblings.length - 1 ? { parentId, index: i + 1 } : null;
    case 'indent':
      return i > 0 ? { parentId: at.siblings[i - 1].page.id, index: Infinity } : null;
    case 'outdent': {
      if (!at.parent) return null;
      const outer = locate(tree, at.parent.page.id);
      if (!outer) return null;
      const parentIndex = outer.siblings.findIndex((n) => n.page.id === at.parent!.page.id);
      return { parentId: outer.parent?.page.id ?? null, index: parentIndex + 1 };
    }
  }
}

export interface TreeRow {
  node: TreeNode;
  depth: number;
  parentId: string | null;
  posinset: number;
  setsize: number;
}

export function visibleRows(tree: TreeNode[], expanded: { has(id: string): boolean }): TreeRow[] {
  const rows: TreeRow[] = [];
  const walk = (nodes: TreeNode[], depth: number, parentId: string | null) => {
    nodes.forEach((node, i) => {
      rows.push({ node, depth, parentId, posinset: i + 1, setsize: nodes.length });
      if (node.children.length && expanded.has(node.page.id)) walk(node.children, depth + 1, node.page.id);
    });
  };
  walk(tree, 0, null);
  return rows;
}

export type TreeMove = { focus: number } | { expand: string } | { collapse: string } | null;

export function treeKey(rows: TreeRow[], at: number, key: string, expanded: { has(id: string): boolean }): TreeMove {
  const row = rows[at];
  if (!row) return rows.length ? { focus: 0 } : null;
  const id = row.node.page.id;
  const open = row.node.children.length > 0 && expanded.has(id);
  switch (key) {
    case 'ArrowDown':
      return at < rows.length - 1 ? { focus: at + 1 } : null;
    case 'ArrowUp':
      return at > 0 ? { focus: at - 1 } : null;
    case 'Home':
      return { focus: 0 };
    case 'End':
      return { focus: rows.length - 1 };
    case 'ArrowRight':
      if (!row.node.children.length) return null;
      return open ? { focus: at + 1 } : { expand: id };
    case 'ArrowLeft': {
      if (open) return { collapse: id };
      if (row.parentId === null) return null;
      for (let i = at - 1; i >= 0; i--) if (rows[i].node.page.id === row.parentId) return { focus: i };
      return null;
    }
  }
  return null;
}

export function typeAhead(rows: TreeRow[], at: number, prefix: string, title: (row: TreeRow) => string): number | null {
  const wanted = prefix.toLocaleLowerCase();
  if (!wanted) return null;
  const start = wanted.length > 1 ? at : at + 1;
  for (let k = 0; k < rows.length; k++) {
    const i = (start + k) % rows.length;
    if (title(rows[i]).toLocaleLowerCase().startsWith(wanted)) return i;
  }
  return null;
}

export function rowWindow(count: number, rowHeight: number, top: number, height: number, overscan: number): [number, number] {
  const first = Math.min(count, Math.max(0, Math.floor(top / rowHeight) - overscan));
  const last = Math.min(count, Math.ceil((top + Math.max(height, 0)) / rowHeight) + overscan);
  return [first, Math.max(first, last)];
}
