import { describe, expect, it, vi } from 'vitest';
import * as Y from 'yjs';
import { MockBackend } from '../backend/MockBackend';
import { SyncedDoc } from './SyncedDoc';

const text = (doc: Y.Doc) => doc.getText('content').toString();

describe('SyncedDoc', () => {
  it('loads the stored state and persists local edits', async () => {
    const backend = new MockBackend();
    const first = await SyncedDoc.open(backend, 'page');
    first.doc.getText('content').insert(0, 'Hello');
    await first.close();

    const again = await SyncedDoc.open(backend, 'page');
    expect(text(again.doc)).toBe('Hello');
  });

  it('keeps two peers of the same doc in step', async () => {
    const backend = new MockBackend();
    const a = await SyncedDoc.open(backend, 'page');
    const b = await SyncedDoc.open(backend, 'page');

    a.doc.getText('content').insert(0, 'from a');
    await a.flush();
    expect(text(b.doc)).toBe('from a');

    b.doc.getText('content').insert(6, ', and b');
    await b.flush();
    expect(text(a.doc)).toBe('from a, and b');
  });

  it('does not send remote changes back', async () => {
    const backend = new MockBackend();
    const a = await SyncedDoc.open(backend, 'page');
    const b = await SyncedDoc.open(backend, 'page');
    const spy = vi.spyOn(backend, 'applyUpdate');

    a.doc.getText('content').insert(0, 'x');
    await a.flush();
    await b.flush();
    expect(spy).toHaveBeenCalledTimes(1);
  });

  it('batches edits made while a save is in flight', async () => {
    const backend = new MockBackend();
    const doc = await SyncedDoc.open(backend, 'page');
    const spy = vi.spyOn(backend, 'applyUpdate');

    const t = doc.doc.getText('content');
    for (const ch of 'typing') t.insert(t.length, ch);
    await doc.flush();

    // One send for the first keystroke, one merged send for the rest.
    expect(spy).toHaveBeenCalledTimes(2);
    const stored = new Y.Doc();
    Y.applyUpdate(stored, await backend.loadDoc('page'));
    expect(text(stored)).toBe('typing');
  });

  it('reports failures and retries them later', async () => {
    const backend = new MockBackend();
    const doc = await SyncedDoc.open(backend, 'page');
    const states: string[] = [];
    doc.onSaveState((s) => states.push(s));

    const spy = vi.spyOn(backend, 'applyUpdate').mockRejectedValueOnce(new Error('disk full'));
    doc.doc.getText('content').insert(0, 'kept');
    await doc.flush();
    expect(doc.saveState).toBe('error');

    await doc.flush(); // flushing (or the next edit) retries
    expect(doc.saveState).toBe('saved');
    expect(states).toEqual(['saving', 'error', 'saving', 'saved']);
    expect(spy).toHaveBeenCalledTimes(2);

    const stored = new Y.Doc();
    Y.applyUpdate(stored, await backend.loadDoc('page'));
    expect(text(stored)).toBe('kept');
  });
});
