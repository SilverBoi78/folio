import { SvelteMap } from 'svelte/reactivity';
import type { Backend } from '../backend';
import { SyncedDoc } from '../sync/SyncedDoc';
import { compareSiblings } from '../workspace/pages';
import type { Workspace } from '../workspace/workspace.svelte';
import { buildQuery, type DbRow } from './query';
import {
  readProperties,
  readViews,
  rowProps,
  schemaMap,
  TITLE,
  viewsArray,
  type Filter,
  type Property,
  type PropValue,
  type View,
} from './schema';

export class DatabaseModel {
  properties = $state.raw<Property[]>([]);
  views = $state.raw<View[]>([]);
  rows = $state.raw<DbRow[]>([]);
  queried = $state(false);
  error = $state<string | null>(null);
  #live = new SvelteMap<string, Record<string, PropValue>>();
  #rowDocs = new Map<string, Promise<SyncedDoc>>();
  #view: View | null = null;
  #running: Promise<void> | null = null;
  #again = false;
  #stops: (() => void)[] = [];
  #closed = false;

  private constructor(
    readonly ws: Workspace,
    readonly id: string,
    readonly synced: SyncedDoc,
    readonly owned: boolean,
  ) {
    const read = () => {
      this.properties = readProperties(synced.doc);
      this.views = readViews(synced.doc);
      if (this.#view) {
        const fresh = this.views.find((v) => v.id === this.#view?.id);
        if (fresh) this.#view = fresh;
      }
      void this.refresh();
    };
    read();
    const schema = schemaMap(synced.doc);
    const views = viewsArray(synced.doc);
    schema.observeDeep(read);
    views.observeDeep(read);
    this.#stops.push(
      () => schema.unobserveDeep(read),
      () => views.unobserveDeep(read),
      ws.backend.onIndexChanged(() => void this.refresh()),
    );
  }

  static async open(ws: Workspace, id: string, synced?: SyncedDoc): Promise<DatabaseModel> {
    if (synced) return new DatabaseModel(ws, id, synced, false);
    return new DatabaseModel(ws, id, await SyncedDoc.open(ws.backend, id), true);
  }

  get backend(): Backend {
    return this.ws.backend;
  }

  get doc() {
    return this.synced.doc;
  }

  property(id: string): Property | undefined {
    return id === TITLE ? undefined : this.properties.find((p) => p.id === id);
  }

  use(view: View) {
    const changed = JSON.stringify(view) !== JSON.stringify(this.#view);
    this.#view = view;
    if (changed) void this.refresh();
  }

  async refresh(): Promise<void> {
    if (this.#closed || !this.#view) return;
    if (this.#running) {
      this.#again = true;
      return this.#running;
    }
    this.#running = (async () => {
      do {
        this.#again = false;
        const view = this.#view;
        if (!view) break;
        try {
          const rows = await this.backend.queryDatabase(this.id, buildQuery(this.properties, view));
          if (this.#closed) return;
          if (view === this.#view) {
            this.rows = rows;
            this.queried = true;
            this.error = null;
          } else {
            this.#again = true;
          }
        } catch (e) {
          this.error = e instanceof Error ? e.message : String(e);
        }
      } while (this.#again && !this.#closed);
    })();
    try {
      await this.#running;
    } finally {
      this.#running = null;
    }
  }

  value(row: DbRow, key: string): PropValue {
    const live = this.#live.get(row.id);
    return (live ? live[key] : row.props[key]) ?? null;
  }

  async setValue(rowId: string, key: string, value: PropValue) {
    const synced = await this.#openRow(rowId);
    if (!synced) return;
    const props = rowProps(synced.doc);
    const empty = value === null || value === '' || (Array.isArray(value) && value.length === 0);
    if (empty) props.delete(key);
    else props.set(key, value);
    await synced.flush();
    await this.refresh();
  }

  async addRow(values: Record<string, PropValue> = {}, index?: number): Promise<string> {
    const id = this.ws.create(this.id, index);
    await this.ws.meta.flush();
    const entries = Object.entries(values).filter(([, v]) => v !== null);
    if (entries.length) {
      const synced = await this.#openRow(id);
      if (synced) {
        synced.doc.transact(() => {
          for (const [k, v] of entries) rowProps(synced.doc).set(k, v);
        });
        await synced.flush();
      }
    }
    await this.refresh();
    return id;
  }

  defaultsFor(filters: Filter[]): Record<string, PropValue> {
    const values: Record<string, PropValue> = {};
    for (const f of filters) {
      const p = this.property(f.property);
      if (!p || f.value === undefined || f.value === null) continue;
      if (p.type === 'multiSelect' && f.op === 'contains' && typeof f.value === 'string') values[p.id] = [f.value];
      else if (f.op === 'is' && ['select', 'text', 'url', 'number', 'date', 'checkbox'].includes(p.type)) values[p.id] = f.value;
    }
    return values;
  }

  rowIndexBefore(rowId: string | null, movingId: string): number {
    const siblings = this.ws.pages
      .filter((p) => p.parentId === this.id && p.id !== movingId && !this.ws.isTrashed(p.id))
      .sort(compareSiblings);
    if (rowId === null) return siblings.length;
    const at = siblings.findIndex((p) => p.id === rowId);
    return at < 0 ? siblings.length : at;
  }

  async #openRow(rowId: string): Promise<SyncedDoc | null> {
    let pending = this.#rowDocs.get(rowId);
    if (!pending) {
      pending = SyncedDoc.open(this.backend, rowId).then((synced) => {
        const props = rowProps(synced.doc);
        const snapshot = () => this.#live.set(rowId, props.toJSON() as Record<string, PropValue>);
        snapshot();
        props.observe(snapshot);
        return synced;
      });
      this.#rowDocs.set(rowId, pending);
    }
    try {
      return await pending;
    } catch (e) {
      this.#rowDocs.delete(rowId);
      this.error = e instanceof Error ? e.message : String(e);
      return null;
    }
  }

  async close() {
    this.#closed = true;
    this.#stops.forEach((stop) => stop());
    const docs = [...this.#rowDocs.values()];
    this.#rowDocs.clear();
    await Promise.allSettled([
      this.owned ? this.synced.close() : this.synced.flush(),
      ...docs.map((d) => d.then((s) => s.close())),
    ]);
  }
}
