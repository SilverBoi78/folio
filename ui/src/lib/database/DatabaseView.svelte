<script lang="ts">
  import {
    ArrowUpDown,
    Database,
    Funnel,
    SquareKanban,
    Maximize2,
    Plus,
    Settings2,
    Sheet,
    Trash,
  } from '@lucide/svelte';
  import { onMount, untrack } from 'svelte';
  import { message } from '../errors';
  import type { SyncedDoc } from '../sync/SyncedDoc';
  import { getAppUi } from '../ui.svelte';
  import { displayTitle } from '../workspace/workspace.svelte';
  import BoardView from './BoardView.svelte';
  import FilterMenu from './FilterMenu.svelte';
  import { DatabaseModel } from './model.svelte';
  import Popover from './Popover.svelte';
  import PropertiesMenu from './PropertiesMenu.svelte';
  import PropertyMenu from './PropertyMenu.svelte';
  import { addView, deleteView, updateView, type ViewType } from './schema';
  import SortMenu from './SortMenu.svelte';
  import TableView from './TableView.svelte';
  import './database.css';

  interface Props {
    databaseId: string;
    inline?: boolean;
    readonly?: boolean;
    initialView?: string | null;
    synced?: SyncedDoc;
  }

  let { databaseId, inline = false, readonly = false, initialView = null, synced }: Props = $props();
  const ui = getAppUi();
  const ws = ui.workspace;
  const VIEW_KEY = 'folio.dbView.';

  type Open =
    | { kind: 'filter' | 'sort' | 'props' | 'add-view' | 'view'; anchor: HTMLElement }
    | { kind: 'property'; anchor: HTMLElement; id: string };

  let model = $state.raw<DatabaseModel | null>(null);
  let failed = $state<string | null>(null);
  // svelte-ignore state_referenced_locally
  let viewId = $state<string | null>(initialView ?? readStoredView());
  let open = $state<Open | null>(null);
  let toolbar = $state<HTMLElement>();
  let scroller = $state<HTMLElement>();

  let page = $derived(ws.byId.get(databaseId));
  let trashedDb = $derived(ws.isTrashed(databaseId));
  let locked = $derived(readonly || trashedDb);
  let view = $derived(model ? (model.views.find((v) => v.id === viewId) ?? model.views[0] ?? null) : null);
  let rows = $derived(
    model
      ? model.rows.filter((r) => {
          const p = ws.byId.get(r.id);
          return p?.parentId === databaseId && (trashedDb || !ws.isTrashed(r.id));
        })
      : [],
  );
  let editing = $derived(open?.kind === 'property' ? model?.property(open.id) : undefined);

  onMount(() => {
    let cancelled = false;
    let opened: DatabaseModel | null = null;
    DatabaseModel.open(ws, databaseId, synced)
      .then((m) => {
        opened = m;
        if (cancelled) void m.close();
        else model = m;
      })
      .catch((e) => (failed = message(e)));
    return () => {
      cancelled = true;
      void opened?.close();
    };
  });

  $effect(() => {
    if (model && view) model.use(view);
  });

  $effect(() => {
    void view?.id;
    void view?.type;
    untrack(() => scroller)?.scrollTo?.({ left: 0 });
  });

  function readStoredView(): string | null {
    try {
      return localStorage.getItem(VIEW_KEY + databaseId);
    } catch {
      return null;
    }
  }

  function pickView(id: string, anchor: HTMLElement) {
    if (view?.id === id && !locked) {
      open = { kind: 'view', anchor };
      return;
    }
    viewId = id;
    try {
      localStorage.setItem(VIEW_KEY + databaseId, id);
    } catch {}
  }

  function newView(type: ViewType) {
    if (!model) return;
    const id = addView(model.doc, type);
    open = null;
    viewId = id;
  }

  function toggle(kind: 'filter' | 'sort' | 'props' | 'add-view', anchor: HTMLElement) {
    open = open?.kind === kind ? null : { kind, anchor };
  }

  function editProperty(id: string, anchor: HTMLElement) {
    open = { kind: 'property', anchor, id };
  }

  async function newRow() {
    if (!model || !view) return;
    const id = await model.addRow(model.defaultsFor(view.filters));
    ui.open(id);
    ui.focusTitleFor = id;
  }
</script>

