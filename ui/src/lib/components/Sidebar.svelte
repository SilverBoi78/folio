<script lang="ts">
  import { HardDrive, PanelLeftClose, Plus, Settings, Trash } from '@lucide/svelte';
  import { getAppUi } from '../ui.svelte';
  import TreeItem from './TreeItem.svelte';

  interface Props {
    /** Narrow windows show the sidebar as an overlay drawer. */
    drawer: boolean;
    trashOpen: boolean;
    settingsOpen: boolean;
    onHide: () => void;
    onOpenTrash: (anchor: HTMLElement) => void;
    onOpenSettings: () => void;
  }

  let { drawer, trashOpen, settingsOpen, onHide, onOpenTrash, onOpenSettings }: Props = $props();
  const ui = getAppUi();
  let ws = $derived(ui.workspace);
  let rootDrop = $state(false);
</script>

<aside class="sidebar" class:drawer aria-label="Sidebar">
  <div class="workspace-row">
    <div class="workspace">
      <span class="badge" aria-hidden="true">{ws.info.name.slice(0, 1).toUpperCase()}</span>
      <span class="workspace-text">
        <b>{ws.info.name}</b>
        <small><HardDrive size={13} />On this device</small>
      </span>
    </div>
    <button class="icon-btn" aria-label="Hide sidebar" title="Hide sidebar (Ctrl+\)" onclick={onHide}>
      <PanelLeftClose size={16} />
    </button>
  </div>

  <div class="section">
    <span>Pages</span>
    <button class="section-btn" aria-label="New page" title="New page (Ctrl+N)" onclick={() => ui.newPage()}
      ><Plus size={15} /></button
    >
  </div>

  <nav class="pages" aria-label="Pages">
    {#if ws.tree.length}
      <ul role="tree" aria-label="Pages">
        {#each ws.tree as node (node.page.id)}
          <TreeItem {node} depth={0} />
        {/each}
      </ul>
    {/if}

    <!-- Also the drop target for moving a page to the top level. -->
    <button
      class="item new-page"
      class:drop={rootDrop}
      onclick={() => ui.newPage()}
      ondragover={(e) => {
        if (!ui.drag) return;
        e.preventDefault();
        rootDrop = true;
      }}
      ondragleave={() => (rootDrop = false)}
      ondrop={(e) => {
        e.preventDefault();
        rootDrop = false;
        if (ui.drag) ui.drop(ui.drag.id, null, 'after');
        ui.drag = null;
      }}
    >
      <Plus size={16} />{ws.tree.length ? 'New page' : 'Create your first page'}
    </button>
  </nav>

  <div class="footer">
    <button
      class="item"
      aria-haspopup="dialog"
      aria-expanded={trashOpen}
      onclick={(e) => onOpenTrash(e.currentTarget)}
    >
      <Trash size={16} />Trash
      {#if ws.trash.length}<span class="count">{ws.trash.length}</span>{/if}
    </button>
    <button class="item" aria-haspopup="dialog" aria-expanded={settingsOpen} onclick={onOpenSettings}>
      <Settings size={16} />Settings
    </button>
  </div>
</aside>

<style>
  .sidebar {
    display: flex;
    flex-direction: column;
    gap: 1px;
    min-width: 0;
    min-height: 0;
    padding: 10px 8px;
    background: var(--side);
    border-right: 1px solid var(--line);
    font-size: var(--side-size);
  }

  .sidebar.drawer {
    position: fixed;
    inset: 0 auto 0 0;
    z-index: 20;
    width: min(300px, 85vw);
    box-shadow: var(--shadow);
    animation: slide-in var(--dur) var(--ease);
  }

  @keyframes slide-in {
    from {
      transform: translateX(-100%);
    }
  }

  .workspace-row {
    display: flex;
    align-items: center;
    gap: 4px;
    margin-bottom: 6px;
  }

  .workspace {
    display: flex;
    flex: 1;
    align-items: center;
    gap: 10px;
    min-width: 0;
    padding: 6px 8px;
  }

  .badge {
    display: grid;
    place-items: center;
    flex: none;
    width: 28px;
    height: 28px;
    border-radius: var(--radius-sm);
    background: var(--accent);
    color: var(--accent-fg);
    font-weight: 700;
    font-size: 14px;
  }

  .workspace-text {
    display: flex;
    flex-direction: column;
    min-width: 0;
    line-height: 1.25;
  }

  .workspace-text b {
    font-weight: 600;
  }

  .workspace-text small {
    display: flex;
    align-items: center;
    gap: 4px;
    color: var(--muted);
    font-size: var(--text-sm);
    white-space: nowrap;
  }

  .section {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 10px 4px 4px 8px;
    color: var(--muted);
    font-size: var(--text-sm);
    font-weight: 600;
    letter-spacing: 0.02em;
  }

  .section-btn {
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

  .section-btn:hover {
    background: var(--hover);
    color: var(--fg);
  }

  .pages {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
  }

  ul {
    margin: 0;
    padding: 0;
  }

  .footer {
    display: flex;
    flex-direction: column;
    gap: 1px;
    padding-top: 10px;
  }

  .item {
    display: flex;
    align-items: center;
    gap: 8px;
    width: 100%;
    min-height: var(--touch-min);
    padding: 5px 8px;
    border: 0;
    border-radius: var(--radius-item);
    background: none;
    text-align: left;
  }

  .item :global(svg) {
    color: var(--muted);
  }

  .item:hover,
  .item[aria-expanded='true'] {
    background: var(--hover);
  }

  .new-page {
    color: var(--muted);
  }

  .new-page.drop {
    box-shadow: inset 0 2px 0 var(--accent);
  }

  .count {
    margin-left: auto;
    color: var(--muted);
    font-size: var(--text-sm);
    font-variant-numeric: tabular-nums;
  }
</style>
