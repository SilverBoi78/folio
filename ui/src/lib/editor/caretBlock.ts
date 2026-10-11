import { Extension } from '@tiptap/core';
import type { Node as PMNode } from '@tiptap/pm/model';
import { Plugin, PluginKey, type EditorState } from '@tiptap/pm/state';
import { Decoration, DecorationSet } from '@tiptap/pm/view';

export const caretBlockKey = new PluginKey('caretBlock');

export function needsCaretBlock(userAgent: string): boolean {
  return /\bChrome\//.test(userAgent);
}

function topLevelAt(doc: PMNode, pos: number): { from: number; to: number } | null {
  const $pos = doc.resolve(pos);
  if ($pos.depth === 0) {
    const node = doc.nodeAt(pos);
    return node ? { from: pos, to: pos + node.nodeSize } : null;
  }
  return { from: $pos.before(1), to: $pos.after(1) };
}

export function caretBlockDecorations(state: EditorState): DecorationSet {
  const { from, to } = state.selection;
  const decorations: Decoration[] = [];
  const seen = new Set<number>();
  for (const pos of [from, to]) {
    const block = topLevelAt(state.doc, pos);
    if (!block || seen.has(block.from)) continue;
    seen.add(block.from);
    decorations.push(Decoration.node(block.from, block.to, { class: 'has-caret' }));
  }
  return DecorationSet.create(state.doc, decorations);
}

export const CaretBlock = Extension.create({
  name: 'caretBlock',

  addProseMirrorPlugins() {
    return [
      new Plugin({
        key: caretBlockKey,
        props: {
          decorations: caretBlockDecorations,
        },
      }),
    ];
  },
});
