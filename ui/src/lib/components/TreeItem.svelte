<script lang="ts">
  import { ChevronRight, Ellipsis, LayoutTemplate, Plus } from '@lucide/svelte';
  import { tick } from 'svelte';
  import { device } from '../touch/device.svelte';
  import { getAppUi } from '../ui.svelte';
  import { displayTitle } from '../workspace/workspace.svelte';
  import PageIcon from './PageIcon.svelte';
  import { zoneAt, type DropZone, type TreeRow } from './tree';

  interface Props {
    row: TreeRow;
    top: number;
    focusable: boolean;
    onFocusRow: () => void;
  }

  let { row, top, focusable, onFocusRow }: Props = $props();
  const ui = getAppUi();

  let page = $derived(row.node.page);
  let hasChildren = $derived(row.node.children.length > 0);
  let expanded = $derived(ui.expanded.has(page.id));
  let active = $derived(ui.shownPage === page.id);
  let renaming = $derived(ui.renamingId === page.id);
  let dropZone = $derived(ui.drag && ui.drag.overId === page.id && ui.drag.id !== page.id ? ui.drag.zone : null);
  let label = $derived(page.kind === 'template' ? `${displayTitle(page)} (template)` : displayTitle(page));
  let draft = $state('');
  let renameInput = $state<HTMLInputElement>();
  let rowEl: HTMLDivElement;
  let menuButton: HTMLButtonElement;

  $effect(() => {
    if (renaming) {
      draft = page.title;
      tick().then(() => renameInput?.select());
    }
  });

  function finishRename(save: boolean) {
    if (ui.renamingId !== page.id) return;
    if (save) ui.workspace.rename(page.id, draft.trim());
    ui.renamingId = null;
    rowEl?.focus();
  }

  function zoneFor(e: DragEvent): DropZone {
    const rect = (e.currentTarget as HTMLElement).getBoundingClientRect();
    return zoneAt((e.clientY - rect.top) / rect.height);
  }

  function onDragStart(e: DragEvent) {
    if (renaming || !e.dataTransfer) return;
    e.dataTransfer.effectAllowed = 'move';
    e.dataTransfer.setData('application/x-folio-page', page.id);
    ui.drag = { id: page.id, overId: null, zone: null };
  }

  function onDragOver(e: DragEvent) {
    if (!ui.drag || ui.drag.id === page.id) return;
    e.preventDefault();
    if (e.dataTransfer) e.dataTransfer.dropEffect = 'move';
    ui.drag.overId = page.id;
    ui.drag.zone = zoneFor(e);
  }

  function onDrop(e: DragEvent) {
    if (!ui.drag) return;
    e.preventDefault();
    ui.drop(ui.drag.id, page.id, zoneFor(e));
    ui.drag = null;
  }

  function openMenu(anchor: HTMLElement) {
    ui.menu = { pageId: page.id, anchor, inTree: true };
  }
</script>

<!-- svelte-ignore a11y_click_events_have_key_events -->
<div
  role="treeitem"
  id="tree-row-{page.id}"
  class="row"
  class:active
  class:drop-before={dropZone === 'before'}
  class:drop-inside={dropZone === 'inside'}
  class:drop-after={dropZone === 'after'}
  style:top="{top}px"
  style:padding-left="{(device.touch ? 0 : 4) + row.depth * 14}px"
  aria-label={label}
  aria-level={row.depth + 1}
  aria-posinset={row.posinset}
  aria-setsize={row.setsize}
  aria-expanded={hasChildren ? expanded : undefined}
  aria-selected={active}
  aria-current={active ? 'page' : undefined}
  tabindex={focusable ? 0 : -1}
  data-page-id={page.id}
  bind:this={rowEl}
  draggable={!renaming && ui.canEdit && !device.touch}
  onclick={(e) => !renaming && ui.open(page.id, { newTab: e.ctrlKey || e.metaKey })}
  onauxclick={(e) => e.button === 1 && ui.openBehind(page.id)}
  ondblclick={() => ui.canEdit && !device.touch && !renaming && (ui.renamingId = page.id)}
  onfocus={onFocusRow}
  ondragstart={onDragStart}
  ondragover={onDragOver}
  ondragleave={() => ui.drag?.overId === page.id && (ui.drag.overId = null)}
  ondrop={onDrop}
  ondragend={() => (ui.drag = null)}
  oncontextmenu={(e) => {
    e.preventDefault();
    openMenu(menuButton);
  }}
