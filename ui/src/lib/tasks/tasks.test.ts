import { getSchema } from '@tiptap/core';
import { prosemirrorJSONToYDoc } from '@tiptap/y-tiptap';
import { describe, expect, it } from 'vitest';
import * as Y from 'yjs';
import { MockBackend } from '../backend/MockBackend';
import type { TaskEntry } from '../backend';
import { schemaExtensions } from '../editor/extensions';
import { createPage, readPages } from '../workspace/pages';
import { groupTasks, isChecked, setTaskChecked, taskItems } from './tasks';

const t = (text: string) => ({ type: 'text', text });
const p = (...content: object[]) => ({ type: 'paragraph', content });
const item = (checked: boolean, ...content: object[]) => ({ type: 'taskItem', attrs: { checked }, content });
const due = (date: string) => ({ type: 'dueDate', attrs: { date } });

function pageDoc(): Y.Doc {
  return prosemirrorJSONToYDoc(
    getSchema(schemaExtensions()),
    {
      type: 'doc',
      content: [
        {
          type: 'taskList',
          content: [
            item(false, p(t('Pack')), { type: 'taskList', content: [item(false, p(t('Tent')))] }),
            item(true, p(t('Book '), due('2026-10-05'))),
          ],
        },
        p(t('between')),
        { type: 'taskList', content: [item(false, p(t('Tent')))] },
      ],
    },
    'content',
  );
}

describe('tasks', () => {
  it('finds task items in the same order as the indexer', () => {
    const doc = pageDoc();
    expect(taskItems(doc).map((i) => i.toArray()[0].toString())).toHaveLength(4);
    expect(taskItems(doc).map(isChecked)).toEqual([false, false, true, false]);
  });

  it('toggles the task at its position, or the only one with the same text', () => {
    const doc = pageDoc();
    expect(setTaskChecked(doc, { position: 2, text: [{ text: 'Book' }] }, false)).toBe(true);
    expect(isChecked(taskItems(doc)[2])).toBe(false);

    expect(setTaskChecked(doc, { position: 9, text: [{ text: 'Pack' }] }, true)).toBe(true);
    expect(isChecked(taskItems(doc)[0])).toBe(true);

    expect(setTaskChecked(doc, { position: 0, text: [{ text: 'Tent' }] }, true)).toBe(false);
    expect(setTaskChecked(doc, { position: 3, text: [{ text: 'Tent' }] }, true)).toBe(true);
    expect(taskItems(doc).map(isChecked)).toEqual([true, false, false, true]);
  });

  it('groups by page, soonest due date first, then by title', () => {
    const page = (id: string, title: string) => ({
      id,
      title,
      icon: '',
      parentId: null,
      order: 'a0',
      kind: 'page' as const,
      createdAt: 0,
      trashedAt: null,
    });
    const byId = new Map([page('a', 'Zoo'), page('b', 'apples'), page('c', 'Bills'), page('d', 'Done list')].map((pg) => [pg.id, pg]));
    const task = (pageId: string, position: number, checked: boolean, due: string | null = null): TaskEntry => ({
      pageId,
      position,
      text: [{ text: `${pageId}${position}` }],
      checked,
      due,
    });
    const tasks = [
      task('a', 0, false, '2026-10-09'),
      task('a', 1, false, '2026-10-02'),
      task('b', 0, false),
      task('c', 0, false, '2026-10-05'),
      task('d', 0, true),
      task('gone', 0, false),
    ];
    expect(groupTasks(tasks, byId, 'open').map((g) => [g.page.id, g.tasks.map((x) => x.position)])).toEqual([
      ['a', [0, 1]],
      ['c', [0]],
      ['b', [0]],
    ]);
    expect(groupTasks(tasks, byId, 'done').map((g) => g.page.id)).toEqual(['d']);
  });

  it('come from the mock index with their due dates, skipping templates', async () => {
    const backend = new MockBackend();
    const ws = await backend.localWorkspace();
    const meta = new Y.Doc();
    createPage(meta, { id: 'p1', title: 'Chores' });
    createPage(meta, { id: 'tpl', title: 'Template', kind: 'template' });
    await backend.applyUpdate(ws.id, Y.encodeStateAsUpdate(meta));
    await backend.applyUpdate('p1', Y.encodeStateAsUpdate(pageDoc()));
    await backend.applyUpdate('tpl', Y.encodeStateAsUpdate(pageDoc()));
    expect(readPages(meta)).toHaveLength(2);
    const tasks = await backend.tasks();
    expect(tasks.map((x) => [x.pageId, x.position, x.text, x.checked, x.due])).toEqual([
      ['p1', 0, [{ text: 'Pack' }], false, null],
      ['p1', 1, [{ text: 'Tent' }], false, null],
      ['p1', 2, [{ text: 'Book' }], true, '2026-10-05'],
      ['p1', 3, [{ text: 'Tent' }], false, null],
    ]);
  });
});
