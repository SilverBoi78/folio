<script lang="ts">
  import { Plus } from '@lucide/svelte';
  import PageIcon from '../components/PageIcon.svelte';
  import { tick } from 'svelte';
  import { device } from '../touch/device.svelte';
  import { hold, type HoldOptions } from '../touch/hold';
  import { getAppUi } from '../ui.svelte';
  import { displayTitle } from '../workspace/workspace.svelte';
  import type { DatabaseModel } from './model.svelte';
  import type { DbRow } from './query';
  import { addProperty, updateView, type View } from './schema';
  import { formatDate, formatNumber, selected, textValue } from './values';

  interface Props {
    model: DatabaseModel;
    view: View;
    rows: DbRow[];
    readonly: boolean;
  }

  let { model, view, rows, readonly }: Props = $props();
  const ui = getAppUi();
  const ws = ui.workspace;

  type Column = { id: string | null; name: string; color: string };

  let selects = $derived(model.properties.filter((p) => p.type === 'select'));
  let group = $derived(selects.find((p) => p.id === view.groupBy) ?? null);
  let shown = $derived(
    model.properties.filter(
      (p) => p.id !== group?.id && !view.hidden.includes(p.id) && p.type !== 'created' && p.type !== 'edited',
    ),
  );
  let columns = $derived<Column[]>(
    group
      ? [
          { id: null, name: `No ${group.name || 'value'}`, color: 'none' },
          ...group.options.map((o) => ({ id: o.id, name: o.name || 'Unnamed', color: o.color })),
        ]
      : [],
  );
  let cardsBy = $derived.by(() => {
    const map = new Map<string | null, DbRow[]>(columns.map((c) => [c.id, []]));
    for (const row of rows) {
      const value = group ? model.value(row, group.id) : null;
      const key = typeof value === 'string' && map.has(value) ? value : null;
      map.get(key)?.push(row);
    }
    return map;
  });

  let drag = $state<{ id: string; column: string | null; before: string | null } | null>(null);

  function setGroup(id: string) {
    updateView(model.doc, view.id, { groupBy: id || null });
  }

  function addStatus() {
    const id = addProperty(model.doc, 'select', 'Status', ['Not started', 'In progress', 'Done']);
    updateView(model.doc, view.id, { groupBy: id });
  }

  async function moveCard(rowId: string, column: string | null, before: string | null) {
    if (!group) return;
    const row = rows.find((r) => r.id === rowId);
    if (!row) return;
    const reorder = !view.sort;
    if (reorder) {
      const cards = (cardsBy.get(column) ?? []).filter((r) => r.id !== rowId);
      let index: number | null = null;
      if (before === rowId) index = null;
      else if (before) index = model.rowIndexBefore(before, rowId);
      else if (cards.length) index = model.rowIndexBefore(cards[cards.length - 1].id, rowId) + 1;
      if (index !== null) ws.move(rowId, model.id, index);
    }
    const current = model.value(row, group.id);
    const currentColumn = typeof current === 'string' && columns.some((c) => c.id === current) ? current : null;
    if (currentColumn !== column) await model.setValue(rowId, group.id, column);
    else if (reorder) {
      await ws.meta.flush();
      await model.refresh();
    }
  }

  function overCard(e: DragEvent, column: string | null, row: DbRow) {
    if (!drag || readonly) return;
    e.preventDefault();
    e.stopPropagation();
    if (e.dataTransfer) e.dataTransfer.dropEffect = 'move';
    const rect = (e.currentTarget as HTMLElement).getBoundingClientRect();
    const cards = cardsBy.get(column) ?? [];
    const after = e.clientY > rect.top + rect.height / 2;
    const next = after ? (cards[cards.indexOf(row) + 1]?.id ?? null) : row.id;
    drag = { ...drag, column, before: next };
  }

  function overColumn(e: DragEvent, column: string | null) {
    if (!drag || readonly) return;
    e.preventDefault();
    if (e.dataTransfer) e.dataTransfer.dropEffect = 'move';
    if (drag.column !== column || e.target === e.currentTarget) drag = { ...drag, column, before: null };
  }

  let boardEl = $state<HTMLElement>();
  const holding: HoldOptions = {
    pick: (target) => target.closest<HTMLElement>('[data-card]'),
    hold: (card) => (ui.menu = { pageId: card.dataset.card!, anchor: card, inTree: false }),
    drag: {
      start: (card) => {
        if (readonly) return false;
        drag = { id: card.dataset.card!, column: columnOf(card), before: null };
        return true;
      },
      move: (x, y) => {
        const section = [...(boardEl?.children ?? [])].find((el) => x < el.getBoundingClientRect().right) as HTMLElement | undefined;
        if (!drag || !section) return;
        const column = columnOf(section);
        const cards = [...section.querySelectorAll<HTMLElement>('[data-card]')];
        const below = cards.find((card) => {
          const rect = card.getBoundingClientRect();
          return y < rect.top + rect.height / 2;
        });
        drag = { ...drag, column, before: below?.dataset.card ?? null };
      },
      drop: () => void finish(),
      cancel: () => (drag = null),
      scroller: () => boardEl?.closest<HTMLElement>('.db-scroll'),
    },
  };

  function columnOf(el: HTMLElement): string | null {
    return el.closest<HTMLElement>('[data-column]')?.dataset.column || null;
  }

  async function finish() {
    const target = drag;
    drag = null;
    if (target) await moveCard(target.id, target.column, target.before);
  }

  async function drop(e: DragEvent) {
    e.preventDefault();
    await finish();
  }

  async function onCardKeydown(e: KeyboardEvent, row: DbRow, column: string | null) {
    if (e.key === 'Enter') {
      ui.open(row.id);
      return;
    }
    if (!e.altKey || !e.shiftKey || readonly) return;
    const ci = columns.findIndex((c) => c.id === column);
    const cards = cardsBy.get(column) ?? [];
    const at = cards.indexOf(row);
    if (e.key === 'ArrowLeft' || e.key === 'ArrowRight') {
      const next = columns[ci + (e.key === 'ArrowLeft' ? -1 : 1)];
      if (!next) return;
      e.preventDefault();
      await moveCard(row.id, next.id, null);
    } else if ((e.key === 'ArrowUp' || e.key === 'ArrowDown') && !view.sort) {
      e.preventDefault();
      if (e.key === 'ArrowUp' && at > 0) await moveCard(row.id, column, cards[at - 1].id);
      else if (e.key === 'ArrowDown' && at < cards.length - 1) await moveCard(row.id, column, cards[at + 2]?.id ?? null);
      else return;
    } else {
      return;
    }
    await tick();
    document.querySelector<HTMLElement>(`[data-db="${model.id}"] [data-card="${row.id}"]`)?.focus();
  }

  async function newCard(column: string | null) {
    if (!group) return;
    const id = await model.addRow({ ...model.defaultsFor(view.filters), [group.id]: column });
    ui.open(id);
    ui.focusTitleFor = id;
  }
