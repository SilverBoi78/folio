<script lang="ts">
  import { ArrowDownWideNarrow, ArrowUpNarrowWide, Maximize2, Plus } from '@lucide/svelte';
  import { tick } from 'svelte';
  import PageIcon from '../components/PageIcon.svelte';
  import { device } from '../touch/device.svelte';
  import { hold, type HoldOptions } from '../touch/hold';
  import { getAppUi } from '../ui.svelte';
  import { displayTitle } from '../workspace/workspace.svelte';
  import type { DatabaseModel } from './model.svelte';
  import PropertyCell from './PropertyCell.svelte';
  import ValuePopover from './ValuePopover.svelte';
  import { addOption, addProperty, TITLE, typeLabel, updateView, type Property, type View } from './schema';
  import type { DbRow } from './query';

  interface Props {
    model: DatabaseModel;
    view: View;
    rows: DbRow[];
    readonly: boolean;
    onEditProperty: (id: string, anchor: HTMLElement) => void;
  }

  let { model, view, rows, readonly, onEditProperty }: Props = $props();
  const ui = getAppUi();
  const ws = ui.workspace;

  const TITLE_WIDTH = 280;
  const PROP_WIDTH = 180;
  const PHONE_TITLE_WIDTH = 168;
  const PHONE_PROP_WIDTH = 140;
  const MIN_WIDTH = 72;

  let columns = $derived(model.properties.filter((p) => !view.hidden.includes(p.id)));
  let dragging = $state<{ id: string; width: number } | null>(null);
  let editingTitle = $state<string | null>(null);
  let titleDraft = $state('');
  let titleInput = $state<HTMLInputElement>();
  let focusTitleOf = $state<string | null>(null);
  let popover = $state<{ row: DbRow; column: Property; anchor: HTMLElement } | null>(null);

  function widthOf(id: string): number {
    if (dragging?.id === id) return dragging.width;
    if (device.phone) return id === TITLE ? PHONE_TITLE_WIDTH : Math.min(view.widths[id] ?? PHONE_PROP_WIDTH, 260);
    return view.widths[id] ?? (id === TITLE ? TITLE_WIDTH : PROP_WIDTH);
  }

  let template = $derived(
    [TITLE, ...columns.map((c) => c.id)].map((id) => `${widthOf(id)}px`).join(' ') + (readonly ? ' 1fr' : ' 44px 1fr'),
  );

  $effect(() => {
    const id = focusTitleOf;
    if (id && rows.some((r) => r.id === id)) {
      focusTitleOf = null;
      void startTitle(id);
    }
  });

  function setWidth(id: string, width: number) {
    updateView(model.doc, view.id, { widths: { ...view.widths, [id]: Math.round(Math.max(MIN_WIDTH, width)) } });
  }

  function startResize(e: PointerEvent, id: string) {
    e.preventDefault();
    const handle = e.currentTarget as HTMLElement;
    handle.setPointerCapture(e.pointerId);
    const startX = e.clientX;
    const start = widthOf(id);
    dragging = { id, width: start };
    const move = (ev: PointerEvent) => (dragging = { id, width: Math.max(MIN_WIDTH, start + ev.clientX - startX) });
    const up = () => {
      handle.removeEventListener('pointermove', move);
      handle.removeEventListener('pointerup', up);
      handle.removeEventListener('pointercancel', up);
      if (dragging) setWidth(id, dragging.width);
      dragging = null;
    };
    handle.addEventListener('pointermove', move);
    handle.addEventListener('pointerup', up);
    handle.addEventListener('pointercancel', up);
  }

  function resizeKey(e: KeyboardEvent, id: string) {
    if (e.key !== 'ArrowLeft' && e.key !== 'ArrowRight') return;
    e.preventDefault();
    setWidth(id, widthOf(id) + (e.key === 'ArrowRight' ? 16 : -16));
  }

  function pickTitle(id: string) {
    if (device.touch) ui.open(id);
    else void startTitle(id);
  }

  async function startTitle(id: string) {
    if (readonly) return;
    titleDraft = ws.byId.get(id)?.title ?? '';
    editingTitle = id;
    await tick();
    titleInput?.focus();
    titleInput?.select();
  }

  function commitTitle() {
    if (editingTitle) ws.rename(editingTitle, titleDraft.trim());
    editingTitle = null;
  }

  function titleKeydown(e: KeyboardEvent, id: string) {
    if (e.key === 'Enter') {
      e.preventDefault();
      commitTitle();
      tick().then(() => document.querySelector<HTMLElement>(`[data-row="${id}"] .title-text`)?.focus());
    } else if (e.key === 'Escape') {
      e.preventDefault();
      e.stopPropagation();
      editingTitle = null;
    }
  }

  async function newRow() {
    const id = await model.addRow(model.defaultsFor(view.filters));
    focusTitleOf = id;
  }

  async function newProperty(anchor: HTMLElement) {
    const id = addProperty(model.doc, 'text');
    await tick();
    const header = document.querySelector<HTMLElement>(`[data-db="${model.id}"] [data-column="${id}"]`);
    onEditProperty(id, header ?? anchor);
  }

  function rowMenu(e: MouseEvent, id: string) {
    e.preventDefault();
    const row = e.currentTarget as HTMLElement;
    ui.menu = { pageId: id, anchor: row.querySelector<HTMLElement>('.open-row') ?? row, inTree: false };
  }

  const holding: HoldOptions = {
    pick: (target) => target.closest<HTMLElement>('[data-row]'),
    hold: (row) => (ui.menu = { pageId: row.dataset.row!, anchor: row, inTree: false }),
  };

  function sortIcon(p: Property | null) {
    const id = p ? p.id : TITLE;
    if (view.sort?.property !== id) return null;
    return view.sort.descending ? ArrowDownWideNarrow : ArrowUpNarrowWide;
  }
