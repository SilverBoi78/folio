import type { Editor } from '@tiptap/core';
import { TextSelection } from '@tiptap/pm/state';
import { inTaskText } from './dueDate';
import type { SlashItem } from './slash';

const INLINE = new Set(['link', 'image', 'database']);
const STYLES = ['text', 'h1', 'h2', 'h3', 'bullet', 'numbered', 'check', 'quote', 'code', 'callout', 'toggle'];
const LISTS = ['listItem', 'taskItem'] as const;

export interface UnderCaret {
  kind: 'link' | 'tag';
  target: string;
}

export function insertable(items: SlashItem[], editor: Editor): SlashItem[] {
  const rest = items.filter((item) => item.id !== 'text');
  return inTaskText(editor.state, editor.state.selection.from) ? [dueItem, ...rest] : rest;
}

const dueItem: SlashItem = {
  id: 'due',
  title: 'Due date',
  hint: '',
  icon: 'due',
  keywords: [],
  run: (editor) => editor.chain().focus().insertContent(' @').run(),
};

export function styles(items: SlashItem[]): SlashItem[] {
  return items.filter((item) => STYLES.includes(item.id));
}

export function applyStyle(editor: Editor, item: SlashItem) {
  const { from } = editor.state.selection;
  if (item.id === 'text') editor.chain().focus().clearNodes().run();
  else item.run(editor, { from, to: from });
}

export function insertBlock(editor: Editor, item: SlashItem) {
  const { state } = editor;
  const { $from } = state.selection;
  const stays = item.id === 'due' || INLINE.has(item.id);
  const empty = $from.depth === 1 && $from.parent.type.name === 'paragraph' && $from.parent.content.size === 0;
  if (!stays && !empty && $from.depth > 0) {
    const after = $from.after(1);
    const tr = state.tr.insert(after, state.schema.nodes.paragraph.create());
    editor.view.dispatch(tr.setSelection(TextSelection.create(tr.doc, after + 1)).scrollIntoView());
  }
  const at = editor.state.selection.from;
  item.run(editor, { from: at, to: at });
}

export function listItemName(editor: Editor): (typeof LISTS)[number] | null {
  const { $from } = editor.state.selection;
  for (let depth = $from.depth; depth > 0; depth--) {
    const name = $from.node(depth).type.name;
    const found = LISTS.find((list) => list === name);
    if (found) return found;
  }
  return null;
}

export function underCaret(editor: Editor): UnderCaret | null {
  const { from, empty } = editor.state.selection;
  if (!empty) return null;
  const href = editor.getAttributes('link').href;
  if (typeof href === 'string' && href) return { kind: 'link', target: href };
  const { node } = editor.view.domAtPos(from);
  const tag = (node instanceof HTMLElement ? node : node.parentElement)?.closest<HTMLElement>('[data-tag]')?.dataset.tag;
  return tag ? { kind: 'tag', target: tag } : null;
}

export function shortUrl(href: string): string {
  return href.replace(/^(https?:\/\/|mailto:|tel:)(www\.)?/i, '').replace(/\/$/, '');
}