</script>

{#if !group}
  <div class="no-group">
    {#if selects.length}
      <label>
        Group cards by
        <select value="" onchange={(e) => setGroup(e.currentTarget.value)} disabled={readonly}>
          <option value="" disabled>Choose a property</option>
          {#each selects as p (p.id)}
            <option value={p.id}>{p.name || 'Untitled property'}</option>
          {/each}
        </select>
      </label>
    {:else}
      <p>A board sorts cards into columns using a Select property.</p>
      <button class="primary" disabled={readonly} onclick={addStatus}><Plus size={15} />Add a Status property</button>
    {/if}
  </div>
{:else}
  <div class="board" role="list" aria-label="{view.name} columns" bind:this={boardEl} use:hold={holding}>
    {#each columns as column (column.id ?? '')}
      {@const cards = cardsBy.get(column.id) ?? []}
      <section
        class="column"
        class:drop={drag?.column === column.id}
        role="listitem"
        aria-label={column.name}
        data-column={column.id ?? ''}
        ondragover={(e) => overColumn(e, column.id)}
        ondrop={drop}
      >
        <header>
          {#if column.id}
            <span class="opt" data-color={column.color}><span>{column.name}</span></span>
          {:else}
            <span class="none">{column.name}</span>
          {/if}
          <span class="count">{cards.length}</span>
        </header>
        <ul class="cards">
          {#each cards as row (row.id)}
            {@const page = ws.byId.get(row.id)}
            <li class="card-slot">
              <div
              class="card"
              class:dragging={drag?.id === row.id}
              class:drop-before={drag && drag.before === row.id && drag.before !== drag.id && drag.column === column.id}
              data-card={row.id}
              draggable={!readonly && !device.touch}
              role="button"
              tabindex="0"
              aria-label={displayTitle(page)}
              aria-keyshortcuts="Alt+Shift+ArrowLeft Alt+Shift+ArrowRight Alt+Shift+ArrowUp Alt+Shift+ArrowDown"
              ondragstart={(e) => {
                if (!e.dataTransfer) return;
                e.dataTransfer.effectAllowed = 'move';
                e.dataTransfer.setData('application/x-folio-row', row.id);
                drag = { id: row.id, column: column.id, before: null };
              }}
              ondragover={(e) => overCard(e, column.id, row)}
              ondragend={() => (drag = null)}
              onclick={() => ui.open(row.id)}
              onkeydown={(e) => onCardKeydown(e, row, column.id)}
              oncontextmenu={(e) => {
                e.preventDefault();
                ui.menu = { pageId: row.id, anchor: e.currentTarget, inTree: false };
              }}
            >
              <span class="card-title" class:untitled={!page?.title.trim()}>
                <PageIcon {page} size={14} />
                {displayTitle(page)}
              </span>
              {#each shown as p (p.id)}
                {@const value = model.value(row, p.id)}
                {#if p.type === 'select' || p.type === 'multiSelect'}
                  {@const chips = selected(p, value)}
                  {#if chips.length}
                    <span class="opts">
                      {#each chips as o (o.id)}<span class="opt" data-color={o.color}><span>{o.name}</span></span>{/each}
                    </span>
                  {/if}
                {:else if p.type === 'checkbox'}
                  {#if value === true}<span class="meta">✓ {p.name}</span>{/if}
                {:else if p.type === 'date' && value}
                  <span class="meta">{formatDate(value)}</span>
                {:else if p.type === 'number' && typeof value === 'number'}
                  <span class="meta">{p.name}: {formatNumber(value)}</span>
                {:else if (p.type === 'text' || p.type === 'url') && textValue(value)}
                  <span class="meta clamp">{textValue(value)}</span>
                {/if}
              {/each}
              </div>
            </li>
          {/each}
          {#if drag && drag.column === column.id && drag.before === null}
            <li class="end-marker" aria-hidden="true"></li>
          {/if}
        </ul>
        {#if !readonly}
          <button class="new-card" onclick={() => newCard(column.id)}><Plus size={14} />New</button>
        {/if}
      </section>
    {/each}
  </div>
{/if}

<style>
  .board {
    display: flex;
    align-items: flex-start;
    gap: 12px;
    width: max-content;
    min-width: 100%;
    padding: 8px 0 16px;
  }

  .column {
    display: flex;
    flex: none;
    flex-direction: column;
    gap: 6px;
    width: 260px;
    padding: 6px;
    border-radius: var(--radius);
    background: color-mix(in srgb, var(--hover) 55%, transparent);
  }

  .column.drop {
    box-shadow: inset 0 0 0 1px var(--accent);
  }

  header {
    display: flex;
    align-items: center;
    gap: 8px;
    min-height: 28px;
    padding: 0 4px;
  }

  :global([data-phone]) .column {
    width: min(280px, 78vw);
  }

  :global([data-touch]) .card {
    min-height: 44px;
    justify-content: center;
    user-select: none;
    -webkit-touch-callout: none;
  }

  .none {
    color: var(--muted);
    font-size: var(--text-sm);
  }

  .count {
    color: var(--muted);
    font-size: var(--text-sm);
    font-variant-numeric: tabular-nums;
  }

  .cards {
    display: flex;
    flex-direction: column;
    gap: 6px;
    min-height: 8px;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .card-slot {
    display: contents;
  }

  .card {
    position: relative;
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding: 8px 10px;
    border: 1px solid var(--card-line);
    border-radius: var(--radius);
    background: var(--raised);
    box-shadow: var(--card-shadow);
    cursor: default;
  }

  .card:hover {
    border-color: color-mix(in srgb, var(--muted) 45%, var(--card-line));
  }

  .card.dragging {
    opacity: 0.45;
  }

  .card.drop-before::before,
  .end-marker {
    content: '';
    display: block;
    height: 2px;
    border-radius: 1px;
    background: var(--accent);
  }

  .card.drop-before::before {
    position: absolute;
    top: -5px;
    right: 4px;
    left: 4px;
  }

  .card-title {
    display: flex;
    align-items: center;
    gap: 6px;
    font-weight: 500;
    overflow-wrap: anywhere;
  }

  .card-title.untitled {
    color: var(--muted);
  }

  .meta {
    color: var(--muted);
    font-size: var(--text-sm);
  }

  .clamp {
    display: -webkit-box;
    overflow: hidden;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    -webkit-box-orient: vertical;
  }

  .new-card {
    display: flex;
    align-items: center;
    gap: 6px;
    min-height: var(--touch-min);
    padding: 0 6px;
    border: 0;
    border-radius: var(--radius-sm);
    background: none;
    color: var(--muted);
    text-align: left;
  }

  .new-card:hover {
    background: var(--hover);
    color: var(--fg);
  }

  .no-group {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 10px;
    padding: 24px 4px;
    color: var(--muted);
  }

  .no-group p {
    margin: 0;
  }

  .no-group label {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .no-group select {
    min-height: 30px;
    border: 1px solid var(--line);
    border-radius: var(--radius-sm);
    background: var(--bg);
  }

  .primary {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    min-height: var(--touch-min);
    padding: 0 12px;
    border: 0;
    border-radius: var(--radius-sm);
    background: var(--accent);
    color: var(--accent-fg);
    font-weight: 600;
  }
</style>