>
  {#if row.depth}<span class="guides" aria-hidden="true" style:width="{row.depth * 14}px"></span>{/if}
  <button
    class="twisty"
    class:hidden={!hasChildren}
    tabindex="-1"
    aria-hidden="true"
    onclick={(e) => {
      e.stopPropagation();
      ui.toggleExpanded(page.id);
    }}
    ondblclick={(e) => e.stopPropagation()}
  >
    <span class="chev" class:open={expanded}><ChevronRight size={14} /></span>
  </button>

  <span class="icon"><PageIcon {page} /></span>
  {#if renaming}
    <input
      class="rename"
      aria-label="Page name"
      bind:this={renameInput}
      bind:value={draft}
      onclick={(e) => e.stopPropagation()}
      ondblclick={(e) => e.stopPropagation()}
      onkeydown={(e) => {
        e.stopPropagation();
        if (e.key === 'Enter') finishRename(true);
        else if (e.key === 'Escape') finishRename(false);
      }}
      onblur={() => finishRename(true)}
    />
  {:else}
    <span class="title" class:untitled={!page.title.trim()}>{displayTitle(page)}</span>
    {#if page.kind === 'template'}<span class="badge" title="Template" aria-hidden="true"><LayoutTemplate size={13} /></span>{/if}
  {/if}

  <span class="actions">
    <button
      class="act"
      tabindex="-1"
      aria-label="Page options"
      title={device.touch ? undefined : 'Rename, move, delete… (Shift+F10)'}
      bind:this={menuButton}
      onclick={(e) => {
        e.stopPropagation();
        openMenu(e.currentTarget);
      }}
      ondblclick={(e) => e.stopPropagation()}><Ellipsis size={15} /></button
    >
    {#if ui.canEdit && !device.touch}<button
        class="act"
        tabindex="-1"
        aria-label={page.kind === 'database' ? 'Add a row' : 'Add a page inside'}
        title={page.kind === 'database' ? 'Add a row' : 'Add a page inside'}
        onclick={(e) => {
          e.stopPropagation();
          ui.newPage(page.id);
        }}
        ondblclick={(e) => e.stopPropagation()}><Plus size={15} /></button
      >{/if}
  </span>
</div>

<style>
  .badge {
    display: grid;
    flex: none;
    place-items: center;
    color: var(--muted);
  }

  .row {
    position: absolute;
    left: 0;
    right: 0;
    display: flex;
    align-items: center;
    gap: 6px;
    height: var(--row-height);
    padding-right: 4px;
    border-radius: var(--radius-item);
    outline-offset: -2px;
  }

  .row:hover {
    background: var(--hover);
  }

  .row.active {
    background: var(--active-bg);
    color: var(--active-fg);
    box-shadow: var(--row-shadow);
  }

  .row.active .icon :global(svg) {
    color: var(--accent);
  }

  .row.active .title {
    font-weight: 600;
  }

  .row.drop-inside {
    background: var(--accent-soft);
    box-shadow: inset 0 0 0 1px var(--accent);
  }

  .row.drop-before::before,
  .row.drop-after::after {
    content: '';
    position: absolute;
    left: 8px;
    right: 8px;
    height: 2px;
    border-radius: 1px;
    background: var(--accent);
    pointer-events: none;
  }

  .row.drop-before::before {
    top: -1px;
  }

  .row.drop-after::after {
    bottom: -1px;
  }

  .twisty {
    display: grid;
    place-items: center;
    flex: none;
    width: 20px;
    height: 24px;
    margin-right: -4px;
    padding: 0;
    border: 0;
    border-radius: var(--radius-sm);
    background: none;
    color: var(--muted);
  }

  .twisty:hover {
    background: var(--hover);
    color: var(--fg);
  }

  .twisty.hidden {
    visibility: hidden;
  }

  .chev {
    display: grid;
    transition: transform var(--dur-fast) var(--ease);
  }

  .chev.open {
    transform: rotate(90deg);
  }

  .icon {
    display: grid;
    flex: none;
    margin-left: 4px;
  }

  .guides {
    position: absolute;
    inset: 0 auto 0 14px;
    background: repeating-linear-gradient(to right, color-mix(in srgb, var(--muted) 28%, transparent) 0 1px, transparent 1px 14px);
    pointer-events: none;
    opacity: 0;
    transition: opacity var(--dur) var(--ease);
  }

  :global(.tree:hover) .guides,
  :global(.tree:focus-within) .guides {
    opacity: 1;
  }

  .title {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
  }

  .title.untitled {
    color: var(--muted);
  }

  .rename {
    flex: 1;
    min-width: 0;
    height: 26px;
    padding: 0 6px;
    border: 1px solid var(--accent);
    border-radius: var(--radius-sm);
    outline: none;
    background: var(--bg);
  }

  .actions {
    display: flex;
    flex: none;
    gap: 1px;
    margin-left: auto;
    opacity: 0;
  }

  @media (hover: hover) {
    .row:not(:hover, :focus, :focus-within) .actions {
      width: 0;
      overflow: hidden;
    }
  }

  .row:hover .actions,
  .row:focus-within .actions,
  .row:focus .actions {
    opacity: 1;
  }

  @media (hover: none) {
    .row .actions {
      opacity: 1;
    }
  }

  :global([data-touch]) .row {
    user-select: none;
    -webkit-touch-callout: none;
  }

  :global([data-touch]) .row:active {
    background: var(--hover);
  }

  :global([data-touch]) .twisty {
    width: 44px;
    height: 44px;
    margin: 0 -8px;
  }

  :global([data-touch]) .act {
    width: 44px;
    height: 44px;
  }

  .act {
    display: grid;
    place-items: center;
    width: 24px;
    height: 24px;
    padding: 0;
    border: 0;
    border-radius: var(--radius-sm);
    background: none;
    color: var(--muted);
  }

  .act:hover {
    background: var(--hover);
    color: var(--fg);
  }
</style>
