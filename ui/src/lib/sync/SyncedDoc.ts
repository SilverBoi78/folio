import * as Y from 'yjs';
import type { Backend } from '../backend';

/** Transaction origin for updates that came from the backend, so they aren't sent back. */
export const REMOTE = Symbol('remote');

export type SaveState = 'saved' | 'saving' | 'error';

/**
 * A Y.Doc kept in step with the backend: local changes are sent as Yjs
 * updates, and changes from other peers are applied as they arrive.
 *
 * Sends are serialized. Updates made while a send is in flight are merged
 * and sent together afterwards, so fast typing doesn't flood the IPC bridge.
 */
export class SyncedDoc {
  readonly doc = new Y.Doc();
  readonly subscriber = crypto.randomUUID();
  #pending: Uint8Array[] = [];
  #sending: Promise<void> | null = null;
  #closed = false;
  #saveState: SaveState = 'saved';
  #listeners = new Set<(state: SaveState, error?: unknown) => void>();

  private constructor(
    readonly backend: Backend,
    readonly docId: string,
  ) {}

  static async open(backend: Backend, docId: string): Promise<SyncedDoc> {
    const synced = new SyncedDoc(backend, docId);
    const state = await backend.openDoc(docId, synced.subscriber, (update) => synced.#receive(update));
    Y.applyUpdate(synced.doc, state, REMOTE);
    synced.doc.on('update', (update: Uint8Array, origin: unknown) => {
      if (origin !== REMOTE) synced.#enqueue(update);
    });
    return synced;
  }

  get saveState(): SaveState {
    return this.#saveState;
  }

  /** Called whenever the save state changes. Returns an unsubscribe function. */
  onSaveState(listener: (state: SaveState, error?: unknown) => void): () => void {
    this.#listeners.add(listener);
    return () => this.#listeners.delete(listener);
  }

  /** Resolves once every local change so far has been handed to the backend (or failed to). */
  async flush(): Promise<void> {
    this.retry();
    while (this.#sending) await this.#sending;
  }

  /** Sends what's left, unsubscribes and destroys the doc. */
  async close(): Promise<void> {
    if (this.#closed) return;
    await this.flush();
    this.#closed = true;
    try {
      await this.backend.closeDoc(this.docId, this.subscriber);
    } finally {
      this.doc.destroy();
    }
  }

  #receive(update: Uint8Array) {
    if (!this.#closed) Y.applyUpdate(this.doc, update, REMOTE);
  }

  #enqueue(update: Uint8Array) {
    if (this.#closed) return;
    this.#pending.push(update);
    this.#sending ??= this.#pump();
  }

  async #pump() {
    this.#setSaveState('saving');
    try {
      while (this.#pending.length) {
        const batch = this.#pending.length === 1 ? this.#pending[0] : Y.mergeUpdates(this.#pending);
        const count = this.#pending.length;
        try {
          await this.backend.applyUpdate(this.docId, batch, this.subscriber);
        } catch (error) {
          // Keep the changes queued; the next edit (or flush) tries again.
          this.#setSaveState('error', error);
          return;
        }
        this.#pending.splice(0, count);
      }
      this.#setSaveState('saved');
    } finally {
      this.#sending = null;
    }
  }

  /** Retries sending changes that failed to save. */
  retry() {
    if (this.#pending.length) this.#sending ??= this.#pump();
  }

  #setSaveState(state: SaveState, error?: unknown) {
    this.#saveState = state;
    for (const listener of this.#listeners) listener(state, error);
  }
}
