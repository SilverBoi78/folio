import { Editor, type JSONContent } from '@tiptap/core';
import { afterEach, describe, expect, it } from 'vitest';
import { schemaExtensions } from './extensions';

let editor: Editor | undefined;

function open(content: JSONContent[], editable = true): Editor {
  const element = document.createElement('div');
  document.body.append(element);
  editor = new Editor({ element, editable, extensions: schemaExtensions(), content: { type: 'doc', content } });
  return editor;
}

afterEach(() => {
  editor?.destroy();
  document.body.replaceChildren();
});

describe('images', () => {
  it('keeps the order of files that are added together', () => {
    const ed = open([
      { type: 'paragraph', content: [{ type: 'text', text: 'before' }] },
      { type: 'paragraph', content: [{ type: 'text', text: 'after' }] },
    ]);
    ed.commands.insertImages([{ attachment: 'one' }, { attachment: 'two' }, { attachment: 'three' }], 8);
    const blocks = ed.state.doc.children.map((node) => node.attrs.attachment ?? node.textContent);
    expect(blocks).toEqual(['before', 'one', 'two', 'three', 'after']);
  });
});

describe('code blocks', () => {
  it('only offer the language picker while the page can be edited', () => {
    const ed = open([{ type: 'codeBlock', attrs: { language: 'rust' }, content: [{ type: 'text', text: 'let x;' }] }], false);
    ed.setEditable(false);
    const picker = () => ed.view.dom.querySelector<HTMLSelectElement>('.code-head select')!;
    expect(picker().disabled).toBe(true);
    ed.setEditable(true);
    expect(picker().disabled).toBe(false);
    ed.setEditable(false);
    expect(picker().disabled).toBe(true);
  });
});
