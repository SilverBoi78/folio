import { Extension, type Editor } from '@tiptap/core';
import type { Node as PMNode, ResolvedPos } from '@tiptap/pm/model';
import { NodeSelection, Selection, TextSelection, type EditorState } from '@tiptap/pm/state';

/** List items move within their list; everything else moves as a top-level block. */
const ITEM_TYPES = new Set(['listItem', 'taskItem']);

interface Block {
  node: PMNode;
  /** Position before the block. */
  pos: number;
  parent: PMNode;
  index: number;
}

/** The block a selection is in: the innermost list item, else the top-level block. */
export function blockAtSelection(state: EditorState): Block | null {
  const sel = state.selection;
  if (sel instanceof NodeSelection && sel.$from.depth === 0) {
    return { node: sel.node, pos: sel.from, parent: state.doc, index: sel.$from.index(0) };
  }
  const $from = sel.$from;
  if ($from.depth === 0) return null;
  let depth = 1;
  for (let d = $from.depth; d > 0; d--) {
    if (ITEM_TYPES.has($from.node(d).type.name)) {
      depth = d;
      break;
    }
  }
  return blockAtDepth($from, depth);
}

/** The top-level block starting at `pos` (as reported by the drag handle). */
export function blockAt(state: EditorState, pos: number): Block | null {
  const node = state.doc.nodeAt(pos);
  if (!node) return null;
  const $pos = state.doc.resolve(pos);
  return { node, pos, parent: $pos.parent, index: $pos.index() };
}

function blockAtDepth($pos: ResolvedPos, depth: number): Block {
  return { node: $pos.node(depth), pos: $pos.before(depth), parent: $pos.node(depth - 1), index: $pos.index(depth - 1) };
}

/** Swaps a block with its previous (-1) or next (+1) sibling, keeping the selection on it. */
export function moveBlock(editor: Editor, block: Block | null, dir: -1 | 1): boolean {
  if (!block) return false;
  const { node, pos, parent, index } = block;
  const neighbor = parent.maybeChild(index + dir);
  if (!neighbor) return false;

  const { state } = editor;
  const sel = state.selection;
  const end = pos + node.nodeSize;
  const target = dir < 0 ? pos - neighbor.nodeSize : pos + neighbor.nodeSize;
  const delta = target - pos;
  const tr = state.tr.delete(pos, end).insert(target, node);

  const inside = sel.from >= pos && sel.to <= end;
  if (sel instanceof NodeSelection && inside) {
    tr.setSelection(NodeSelection.create(tr.doc, sel.from + delta));
  } else if (inside) {
    tr.setSelection(TextSelection.create(tr.doc, sel.anchor + delta, sel.head + delta));
  } else {
    tr.setSelection(Selection.near(tr.doc.resolve(target + 1)));
  }
  editor.view.dispatch(tr.scrollIntoView());
  return true;
}

export function duplicateBlock(editor: Editor, block: Block | null): boolean {
  if (!block) return false;
  const after = block.pos + block.node.nodeSize;
  const tr = editor.state.tr.insert(after, block.node.copy(block.node.content));
  tr.setSelection(Selection.near(tr.doc.resolve(after + 1)));
  editor.view.dispatch(tr.scrollIntoView());
  return true;
}

export function deleteBlock(editor: Editor, block: Block | null): boolean {
  if (!block) return false;
  const tr = editor.state.tr.delete(block.pos, block.pos + block.node.nodeSize);
  if (tr.doc.childCount === 0) tr.insert(0, editor.schema.nodes.paragraph.create());
  tr.setSelection(Selection.near(tr.doc.resolve(Math.min(block.pos, tr.doc.content.size))));
  editor.view.dispatch(tr.scrollIntoView());
  editor.view.focus();
  return true;
}

/** Inserts an empty paragraph after a block and puts the cursor in it. */
export function insertParagraphAfter(editor: Editor, block: Block | null, text = ''): boolean {
  if (!block) return false;
  const after = block.pos + block.node.nodeSize;
  const { schema } = editor;
  const paragraph = schema.nodes.paragraph.create(null, text ? schema.text(text) : null);
  const tr = editor.state.tr.insert(after, paragraph);
  tr.setSelection(TextSelection.create(tr.doc, after + 1 + text.length));
  editor.view.dispatch(tr.scrollIntoView());
  editor.view.focus();
  return true;
}

/** The keyboard way to do what the drag handle does with the mouse. */
export const BlockShortcuts = Extension.create({
  name: 'blockShortcuts',
  addKeyboardShortcuts() {
    return {
      'Alt-Shift-ArrowUp': ({ editor }) => moveBlock(editor, blockAtSelection(editor.state), -1),
      'Alt-Shift-ArrowDown': ({ editor }) => moveBlock(editor, blockAtSelection(editor.state), 1),
      'Mod-Shift-d': ({ editor }) => duplicateBlock(editor, blockAtSelection(editor.state)),
    };
  },
});
