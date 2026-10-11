import { getSchema } from '@tiptap/core';
import { EditorState, TextSelection } from '@tiptap/pm/state';
import { describe, expect, it } from 'vitest';
import { caretBlockDecorations, needsCaretBlock } from './caretBlock';
import { schemaExtensions } from './extensions';

const schema = getSchema(schemaExtensions());

function stateWith(from: number, to = from) {
  const doc = schema.nodeFromJSON({
    type: 'doc',
    content: [
      { type: 'paragraph', content: [{ type: 'text', text: 'one' }] },
      {
        type: 'taskList',
        content: [{ type: 'taskItem', attrs: { checked: false }, content: [{ type: 'paragraph', content: [{ type: 'text', text: 'two' }] }] }],
      },
      { type: 'paragraph', content: [{ type: 'text', text: 'three' }] },
    ],
  });
  const state = EditorState.create({ schema, doc });
  return state.apply(state.tr.setSelection(TextSelection.create(doc, from, to)));
}

const marked = (from: number, to = from) => {
  const state = stateWith(from, to);
  return caretBlockDecorations(state)
    .find()
    .map((d) => state.doc.nodeAt(d.from)?.type.name);
};

describe('caretBlockDecorations', () => {
  it('marks only the top-level block that holds the caret, however deep it is', () => {
    expect(marked(2)).toEqual(['paragraph']);
    expect(marked(10)).toEqual(['taskList']);
  });

  it('marks both ends of a selection that spans blocks', () => {
    expect(marked(2, 18)).toEqual(['paragraph', 'paragraph']);
    expect(marked(8, 10)).toEqual(['taskList']);
  });
});

describe('needsCaretBlock', () => {
  it('is on for Chromium engines and off for WebKit', () => {
    expect(needsCaretBlock('Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/141.0.0.0 Safari/537.36')).toBe(true);
    expect(
      needsCaretBlock('Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/141.0.0.0 Safari/537.36 Edg/141.0.0.0'),
    ).toBe(true);
    expect(needsCaretBlock('Mozilla/5.0 (X11; Ubuntu; Linux x86_64) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/60.5 Safari/605.1.15')).toBe(false);
    expect(
      needsCaretBlock('Mozilla/5.0 (iPhone; CPU iPhone OS 18_0 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) CriOS/141.0.0.0 Mobile/15E148 Safari/604.1'),
    ).toBe(false);
  });
});
