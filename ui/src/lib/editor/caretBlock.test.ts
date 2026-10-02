import { getSchema } from '@tiptap/core';
import { EditorState, TextSelection } from '@tiptap/pm/state';
import { describe, expect, it } from 'vitest';
import { caretBlockDecorations } from './caretBlock';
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
