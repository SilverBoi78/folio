import { describe, expect, it } from 'vitest';
import * as Y from 'yjs';
import { MockBackend } from '../backend/MockBackend';
import { addProperty, readProperties, rowProps } from '../database/schema';
import { adjacentNote, dailyNoteDate, newestFirstIndex } from './journal';
import { fillVariables, readContent, templateVars, transformContent, writeContent } from './templates';
import { welcome } from './starter';
import { Workspace } from './workspace.svelte';

const t = (text: string) => ({ type: 'text', text });
const p = (...content: object[]) => ({ type: 'paragraph', content });
const doc = (...content: object[]) => ({ type: 'doc', content });

async function content(backend: MockBackend, id: string) {
  const d = new Y.Doc();
  Y.applyUpdate(d, await backend.loadDoc(id));
  return d;
}

const NOW = new Date(2026, 9, 1, 9, 5);

describe('template variables', () => {
  it('fill date, time and title, in any case and spacing', () => {
    const vars = templateVars(NOW, 'Kickoff');
    expect(fillVariables('{{date}} at {{ time }}: {{Title}} {{other}}', vars)).toBe('2026-10-01 at 09:05: Kickoff {{other}}');
    expect(templateVars(NOW, '', '2026-12-24').date).toBe('2026-12-24');
  });

  it('rewrite text and the ids of copied pages, dropping empty text', () => {
    const ids = new Map([['old', 'new']]);
    const input = doc(
      p(t('{{title}}')),
      p(t('See '), { type: 'pageLink', attrs: { pageId: 'old' } }, { type: 'pageLink', attrs: { pageId: 'keep' } }),
      { type: 'databaseView', attrs: { databaseId: 'old', viewId: null } },
    );
    const out = transformContent(input, templateVars(NOW, ''), ids);
    expect(out).toEqual(
      doc(
        { type: 'paragraph', content: [] },
        p(t('See '), { type: 'pageLink', attrs: { pageId: 'new' } }, { type: 'pageLink', attrs: { pageId: 'keep' } }),
        { type: 'databaseView', attrs: { databaseId: 'new', viewId: null } },
      ),
    );
  });
});

describe('new from template', () => {
  it('copies the page and its sub-pages, with links and databases pointing at the copies', async () => {
    const backend = new MockBackend();
    const ws = await Workspace.open(backend);
    const db = await ws.createDatabase(null, 'Milestones');
    const tpl = await ws.createWithContent({ title: 'Project {{date}}', icon: '🚀', kind: 'template' });
    ws.move(db, tpl, 0);
    const notes = await ws.createWithContent({ parentId: tpl, title: 'Notes for {{title}}', content: doc(p(t('Made {{date}}'))) });
    const body = new Y.Doc();
    writeContent(
      body,
      doc(p(t('Brief for {{title}}, see '), { type: 'pageLink', attrs: { pageId: notes } }), { type: 'databaseView', attrs: { databaseId: db, viewId: null } }),
    );
    await backend.applyUpdate(tpl, Y.encodeStateAsUpdate(body));
    const dbDoc = await content(backend, db);
    addProperty(dbDoc, 'text', 'Owner');
    const owner = readProperties(dbDoc).find((x) => x.name === 'Owner')!;
    await backend.applyUpdate(db, Y.encodeStateAsUpdate(dbDoc));
    const row = ws.create(db, undefined, 'Kickoff');
    const rowDoc = new Y.Doc();
    rowProps(rowDoc).set(owner.id, 'Sam');
    await backend.applyUpdate(row, Y.encodeStateAsUpdate(rowDoc));

    const id = await ws.createFromTemplate(tpl, { now: NOW });
    const page = ws.byId.get(id)!;
    expect(page).toMatchObject({ title: 'Project 2026-10-01', icon: '🚀', kind: 'page', parentId: null });
    const kids = ws.pages.filter((x) => x.parentId === id);
    const newNotes = kids.find((x) => x.kind === 'page')!;
    const newDb = kids.find((x) => x.kind === 'database')!;
    expect(newNotes.title).toBe('Notes for Project 2026-10-01');
    expect(newDb.title).toBe('Milestones');
    const newRow = ws.pages.find((x) => x.parentId === newDb.id)!;
    expect(newRow.title).toBe('Kickoff');
    expect(rowProps(await content(backend, newRow.id)).get(owner.id)).toBe('Sam');
    expect(readProperties(await content(backend, newDb.id)).map((x) => x.name)).toContain('Owner');

    expect(readContent(await content(backend, id))).toEqual(
      doc(
        p(t('Brief for Project 2026-10-01, see '), { type: 'pageLink', attrs: { pageId: newNotes.id } }),
        { type: 'databaseView', attrs: { databaseId: newDb.id } },
      ),
    );
    expect(readContent(await content(backend, newNotes.id))).toEqual(doc(p(t('Made 2026-10-01'))));
    expect(ws.pages.filter((x) => x.parentId === tpl)).toHaveLength(2);
  });

  it('returns the content to insert into an existing page and adds its sub-pages there', async () => {
    const backend = new MockBackend();
    const ws = await Workspace.open(backend);
    const tpl = await ws.createWithContent({ title: 'Meeting', kind: 'template', content: doc(p(t('Notes on {{title}}'))) });
    await ws.createWithContent({ parentId: tpl, title: 'Agenda' });
    const target = ws.create(null, undefined, 'Standup');
    const inserted = await ws.templateContent(tpl, target, NOW);
    expect(inserted).toEqual([p(t('Notes on Standup'))]);
    expect(ws.pages.filter((x) => x.parentId === target).map((x) => x.title)).toEqual(['Agenda']);
  });
});

