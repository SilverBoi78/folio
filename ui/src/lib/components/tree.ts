import type { TreeNode } from '../workspace/pages';

export type DropZone = 'before' | 'inside' | 'after';

export interface MoveTarget {
  parentId: string | null;
  index: number;
}

/** Where a row sits in the displayed tree: its parent (null at the top) and siblings. */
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

/** Turns "drop `dragId` before/inside/after `targetId`" into a parent and index. */
export function dropTarget(tree: TreeNode[], dragId: string, targetId: string, zone: DropZone): MoveTarget | null {
  if (dragId === targetId) return null;
  if (zone === 'inside') return { parentId: targetId, index: Infinity };
  const at = locate(tree, targetId);
  if (!at) return null;
  const ids = at.siblings.map((n) => n.page.id).filter((id) => id !== dragId);
  return { parentId: at.parent?.page.id ?? null, index: ids.indexOf(targetId) + (zone === 'after' ? 1 : 0) };
}

/** Keyboard/menu moves: up, down, indent (into the previous sibling) and outdent. */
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