<div class="database" class:inline data-db={databaseId}>
  {#if inline}
    <div class="db-title">
      <button class="db-name" onclick={() => ui.open(databaseId)} title="Open as a full page">
        <span class="db-icon" aria-hidden="true">{#if page?.icon}{page.icon}{:else}<Database size={16} />{/if}</span>
        <span>{page ? displayTitle(page) : 'Deleted database'}</span>
        <Maximize2 size={13} />
      </button>
    </div>
  {/if}

  {#if failed}
    <p class="error" role="alert">This database couldn't be opened: {failed}</p>
  {:else if !page && inline}
    <p class="empty">This database was deleted.</p>
  {:else if model && view}
    <div class="bar" bind:this={toolbar}>
      <div class="tabs">
        <div class="tablist" role="tablist" aria-label="Views">
        {#each model.views as v (v.id)}
          <button
            role="tab"
            class="tab"
            aria-selected={v.id === view.id}
            title={v.id === view.id && !locked ? 'Click to rename or delete this view' : undefined}
            onclick={(e) => pickView(v.id, e.currentTarget)}
          >
            {#if v.type === 'board'}<SquareKanban size={14} />{:else}<Sheet size={14} />{/if}
            {v.name || 'Untitled view'}
          </button>
        {/each}
        </div>
        {#if !locked}
          <button class="tool icon" aria-label="Add a view" title="Add a view" onclick={(e) => toggle('add-view', e.currentTarget)}
            ><Plus size={15} /></button
          >
        {/if}
      </div>
      <div class="tools">
        <button
          class="tool"
          class:on={view.filters.length > 0}
          aria-haspopup="dialog"
          disabled={locked && !view.filters.length}
          onclick={(e) => toggle('filter', e.currentTarget)}
        >
          <Funnel size={14} />Filter{#if view.filters.length}<span class="badge">{view.filters.length}</span>{/if}
        </button>
        <button
          class="tool"
          class:on={!!view.sort}
          aria-haspopup="dialog"
          disabled={locked}
          onclick={(e) => toggle('sort', e.currentTarget)}><ArrowUpDown size={14} />Sort</button
        >
        <button
          class="tool"
          aria-haspopup="dialog"
          disabled={locked}
          onclick={(e) => toggle('props', e.currentTarget)}><Settings2 size={14} />Properties</button
        >
        {#if !locked}
          <button class="tool primary" onclick={newRow}><Plus size={14} />New</button>
        {/if}
      </div>
    </div>

    <div class="db-scroll" bind:this={scroller}>
      {#if view.type === 'board'}
        <BoardView {model} {view} {rows} readonly={locked} />
      {:else}
        <TableView {model} {view} {rows} readonly={locked} onEditProperty={editProperty} />
      {/if}
      {#if model.queried && !rows.length}
        <p class="empty">
          {view.filters.length ? 'No rows match these filters.' : locked ? 'No rows.' : 'No rows yet. Add one with New.'}
        </p>
      {/if}
      {#if model.error}
        <p class="error" role="alert">{model.error}</p>
      {/if}
    </div>
  {:else}
    <p class="empty" aria-busy="true">Loading…</p>
  {/if}
</div>

{#if model && view && open}
  {#if open.kind === 'filter'}
    <FilterMenu {model} {view} anchor={open.anchor} onClose={() => (open = null)} />
  {:else if open.kind === 'sort'}
    <SortMenu {model} {view} anchor={open.anchor} onClose={() => (open = null)} />
  {:else if open.kind === 'props'}
    {@const anchor = open.anchor}
    <PropertiesMenu {model} {view} {anchor} onEdit={(id) => editProperty(id, anchor)} onClose={() => (open = null)} />
  {:else if open.kind === 'property' && editing}
    <PropertyMenu {model} property={editing} {view} anchor={open.anchor} onClose={() => (open = null)} />
  {:else if open.kind === 'add-view'}
    <Popover anchor={open.anchor} label="Add a view" width="200px" onClose={() => (open = null)}>
      <button onclick={() => newView('table')}><Sheet size={15} />Table</button>
      <button onclick={() => newView('board')}><SquareKanban size={15} />Board</button>
    </Popover>
  {:else if open.kind === 'view'}
    {@const current = view}
    <Popover anchor={open.anchor} label="Edit view" width="240px" onClose={() => (open = null)}>
      <input
        class="db-input"
        aria-label="View name"
        value={current.name}
        oninput={(e) => model && updateView(model.doc, current.id, { name: e.currentTarget.value })}
        onkeydown={(e) => e.key === 'Enter' && (open = null)}
      />
      <button
        aria-pressed={current.type === 'table'}
        onclick={() => model && updateView(model.doc, current.id, { type: 'table' })}><Sheet size={15} />Table</button
      >
      <button
        aria-pressed={current.type === 'board'}
        onclick={() => {
          if (!model) return;
          const groupBy = current.groupBy ?? model.properties.find((p) => p.type === 'select')?.id ?? null;
          updateView(model.doc, current.id, { type: 'board', groupBy });
        }}><SquareKanban size={15} />Board</button
      >
      {#if model.views.length > 1}
        <button
          class="danger"
          onclick={() => {
            if (model) deleteView(model.doc, current.id);
            open = null;
            toolbar?.querySelector<HTMLElement>('[role="tab"]')?.focus();
          }}><Trash size={15} />Delete view</button
        >
      {/if}
    </Popover>
  {/if}
{/if}

<style>
  .database {
    display: flex;
    flex-direction: column;
    min-height: 0;
  }

  .database:not(.inline) {
    flex: 1;
  }

  .database.inline {
    margin: 1.2em 0;
  }

  .db-title {
    margin-bottom: 4px;
  }

  .db-name {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    min-height: var(--touch-min);
    margin-left: -6px;
    padding: 0 6px;
    border: 0;
    border-radius: var(--radius-sm);
    background: none;
    color: inherit;
    font-size: var(--text-lg);
    font-weight: 600;
  }

  .db-name :global(svg:last-child) {
    color: var(--faint);
  }

  .db-name:hover {
    background: var(--hover);
  }

  .db-icon {
    display: grid;
    place-items: center;
    color: var(--muted);
    font-family: 'Noto Color Emoji', 'Segoe UI Emoji', 'Apple Color Emoji', sans-serif;
  }

  .bar {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 4px 12px;
    padding-bottom: 6px;
  }

  .tabs,
  .tablist,
  .tools {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 2px;
  }

  .tab,
  .tool {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    min-height: var(--touch-min);
    padding: 0 9px;
    border: 0;
    border-radius: var(--radius-sm);
    background: none;
    color: var(--muted);
    font-size: var(--text-ui);
    white-space: nowrap;
  }

  .tab:hover,
  .tool:hover:not(:disabled) {
    background: var(--hover);
    color: var(--fg);
  }

  .tab[aria-selected='true'] {
    color: var(--fg);
    font-weight: 600;
    box-shadow: inset 0 -2px 0 var(--fg);
    border-radius: var(--radius-sm) var(--radius-sm) 0 0;
  }

  .tool.icon {
    padding: 0;
    width: var(--touch-min);
    justify-content: center;
  }

  .tool.on {
    color: var(--accent);
  }

  .tool:disabled {
    opacity: 0.5;
  }

  .tool.primary {
    margin-left: 4px;
    background: var(--accent);
    color: var(--accent-fg);
    font-weight: 600;
  }

  .tool.primary:hover {
    background: var(--accent);
    color: var(--accent-fg);
    filter: brightness(1.08);
  }

  .badge {
    min-width: 18px;
    padding: 0 5px;
    border-radius: 9px;
    background: var(--accent-soft);
    color: var(--accent);
    font-size: var(--text-xs);
    font-weight: 600;
    text-align: center;
  }

  .db-scroll {
    overflow-x: auto;
  }

  .database:not(.inline) .db-scroll {
    flex: 1;
    min-height: 0;
    overflow: auto;
  }

  .empty {
    margin: 0;
    padding: 14px 8px;
    color: var(--muted);
  }

  .error {
    color: var(--tag-rose-fg);
  }

  :global([data-phone]) .tools {
    flex: 1 0 100%;
    flex-wrap: nowrap;
    gap: 0;
  }

  :global([data-phone]) .tool {
    padding: 0 8px;
  }

  :global([data-phone]) .tools .tool:first-child {
    margin-left: -8px;
  }

  :global([data-phone]) .tool.primary {
    margin-left: auto;
    padding: 0 12px;
  }

  @media print {
    .bar :global(.tool),
    .bar :global(.tool.icon) {
      display: none;
    }

    .database:not(.inline) .db-scroll {
      overflow: visible;
    }
  }
</style>