</script>

<div class="table" role="table" aria-label="{view.name} rows" aria-rowcount={rows.length + 1} style:--cols={template} use:hold={holding}>
  <div class="tr head" role="row">
    <div class="th" role="columnheader" data-column={TITLE}>
      <span class="th-label">Name</span>
      {#if sortIcon(null)}{@const Icon = sortIcon(null)}<Icon size={13} />{/if}
      <!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
      <div
        class="resize"
        role="separator"
        aria-orientation="vertical"
        aria-label="Resize Name column"
        aria-valuenow={widthOf(TITLE)}
        tabindex="0"
        onpointerdown={(e) => startResize(e, TITLE)}
        onkeydown={(e) => resizeKey(e, TITLE)}
      ></div>
    </div>
    {#each columns as column (column.id)}
      {@const Icon = sortIcon(column)}
      <div class="th" role="columnheader" data-column={column.id}>
        <button
          class="th-button"
          title="{typeLabel(column.type)} property. Click to edit."
          disabled={readonly}
          onclick={(e) => onEditProperty(column.id, e.currentTarget.parentElement ?? e.currentTarget)}
        >
          <span class="th-label">{column.name || 'Untitled'}</span>
          {#if Icon}<Icon size={13} />{/if}
        </button>
        <!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
        <div
          class="resize"
          role="separator"
          aria-orientation="vertical"
          aria-label="Resize {column.name} column"
          aria-valuenow={widthOf(column.id)}
          tabindex="0"
          onpointerdown={(e) => startResize(e, column.id)}
          onkeydown={(e) => resizeKey(e, column.id)}
        ></div>
      </div>
    {/each}
    {#if !readonly}
      <div class="th add" role="columnheader">
        <button
          class="add-prop"
          aria-label="Add a property"
          title="Add a property"
          onclick={(e) => newProperty(e.currentTarget)}><Plus size={15} /></button
        >
      </div>
    {/if}
  </div>

  {#each rows as row (row.id)}
    {@const page = ws.byId.get(row.id)}
    <!-- svelte-ignore a11y_interactive_supports_focus -->
    <div class="tr" role="row" data-row={row.id} oncontextmenu={(e) => rowMenu(e, row.id)}>
      <div class="td title-cell" role="cell">
        {#if editingTitle === row.id}
          <input
            class="title-input"
            aria-label="Row name"
            bind:this={titleInput}
            bind:value={titleDraft}
            onkeydown={(e) => titleKeydown(e, row.id)}
            onblur={commitTitle}
          />
        {:else}
          <PageIcon {page} size={14} />
          <button
            class="title-text"
            class:untitled={!page?.title.trim()}
            aria-label="{device.touch ? 'Open' : 'Rename'} {displayTitle(page)}"
            onclick={() => pickTitle(row.id)}
            ondblclick={() => ui.open(row.id)}>{displayTitle(page)}</button
          >
          {#if !device.touch}<button class="open-row" aria-label="Open {displayTitle(page)}" title="Open as a page" onclick={() => ui.open(row.id)}
            ><Maximize2 size={13} />Open</button
          >{/if}
        {/if}
      </div>
      {#each columns as column (column.id)}
        <div class="td" role="cell">
          <PropertyCell
            property={column}
            value={model.value(row, column.id)}
            createdAt={row.createdAt}
            editedAt={row.editedAt}
            {readonly}
            label="{column.name} of {displayTitle(page)}"
            onChange={(v) => model.setValue(row.id, column.id, v)}
            onCreateOption={(name) => addOption(model.doc, column.id, name)}
            onOpenUrl={(url) => ws.backend.openExternal(url)}
            onOpenPopover={(anchor) => (popover = { row, column, anchor })}
          />
        </div>
      {/each}
    </div>
  {/each}
</div>

{#if !readonly}
  <button class="new-row" onclick={newRow}><Plus size={15} />New row</button>
{/if}

{#if popover}
  {@const { row, column, anchor } = popover}
  <ValuePopover
    {anchor}
    property={model.property(column.id) ?? column}
    value={model.value(row, column.id)}
    label="{column.name} of {displayTitle(ws.byId.get(row.id))}"
    onChange={(v) => model.setValue(row.id, column.id, v)}
    onCreateOption={(name) => addOption(model.doc, column.id, name)}
    onClose={() => (popover = null)}
  />
{/if}

<style>
  .table {
    display: flex;
    flex-direction: column;
    width: max-content;
    min-width: 100%;
    border-top: 1px solid var(--line);
    font-size: var(--text-ui);
  }

  .tr {
    display: grid;
    grid-template-columns: var(--cols);
    min-height: 33px;
    border-bottom: 1px solid var(--line);
  }

  :global(.skips-offscreen) .tr:not(.head) {
    content-visibility: auto;
    contain-intrinsic-size: auto 33px;
  }

  .tr.head {
    position: sticky;
    top: 0;
    z-index: 2;
    background: var(--bg);
    color: var(--muted);
  }

  .th,
  .td {
    position: relative;
    display: flex;
    align-items: center;
    min-width: 0;
    border-right: 1px solid var(--line);
  }

  .tr > :first-child {
    position: sticky;
    left: 0;
    z-index: 1;
    background: var(--bg);
  }

  .tr.head > :first-child {
    z-index: 3;
  }

  :global([data-touch]) .tr {
    min-height: 45px;
  }

  :global([data-touch]) .tr:not(.head) {
    user-select: none;
    -webkit-touch-callout: none;
  }

  :global([data-phone]) .resize {
    display: none;
  }

  .th {
    gap: 4px;
    padding: 0 0 0 8px;
    font-size: var(--text-sm);
  }

  .th.add {
    padding: 0;
    border-right: 0;
  }

  .th-button {
    display: flex;
    flex: 1;
    align-items: center;
    gap: 4px;
    min-width: 0;
    height: 100%;
    margin-left: -8px;
    padding: 0 8px;
    border: 0;
    background: none;
    color: inherit;
    text-align: left;
  }

  .th-button:hover:not(:disabled) {
    background: var(--hover);
  }

  .th-label {
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
  }

  .resize {
    position: absolute;
    top: 0;
    right: -4px;
    bottom: 0;
    z-index: 1;
    width: 8px;
    cursor: col-resize;
    touch-action: none;
  }

  .resize:hover,
  .resize:focus-visible {
    background: linear-gradient(to right, transparent 3px, var(--accent) 3px, var(--accent) 5px, transparent 5px);
    outline: none;
  }

  .add-prop {
    display: grid;
    place-items: center;
    width: 100%;
    height: 100%;
    border: 0;
    background: none;
    color: var(--muted);
  }

  .add-prop:hover {
    background: var(--hover);
    color: var(--fg);
  }

  .td:last-child {
    border-right: 0;
  }

  .tr:hover .td {
    background: color-mix(in srgb, var(--hover) 45%, var(--bg));
  }

  .title-cell {
    gap: 4px;
    padding-left: 8px;
  }

  .title-text {
    flex: 1;
    min-width: 0;
    height: 100%;
    padding: 0 4px;
    overflow: hidden;
    border: 0;
    background: none;
    color: inherit;
    font-weight: 500;
    text-align: left;
    white-space: nowrap;
    text-overflow: ellipsis;
  }

  .title-text:focus-visible {
    outline-offset: -2px;
  }

  .title-text.untitled {
    color: var(--muted);
    font-weight: 400;
  }

  .open-row {
    display: inline-flex;
    flex: none;
    align-items: center;
    gap: 4px;
    height: 24px;
    margin-right: 6px;
    padding: 0 6px;
    border: 1px solid var(--line);
    border-radius: var(--radius-sm);
    background: var(--raised);
    color: var(--muted);
    font-size: var(--text-xs);
    opacity: 0;
  }

  .tr:hover .open-row,
  .title-cell:focus-within .open-row {
    opacity: 1;
  }

  .open-row:hover {
    color: var(--fg);
  }

  .title-input {
    width: 100%;
    height: 100%;
    margin-left: -8px;
    padding: 0 12px;
    border: 0;
    outline: 2px solid var(--accent);
    outline-offset: -2px;
    background: var(--bg);
    font-weight: 500;
  }

  .new-row {
    display: flex;
    align-items: center;
    gap: 6px;
    width: 100%;
    min-height: var(--touch-min);
    padding: 0 8px;
    border: 0;
    border-bottom: 1px solid var(--line);
    background: none;
    color: var(--muted);
    text-align: left;
  }

  .new-row:hover {
    background: var(--hover);
    color: var(--fg);
  }
</style>
