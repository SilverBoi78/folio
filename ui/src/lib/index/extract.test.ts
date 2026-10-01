/// <reference types="node" />
import { existsSync, readFileSync, writeFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { getSchema } from '@tiptap/core';
import { prosemirrorJSONToYDoc, yXmlFragmentToProsemirrorJSON } from '@tiptap/y-tiptap';
import { describe, expect, it } from 'vitest';
import * as Y from 'yjs';
import { schemaExtensions } from '../editor/extensions';
import { extractPage, LINK_CLOSE, LINK_OPEN } from './extract';
import { scanTags } from './tags';

const FIXTURES = resolve(process.cwd(), '../crates/core/fixtures');
const FIXTURE = resolve(FIXTURES, 'page.ydoc');
const EXPECTED = resolve(FIXTURES, 'page.json');

const t = (text: string, marks?: { type: string }[]) => ({ type: 'text', text, ...(marks ? { marks } : {}) });
const p = (...content: object[]) => ({ type: 'paragraph', content });
const link = (pageId: string) => ({ type: 'pageLink', attrs: { pageId } });

const fixtureJson = {
  type: 'doc',
  content: [
    { type: 'heading', attrs: { level: 2 }, content: [t('Trip plan #Travel')] },
    p(t('See '), link('p-guide'), t(' and '), t('#camping', [{ type: 'code' }]), t(' gear #gear-2026')),
    {
      type: 'bulletList',
      content: [{ type: 'listItem', content: [p(t('Bring '), t('the stove', [{ type: 'bold' }]), t(' '), link('p-stove'))] }],
    },
    p(
      t('Mixed '),
      t('bold', [{ type: 'bold' }]),
      t(' '),
      t('italic', [{ type: 'italic' }]),
      t(' '),
      t('struck', [{ type: 'strike' }]),
      t(' '),
      t('under', [{ type: 'underline' }]),
      t(' and a '),
      { type: 'text', text: 'link', marks: [{ type: 'link', attrs: { href: 'https://example.com/docs' } }] },
    ),
    {
      type: 'orderedList',
      attrs: { start: 3 },
      content: [
        {
          type: 'listItem',
          content: [p(t('Third')), { type: 'bulletList', content: [{ type: 'listItem', content: [p(t('Nested'))] }] }],
        },
      ],
    },
    {
      type: 'taskList',
      content: [
        { type: 'taskItem', attrs: { checked: true }, content: [p(t('Book the site'))] },
        {
          type: 'taskItem',
          attrs: { checked: false },
          content: [p(t('Ask '), link('p-guide'), t(' by '), { type: 'dueDate', attrs: { date: '2026-10-05' } })],
        },
      ],
    },
    { type: 'codeBlock', attrs: { language: 'js' }, content: [t("const tag = '#notatag';")] },
    { type: 'blockquote', content: [p(t('Line one'), { type: 'hardBreak' }, t('line two #quote'))] },
    { type: 'callout', attrs: { icon: '💡' }, content: [p(t('Tip: (#wrapped) works'))] },
    {
      type: 'details',
      content: [
        { type: 'detailsSummary', content: [t('More')] },
        { type: 'detailsContent', content: [p(t('Hidden #inside'))] },
      ],
    },
    {
      type: 'table',
      content: [
        { type: 'tableRow', content: [{ type: 'tableHeader', content: [p(t('Head'))] }] },
        { type: 'tableRow', content: [{ type: 'tableCell', content: [p(t('Cell #cell'))] }] },
      ],
    },
    { type: 'image', attrs: { attachment: 'a'.repeat(64), alt: 'map' } },
    { type: 'horizontalRule' },
    p(t("issue #42 isn't a tag")),
  ],
};

function fixtureBytes(): Uint8Array {
  if (process.env.UPDATE_FIXTURES || !existsSync(FIXTURE)) {
    const doc = prosemirrorJSONToYDoc(getSchema(schemaExtensions()), fixtureJson, 'content');
    writeFileSync(FIXTURE, Y.encodeStateAsUpdate(doc));
  }
  return new Uint8Array(readFileSync(FIXTURE));
}

const unmark = (s: string) => s.replaceAll(LINK_OPEN, '[[').replaceAll(LINK_CLOSE, ']]');

describe('page extraction', () => {
  it('reads the editor fixture the same way the Rust indexer does', () => {
    const doc = new Y.Doc();
    Y.applyUpdate(doc, fixtureBytes());
    const content = extractPage(doc)!;
    const expected = JSON.parse(readFileSync(EXPECTED, 'utf8'));
    expect(content.body).toBe(expected.body);
    expect(content.tags).toEqual(expected.tags);
    expect(content.links.map((l) => ({ target: l.target, context: unmark(l.context) }))).toEqual(expected.links);
    expect(content.tasks.map((task) => ({ text: unmark(task.text), checked: task.checked, due: task.due }))).toEqual(expected.tasks);
  });

  it('opens pages the Rust Markdown importer writes', () => {
    const doc = new Y.Doc();
    Y.applyUpdate(doc, new Uint8Array(readFileSync(resolve(FIXTURES, 'page.imported.ydoc'))));
    const schema = getSchema(schemaExtensions());
    const imported = schema.nodeFromJSON(yXmlFragmentToProsemirrorJSON(doc.getXmlFragment('content')));
    imported.check();
    expect(imported.toJSON()).toEqual(schema.nodeFromJSON(fixtureJson).toJSON());
  });

  it('returns null for docs that are not pages', () => {
    const doc = new Y.Doc();
    doc.getMap('pages').set('x', new Y.Map());
    expect(extractPage(doc)).toBeNull();
  });
});

describe('tags', () => {
  const names = (s: string) => scanTags(s).map((m) => m.name);

  it('match the Rust rules', () => {
    expect(names('#todo and #Ideas/Later')).toEqual(['todo', 'ideas/later']);
    expect(names('(#wrapped) [#x]')).toEqual(['wrapped', 'x']);
    expect(names('issue #42, a#b, https://x.com/#frag, ##')).toEqual([]);
    expect(names('#2026-plans')).toEqual(['2026-plans']);
    expect(names('#café_ok')).toEqual(['café_ok']);
    expect(scanTags('é #ü')).toEqual([{ from: 2, to: 4, name: 'ü' }]);
  });
});
