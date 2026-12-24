import { Editor, type JSONContent } from '@tiptap/core';
import { afterEach, describe, expect, it } from 'vitest';
import { schemaExtensions } from './extensions';
import { slashItems } from './slash';
import { applyStyle, insertable, insertBlock, listItemName, shortUrl, styles, underCaret } from './touchBlocks';

const items = slashItems({ pickImage: () => {}, createDatabase: async () => null });
const item = (id: string) => items.find((i) => i.id === id)!;
const paragraph = (text = ''): JSONContent => ({ type: 'paragraph', content: text ? [{ type: 'text', text }] : [] });
const task = (text: string): JSONContent => ({
  type: 'taskList',
  content: [{ type: 'taskItem', attrs: { checked: false }, content: [paragraph(text)] }],
});

let editor: Editor | undefined;

function open(content: JSONContent[], at: number): Editor {
  const element = document.createElement('div');
  document.body.append(element);
  editor = new Editor({ element, extensions: schemaExtensions(), content: { type: 'doc', content } });
  editor.commands.setTextSelection(at);
  return editor;
}

const blocks = (ed: Editor) => ed.state.doc.children.map((node) => [node.type.name, node.textContent]);

afterEach(() => {
  editor?.destroy();
  document.body.replaceChildren();
});

describe('adding a block', () => {
  it('goes below the line being typed, which keeps its text', () => {
    const ed = open([paragraph('first'), paragraph('last')], 3);
    insertBlock(ed, item('h2'));
    ed.commands.insertContent('new');
    expect(blocks(ed)).toEqual([
      ['paragraph', 'first'],
      ['heading', 'new'],
      ['paragraph', 'last'],
    ]);
  });

  it('uses an empty line as it is', () => {
    const ed = open([paragraph(), paragraph('last')], 1);
    insertBlock(ed, item('quote'));
    expect(ed.state.doc.childCount).toBe(2);
    expect(ed.state.doc.child(0).type.name).toBe('blockquote');
  });

  it('goes below a whole list', () => {
    const ed = open([task('buy milk'), paragraph('last')], 5);
    insertBlock(ed, item('h1'));
    expect(blocks(ed).map(([name]) => name)).toEqual(['taskList', 'heading', 'paragraph']);
  });
});

describe('changing the style', () => {
  it('turns a line into a heading and back into text', () => {
    const ed = open([paragraph('plan')], 2);
    applyStyle(ed, item('h1'));
    expect(blocks(ed)[0]).toEqual(['heading', 'plan']);
    applyStyle(ed, item('text'));
    expect(blocks(ed)[0]).toEqual(['paragraph', 'plan']);
  });

  it('offers only what changes a line', () => {
    const ids = styles(items).map((i) => i.id);
    expect(ids).toContain('check');
    expect(ids).not.toContain('table');
    expect(ids).not.toContain('image');
  });
});

describe('what the caret is in', () => {
  it('offers a due date only in a task', () => {
    expect(insertable(items, open([task('buy milk')], 5)).map((i) => i.id)).toContain('due');
    editor?.destroy();
    expect(insertable(items, open([paragraph('plan')], 2)).map((i) => i.id)).not.toContain('due');
  });

  it('knows the list item', () => {
    expect(listItemName(open([task('buy milk')], 5))).toBe('taskItem');
    editor?.destroy();
    expect(listItemName(open([paragraph('plan')], 2))).toBe(null);
  });

  it('knows the link', () => {
    const link = { type: 'text', text: 'site', marks: [{ type: 'link', attrs: { href: 'https://example.com' } }] };
    const ed = open([{ type: 'paragraph', content: [link, { type: 'text', text: ' and more' }] }], 3);
    expect(underCaret(ed)).toEqual({ kind: 'link', target: 'https://example.com' });
    ed.commands.setTextSelection(10);
    expect(underCaret(ed)).toBe(null);
  });
});

it('shortens addresses for the toolbar', () => {
  expect(shortUrl('https://www.example.com/')).toBe('example.com');
  expect(shortUrl('mailto:ann@example.com')).toBe('ann@example.com');
});
