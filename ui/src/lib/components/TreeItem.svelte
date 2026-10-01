<script lang="ts">
  import { ChevronRight, Database, Ellipsis, FileText, LayoutTemplate, Plus } from '@lucide/svelte';
  import { tick } from 'svelte';
  import { getAppUi } from '../ui.svelte';
  import type { TreeNode } from '../workspace/pages';
  import { displayTitle } from '../workspace/workspace.svelte';
  import type { DropZone } from './tree';
  import TreeItem from './TreeItem.svelte';

  interface Props {
    node: TreeNode;
    depth: number;
  }

  let { node, depth }: Props = $props();
  const ui = getAppUi();

  let page = $derived(node.page);
  let hasChildren = $derived(node.children.length > 0);
  let expanded = $derived(ui.expanded.has(page.id));
  let active = $derived(ui.currentId === page.id);
  let renaming = $derived(ui.renamingId === page.id);
  let dropZone = $derived(ui.drag && ui.drag.overId === page.id && ui.drag.id !== page.id ? ui.drag.zone : null);
  let draft = $state('');
  let renameInput = $state<HTMLInputElement>();
  let menuButton: HTMLButtonElement;

  $effect(() => {
    if (renaming) {
      draft = page.title;
      tick().then(() => renameInput?.select());
    }
  });

  function finishRename(save: boolean) {
    if (save) ui.workspace.rename(page.id, draft.trim());
    ui.renamingId = null;
  }

  function zoneFor(e: DragEvent): DropZone {
    const rect = (e.currentTarget as HTMLElement).getBoundingClientRect();
    const y = (e.clientY - rect.top) / rect.height;
    return y < 0.28 ? 'before' : y > 0.72 ? 'after' : 'inside';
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

  function onKeydown(e: KeyboardEvent) {
    if (e.key === 'F2') {
      e.preventDefault();
      ui.renamingId = page.id;
    } else if (e.altKey && e.shiftKey && (e.key === 'ArrowUp' || e.key === 'ArrowDown')) {
      e.preventDefault();
      ui.run(e.key === 'ArrowUp' ? 'up' : 'down', page.id);
    } else if (e.key === 'ArrowRight' && hasChildren && !expanded) {
      ui.toggleExpanded(page.id);
    } else if (e.key === 'ArrowLeft' && expanded) {
      ui.toggleExpanded(page.id);
    }
  }

  function openMenu(anchor: HTMLElement) {
    ui.menu = { pageId: page.id, anchor, inTree: true };
  }
</script>

<li role="treeitem" aria-selected={active} aria-expanded={hasChildren ? expanded : undefined} aria-level={depth + 1}>
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div
    class="row"
    class:active
    class:drop-before={dropZone === 'before'}
    class:drop-inside={dropZone === 'inside'}
    class:drop-after={dropZone === 'after'}
    style:padding-left="{4 + depth * 14}px"
    draggable={!renaming}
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
    <button
      class="twisty"
      class:hidden={!hasChildren}
      tabindex="-1"
      aria-label={expanded ? 'Collapse' : 'Expand'}
      onclick={() => ui.toggleExpanded(page.id)}
    >
      <span class="chev" class:open={expanded}><ChevronRight size={14} /></span>
    </button>

    {#if renaming}
      <span class="icon" aria-hidden="true">{#if page.icon}{page.icon}{:else if page.kind === 'database'}<Database size={15} />{:else if page.kind === 'template'}<LayoutTemplate size={15} />{:else}<FileText size={15} />{/if}</span>
      <input
        class="rename"
        aria-label="Page name"
        bind:this={renameInput}
        bind:value={draft}
        onkeydown={(e) => {
          if (e.key === 'Enter') finishRename(true);
          else if (e.key === 'Escape') finishRename(false);
        }}
        onblur={() => finishRename(true)}
      />
    {:else}
      <button
        class="open"
        aria-current={active ? 'page' : undefined}
        onclick={() => ui.open(page.id)}
        ondblclick={() => (ui.renamingId = page.id)}
        onkeydown={onKeydown}
      >
        <span class="icon" aria-hidden="true">{#if page.icon}{page.icon}{:else if page.kind === 'database'}<Database size={15} />{:else if page.kind === 'template'}<LayoutTemplate size={15} />{:else}<FileText size={15} />{/if}</span>
        <span class="title" class:untitled={!page.title.trim()}>{displayTitle(page)}</span>
        {#if page.kind === 'template'}<span class="badge" title="Template"><LayoutTemplate size={13} /></span
          ><span class="visually-hidden">(template)</span>{/if}
      </button>
    {/if}

    <span class="actions">
      <button
        class="act"
        aria-label="Page options"
        title="Rename, move, delete…"
        bind:this={menuButton}
        onclick={(e) => openMenu(e.currentTarget)}><Ellipsis size={15} /></button
      >
      <button
        class="act"
        aria-label={page.kind === 'database' ? 'Add a row' : 'Add a page inside'}
        title={page.kind === 'database' ? 'Add a row' : 'Add a page inside'}
        onclick={() => ui.newPage(page.id)}><Plus size={15} /></button
      >
    </span>
  </div>

  {#if hasChildren && expanded}
    <ul role="group">
      {#each node.children as child (child.page.id)}
        <TreeItem node={child} depth={depth + 1} />
      {/each}
    </ul>
  {/if}
</li>

<style>
  .badge {
    display: grid;
    flex: none;
    place-items: center;
    color: var(--faint);
  }

  li {
    list-style: none;
  }

  ul {
    margin: 0;
    padding: 0;
  }

  .row {
    position: relative;
    display: flex;
    align-items: center;
    gap: 2px;
    min-height: var(--touch-min);
    padding-right: 4px;
    border-radius: var(--radius-item);
  }

  .row:hover {
    background: var(--hover);
  }

  .row.active {
    background: var(--active-bg);
    color: var(--active-fg);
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
    padding: 0;
    border: 0;
    border-radius: var(--radius-sm);
    background: none;
    color: var(--faint);
  }

  .twisty:hover {
    background: var(--hover);
    color: var(--muted);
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

  .open {
    display: flex;
    flex: 1;
    align-items: center;
    gap: 8px;
    min-width: 0;
    min-height: 28px;
    padding: 0 4px;
    border: 0;
    border-radius: var(--radius-sm);
    background: none;
    color: inherit;
    text-align: left;
  }

  .icon {
    display: grid;
    place-items: center;
    flex: none;
    width: 18px;
    color: var(--muted);
    font-family: 'Noto Color Emoji', 'Segoe UI Emoji', 'Apple Color Emoji', sans-serif;
    font-size: 15px;
  }

  .title {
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
    margin-left: 4px;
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
    opacity: 0;
  }

  .row:hover .actions,
  .row:focus-within .actions,
  .row.active .actions {
    opacity: 1;
  }

  @media (hover: none) {
    .actions {
      opacity: 1;
    }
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
