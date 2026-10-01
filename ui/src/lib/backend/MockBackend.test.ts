import { describe, expect, it } from 'vitest';
import * as Y from 'yjs';
import { createPage, readPages } from '../workspace/pages';
import { MockBackend } from './MockBackend';

function textOf(state: Uint8Array): string {
  const doc = new Y.Doc();
  Y.applyUpdate(doc, state);
  return doc.getText('content').toString();
}

describe('MockBackend', () => {
  it('loads unknown documents as empty', async () => {
    const backend = new MockBackend();
    expect(textOf(await backend.loadDoc('new-page'))).toBe('');
  });

  it('stores editor updates and returns the merged state', async () => {
    const backend = new MockBackend();
    const editor = new Y.Doc();
    editor.on('update', (update: Uint8Array) => void backend.applyUpdate('page-1', update));

    editor.getText('content').insert(0, 'Hello');
    editor.getText('content').insert(5, ', world');
    await Promise.resolve();

    expect(textOf(await backend.loadDoc('page-1'))).toBe('Hello, world');
    expect(textOf(await backend.loadDoc('page-2'))).toBe('');
  });

  it('rejects malformed updates and empty ids', async () => {
    const backend = new MockBackend();
    await expect(backend.applyUpdate('page-1', new Uint8Array([0xff, 0xff, 0xff]))).rejects.toThrow();
    await expect(backend.loadDoc('  ')).rejects.toThrow(/empty/);
  });

  it('forwards updates to other subscribers until they close', async () => {
    const backend = new MockBackend();
    const got: string[] = [];
    await backend.openDoc('page-1', 'a', () => got.push('a'));
    await backend.openDoc('page-1', 'b', () => got.push('b'));
    const update = Y.encodeStateAsUpdate(new Y.Doc());

    await backend.applyUpdate('page-1', update, 'a');
    expect(got).toEqual(['b']);

    await backend.closeDoc('page-1', 'b');
    await backend.applyUpdate('page-1', update, 'a');
    expect(got).toEqual(['b']);
  });

  it('stores images by content and rejects other files', async () => {
    const backend = new MockBackend();
    const png = new Uint8Array([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 1, 2, 3]);
    const a = await backend.putAttachment(png);
    const b = await backend.putAttachment(png.slice());
    expect(a).toEqual(b);
    expect(a).toMatchObject({ mime: 'image/png', size: png.length });
    expect(a.id).toMatch(/^[0-9a-f]{64}$/);
    await expect(backend.putAttachment(new TextEncoder().encode('<svg/>'))).rejects.toThrow(/PNG/);
  });

  it('deletes documents', async () => {
    const backend = new MockBackend();
    const doc = new Y.Doc();
    doc.getText('content').insert(0, 'bye');
    await backend.applyUpdate('page-1', Y.encodeStateAsUpdate(doc));
    await backend.deleteDoc('page-1');
    expect(textOf(await backend.loadDoc('page-1'))).toBe('');
  });

  it('indexes pages for search, backlinks and tags', async () => {
    const backend = new MockBackend();
    const meta = new Y.Doc();
    const pages = meta.getMap<Y.Map<unknown>>('pages');
    meta.transact(() => {
      for (const [id, title] of [
        ['a', 'Camping'],
        ['b', 'Gear list'],
      ]) {
        const entry = new Y.Map<unknown>();
        pages.set(id, entry);
        entry.set('title', title);
        entry.set('parentId', null);
        entry.set('trashedAt', null);
      }
    });
    await backend.applyUpdate('ws', Y.encodeStateAsUpdate(meta));

    const page = new Y.Doc();
    const p = new Y.XmlElement('paragraph');
    const link = new Y.XmlElement('pageLink');
    link.setAttribute('pageId', 'b');
    page.getXmlFragment('content').insert(0, [p]);
    p.insert(0, [new Y.XmlText('Pack the stove for #trip, see '), link]);
    await backend.applyUpdate('a', Y.encodeStateAsUpdate(page));

    const changed = new Promise<void>((resolve) => backend.onIndexChanged(resolve));
    const hits = await backend.search('stov');
    expect(hits.map((h) => h.pageId)).toEqual(['a']);
    expect(hits[0].snippet).toContainEqual({ hit: 'stove' });
    await changed;

    expect(await backend.backlinks('b')).toEqual([
      { pageId: 'a', contexts: [[{ text: 'Pack the stove for #trip, see ' }, { link: 'b' }]] },
    ]);
    expect(await backend.tags()).toEqual([{ name: 'trip', count: 1 }]);
    expect(await backend.pagesWithTag('#Trip')).toEqual(['a']);

    pages.get('a')!.set('trashedAt', 1);
    await backend.applyUpdate('ws', Y.encodeStateAsUpdate(meta));
    expect(await backend.search('stove')).toEqual([]);
    expect(await backend.backlinks('b')).toEqual([]);
  });

  it('imports a sample folder through the open workspace doc', async () => {
    const backend = new MockBackend();
    const { id } = await backend.localWorkspace();
    const meta = new Y.Doc();
    Y.applyUpdate(meta, await backend.openDoc(id, 'ui', (u) => Y.applyUpdate(meta, u)));

    const result = await backend.importFolder();
    const pages = readPages(meta);
    expect(pages.map((p) => p.title).sort()).toEqual(['Ideas', 'Sample vault', 'Welcome']);
    expect(pages.find((p) => p.title === 'Welcome')?.parentId).toBe(result?.rootId);
    expect(await backend.backlinks(pages.find((p) => p.title === 'Ideas')!.id)).toHaveLength(1);
  });

  it('answers database queries from row properties, without page content', async () => {
    const backend = new MockBackend();
    const meta = new Y.Doc();
    createPage(meta, { id: 'db', title: 'Books', kind: 'database', now: 1000 });
    createPage(meta, { id: 'r1', parentId: 'db', title: 'Dune', now: 2000 });
    createPage(meta, { id: 'r2', parentId: 'db', title: 'Emma', now: 3000 });
    createPage(meta, { id: 'r3', parentId: 'db', title: 'Gone', now: 4000 });
    meta.getMap<Y.Map<unknown>>('pages').get('r3')!.set('trashedAt', 5);
    await backend.applyUpdate('ws', Y.encodeStateAsUpdate(meta));
    const row = new Y.Doc();
    row.getMap('props').set('pts', 7);
    await backend.applyUpdate('r2', Y.encodeStateAsUpdate(row));

    const query = {
      properties: { pts: { type: 'number' as const } },
      filters: [],
      sort: { property: 'pts', descending: true },
      utcOffset: 0,
    };
    const rows = await backend.queryDatabase('db', query);
    expect(rows.map((r) => [r.id, r.props.pts ?? null])).toEqual([
      ['r2', 7],
      ['r1', null],
    ]);
    expect(rows[0].editedAt).toBe(await backend.pageEditedAt('r2'));
    expect(rows[1].editedAt).toBe(2000);
    expect(await backend.pageEditedAt('r1')).toBeNull();
    expect(await backend.queryDatabase('db', { ...query, filters: [{ property: 'pts', op: 'lt', value: 7 }] })).toEqual([]);
  });

  it('keeps the mirror status and tells listeners', async () => {
    const backend = new MockBackend();
    const seen: (string | null)[] = [];
    backend.onMirrorStatus((s) => seen.push(s.folder));
    expect((await backend.mirrorStatus()).folder).toBeNull();
    await backend.chooseMirrorFolder();
    await backend.stopMirror();
    expect(seen).toEqual(['~/Documents/Folio mirror', null]);
  });
});
