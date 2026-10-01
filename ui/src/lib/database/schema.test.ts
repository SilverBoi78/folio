import { describe, expect, it } from 'vitest';
import * as Y from 'yjs';
import {
  addOption,
  addProperty,
  addView,
  deleteOption,
  deleteProperty,
  deleteView,
  initDatabase,
  moveProperty,
  readProperties,
  readViews,
  renameProperty,
  updateOption,
  updateView,
} from './schema';

function sync(from: Y.Doc, to: Y.Doc) {
  Y.applyUpdate(to, Y.encodeStateAsUpdate(from, Y.encodeStateVector(to)));
}

describe('database schema', () => {
  it('starts with a status, tags and one table view', () => {
    const doc = new Y.Doc();
    initDatabase(doc);
    initDatabase(doc);
    const props = readProperties(doc);
    expect(props.map((p) => [p.name, p.type])).toEqual([
      ['Status', 'select'],
      ['Tags', 'multiSelect'],
    ]);
    expect(props[0].options.map((o) => [o.name, o.color])).toEqual([
      ['Not started', 'gray'],
      ['In progress', 'blue'],
      ['Done', 'green'],
    ]);
    expect(readViews(doc).map((v) => [v.name, v.type])).toEqual([['Table', 'table']]);
  });

  it('adds, renames, reorders and deletes properties', () => {
    const doc = new Y.Doc();
    const a = addProperty(doc, 'text');
    const b = addProperty(doc, 'text');
    const c = addProperty(doc, 'number', 'Cost');
    expect(readProperties(doc).map((p) => p.name)).toEqual(['Text', 'Text 2', 'Cost']);
    renameProperty(doc, b, 'Notes');
    moveProperty(doc, c, -1);
    moveProperty(doc, c, -1);
    expect(readProperties(doc).map((p) => p.id)).toEqual([c, a, b]);
    moveProperty(doc, c, -1);
    moveProperty(doc, b, 1);
    expect(readProperties(doc).map((p) => p.id)).toEqual([c, a, b]);

    const view = addView(doc, 'table');
    updateView(doc, view, {
      filters: [{ property: a, op: 'contains', value: 'x' }],
      sort: { property: a, descending: false },
      hidden: [a, b],
    });
    deleteProperty(doc, a);
    expect(readProperties(doc).map((p) => p.name)).toEqual(['Cost', 'Notes']);
    expect(readViews(doc)[0]).toMatchObject({ filters: [], sort: null, hidden: [b] });
  });

  it('keeps options added by two people at once', () => {
    const one = new Y.Doc();
    const prop = addProperty(one, 'select', 'Stage');
    const two = new Y.Doc();
    sync(one, two);
    const x = addOption(one, prop, 'Idea');
    const y = addOption(two, prop, 'Draft');
    sync(one, two);
    sync(two, one);
    const names = readProperties(one)[0].options.map((o) => o.name).sort();
    expect(names).toEqual(['Draft', 'Idea']);
    updateOption(one, prop, x!, { name: 'Ideas', color: 'rose' });
    deleteOption(one, prop, y!);
    expect(readProperties(one)[0].options).toEqual([{ id: x, name: 'Ideas', color: 'rose' }]);
  });

  it('boards group by the first select, and the last view stays', () => {
    const doc = new Y.Doc();
    addProperty(doc, 'text', 'Notes');
    const stage = addProperty(doc, 'select', 'Stage');
    const table = addView(doc, 'table');
    const board = addView(doc, 'board');
    expect(readViews(doc).find((v) => v.id === board)).toMatchObject({ name: 'Board', groupBy: stage });
    expect(readViews(doc).find((v) => v.id === table)?.groupBy).toBeNull();
    deleteView(doc, table);
    deleteView(doc, board);
    expect(readViews(doc).map((v) => v.id)).toEqual([board]);
    expect(addView(doc, 'board') && readViews(doc).map((v) => v.name)).toEqual(['Board', 'Board 2']);
  });
});
