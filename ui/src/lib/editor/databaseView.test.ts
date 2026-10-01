/// <reference types="node" />
import { existsSync, readFileSync, writeFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { getSchema } from '@tiptap/core';
import { prosemirrorJSONToYDoc, yXmlFragmentToProsemirrorJSON } from '@tiptap/y-tiptap';
import { describe, expect, it } from 'vitest';
import * as Y from 'yjs';
import { schemaExtensions } from './extensions';

const FIXTURE = resolve(process.cwd(), '../crates/core/fixtures/database-view.ydoc');

const json = {
  type: 'doc',
  content: [
    { type: 'paragraph', content: [{ type: 'text', text: 'Reading list:' }] },
    { type: 'databaseView', attrs: { databaseId: 'p-db', viewId: 'v-board' } },
    { type: 'databaseView', attrs: { databaseId: 'p-db2', viewId: null } },
  ],
};

describe('inline database node', () => {
  it('stores only the database and view ids, which the Rust side reads', () => {
    if (process.env.UPDATE_FIXTURES || !existsSync(FIXTURE)) {
      const doc = prosemirrorJSONToYDoc(getSchema(schemaExtensions()), json, 'content');
      writeFileSync(FIXTURE, Y.encodeStateAsUpdate(doc));
    }
    const doc = new Y.Doc();
    Y.applyUpdate(doc, new Uint8Array(readFileSync(FIXTURE)));
    const schema = getSchema(schemaExtensions());
    const node = schema.nodeFromJSON(yXmlFragmentToProsemirrorJSON(doc.getXmlFragment('content')));
    node.check();
    expect(node.toJSON()).toEqual(schema.nodeFromJSON(json).toJSON());
  });
});