describe('daily notes', () => {
  it('live under one Journal page, newest first, and reuse an existing note', async () => {
    const backend = new MockBackend();
    const ws = await Workspace.open(backend);
    const oct1 = await ws.createDailyNote('2026-10-01', NOW);
    const sep30 = await ws.createDailyNote('2026-09-30', NOW);
    const oct3 = await ws.createDailyNote('2026-10-03', NOW);
    expect(await ws.createDailyNote('2026-10-01', NOW)).toBe(oct1);
    const journal = ws.journalId!;
    expect(ws.byId.get(journal)).toMatchObject({ title: 'Journal', icon: '📓', parentId: null });
    expect(ws.tree.find((n) => n.page.id === journal)!.children.map((n) => n.page.title)).toEqual(['2026-10-03', '2026-10-01', '2026-09-30']);
    expect(dailyNoteDate(ws.byId, journal, sep30)).toBe('2026-09-30');
    expect(dailyNoteDate(ws.byId, journal, journal)).toBeNull();
    expect(adjacentNote(ws.dailyNotes, '2026-10-01', -1)).toBe('2026-09-30');
    expect(adjacentNote(ws.dailyNotes, '2026-10-02', 1)).toBe('2026-10-03');
    expect(adjacentNote(ws.dailyNotes, '2026-10-03', 1)).toBeNull();
    expect(newestFirstIndex(ws.pages, ws.byId, journal, '2026-10-02')).toBe(1);
    expect(ws.dailyNotes.get('2026-10-03')).toBe(oct3);
  });

  it('start from the daily template, with that day as the date', async () => {
    const backend = new MockBackend();
    const ws = await Workspace.open(backend);
    const tpl = await ws.createWithContent({ title: 'Day', kind: 'template', content: doc(p(t('{{title}} / {{date}}'))) });
    ws.setSetting('dailyTemplateId', tpl);
    const id = await ws.createDailyNote('2026-12-24', NOW);
    expect(ws.byId.get(id)?.title).toBe('2026-12-24');
    expect(readContent(await content(backend, id))).toEqual(doc(p(t('2026-12-24 / 2026-12-24'))));

    ws.trashPage(ws.journalId!);
    expect(ws.journalId).toBeNull();
    const fresh = await ws.createDailyNote('2026-12-24', NOW);
    expect(fresh).not.toBe(id);
  });
});

describe('first launch', () => {
  it('adds a welcome page and the starter templates once, to an empty workspace only', async () => {
    const backend = new MockBackend();
    const ws = await Workspace.open(backend);
    const id = await welcome(ws, undefined, NOW);
    expect(id).not.toBeNull();
    expect(await welcome(ws, undefined, NOW)).toBeNull();
    expect(ws.tree.map((n) => n.page.title)).toEqual(['Welcome to Folio', 'Templates']);
    expect(ws.templates.map((x) => x.title)).toEqual(['Meeting {{date}}', 'Project brief', 'Weekly review {{date}}']);
    const tasks = await backend.tasks();
    expect(tasks.every((x) => x.pageId === id)).toBe(true);
    expect(tasks.map((x) => x.due)).toEqual([null, '2026-10-01', null]);

    const meeting = await ws.createFromTemplate(ws.templates[0].id, { now: NOW });
    expect(ws.byId.get(meeting)?.title).toBe('Meeting 2026-10-01');
    const text = JSON.stringify(readContent(await content(backend, meeting)));
    expect(text).toContain('2026-10-01 at 09:05');

    const used = new MockBackend();
    const other = await Workspace.open(used);
    other.create(null, undefined, 'Mine');
    expect(await welcome(other, undefined, NOW)).toBeNull();
    expect(other.settings.welcomed).toBe(true);
    expect(other.pages).toHaveLength(1);
  });

  it('is skipped by a blank mock workspace', async () => {
    const ws = await Workspace.open(new MockBackend({ blank: true }));
    expect(await welcome(ws, undefined, NOW)).toBeNull();
    expect(ws.pages).toHaveLength(0);
  });
});
