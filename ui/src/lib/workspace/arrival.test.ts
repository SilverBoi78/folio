import { describe, expect, it } from 'vitest';
import * as Y from 'yjs';
import { MockBackend } from '../backend/MockBackend';
import type { Shared } from '../backend';
import { today } from '../dates';
import { appendBlocks, newPageFrom, placeArrival, textBlocks } from './arrival';
import { readContent } from './templates';
import { Workspace } from './workspace.svelte';

const PNG = Uint8Array.from([137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82]);
const shared = (over: Partial<Shared>): Shared => ({ kind: 'share', title: '', text: '', pictures: [], skipped: 0, ...over });

async function contentOf(ws: Workspace, id: string) {
  const doc = new Y.Doc();
  Y.applyUpdate(doc, await ws.backend.loadDoc(id));
  return readContent(doc)?.content ?? [];
}

describe('what other apps share', () => {
  it('a link gets the name of the page it came from', () => {
    const [block] = textBlocks({ title: 'Best pancakes', text: 'https://example.com/pancakes' });
    expect(block.content).toEqual([
      { type: 'text', text: 'Best pancakes', marks: [{ type: 'link', attrs: { href: 'https://example.com/pancakes' } }] },
    ]);
  });

  it('links inside text work, without the punctuation after them', () => {
    const [block] = textBlocks({ title: '', text: 'See https://example.com/a, then rest.' });
    expect(block.content?.map((n) => n.text)).toEqual(['See ', 'https://example.com/a', ', then rest.']);
  });

  it('a new page is named after its title, its first line or its site', () => {
    expect(newPageFrom(shared({ text: 'https://www.example.com/x' })).title).toBe('example.com');
    expect(newPageFrom(shared({ text: 'Shopping\nEggs\n\nMilk' }))).toMatchObject({ title: 'Shopping', blocks: [{}, {}] });
    expect(newPageFrom(shared({ title: 'Recipe', text: 'Eggs' })).title).toBe('Recipe');
    const long = 'word '.repeat(60).trim();
    const page = newPageFrom(shared({ text: long }));
    expect(page.title.length).toBeLessThanOrEqual(80);
    expect(page.blocks[0].content?.[0].text).toBe(long);
    expect(newPageFrom(shared({ text: 'https://a.example/x https://b.example/y' })).title).toBe('Shared text');
  });

  it('lands after what is there and before an empty last line', () => {
    const doc = new Y.Doc();
    const text = (t: string) => ({ type: 'paragraph', content: [{ type: 'text', text: t }] });
    appendBlocks(doc, [text('one'), { type: 'paragraph' }]);
    appendBlocks(doc, [text('two')]);
    expect(readContent(doc)?.content?.map((n) => n.content?.[0].text)).toEqual(['one', 'two', undefined]);
  });

  it('is added to today’s note twice without replacing anything', async () => {
    const ws = await Workspace.open(new MockBackend({ blank: true }));
    const first = await placeArrival(ws, shared({ text: 'Call Bea' }), { kind: 'today' });
    const second = await placeArrival(ws, shared({ text: 'Buy milk', pictures: [{ name: 'fridge', load: async () => PNG }] }), { kind: 'today' });
    expect(second.pageId).toBe(first.pageId);
    expect(ws.byId.get(first.pageId)?.title).toBe(today());
    const blocks = await contentOf(ws, first.pageId);
    expect(blocks.map((b) => b.type)).toEqual(['paragraph', 'image', 'paragraph']);
    expect(blocks[1].attrs?.alt).toBe('fridge');
  });

  it('says how many things couldn’t be added', async () => {
    const ws = await Workspace.open(new MockBackend({ blank: true }));
    const broken = { name: 'x', load: () => Promise.reject(new Error('gone')) };
    const placed = await placeArrival(ws, shared({ text: 'Hello', pictures: [broken], skipped: 1 }), { kind: 'new' });
    expect(placed.missed).toBe(2);
    await expect(placeArrival(ws, shared({ pictures: [broken] }), { kind: 'new' })).rejects.toThrow('couldn’t be read');
  });
});
