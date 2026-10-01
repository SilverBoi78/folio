<script lang="ts">
  import { ChevronRight, CircleAlert, Ellipsis, HardDrive, LoaderCircle, PanelLeftOpen, Settings } from '@lucide/svelte';
  import type { SaveState } from '../sync/SyncedDoc';
  import { getAppUi } from '../ui.svelte';
  import { displayTitle } from '../workspace/workspace.svelte';

  interface Props {
    sidebarVisible: boolean;
    settingsOpen: boolean;
    saveState: SaveState;
    onShowSidebar: () => void;
    onOpenSettings: () => void;
    onRetrySave: () => void;
  }

  let { sidebarVisible, settingsOpen, saveState, onShowSidebar, onOpenSettings, onRetrySave }: Props = $props();
  const ui = getAppUi();
  let page = $derived(ui.searchQuery === null && !ui.tasksOpen && ui.currentId ? ui.workspace.byId.get(ui.currentId) : undefined);
  let trail = $derived(page ? ui.workspace.ancestors(page.id) : []);
</script>

<header class="topbar">
  {#if !sidebarVisible}
    <button class="icon-btn" aria-label="Show sidebar" title="Show sidebar (Ctrl+\)" onclick={onShowSidebar}>
      <PanelLeftOpen size={16} />
    </button>
  {/if}
  <nav class="crumbs" aria-label="Location">
    {#if page}
      {#each trail as a (a.id)}
        <button class="crumb" onclick={() => ui.open(a.id)}>
          {#if a.icon}<span class="emo">{a.icon}</span>{/if}{displayTitle(a)}
        </button>
        <ChevronRight size={13} />
      {/each}
      <b aria-current="page">{#if page.icon}<span class="emo">{page.icon}</span>{/if}{displayTitle(page)}</b>
    {:else if ui.searchQuery !== null}
      <b aria-current="page">Search</b>
    {:else if ui.tasksOpen}
      <b aria-current="page">Tasks</b>
    {:else}
      <b>{ui.workspace.info.name}</b>
    {/if}
  </nav>

  <div class="right">
    {#if saveState === 'error'}
      <button class="status error" title="Changes are kept in this window. Click to try saving again." onclick={onRetrySave}>
        <CircleAlert size={15} /><span class="status-text">Couldn't save. Retry</span>
      </button>
    {:else}
      <span class="status" role="status" title="Your notes are saved on this computer.">
        {#if saveState === 'saving'}
          <LoaderCircle size={15} /><span class="status-text">Saving…</span>
        {:else}
          <HardDrive size={15} /><span class="status-text">Saved on this device</span>
        {/if}
      </span>
    {/if}
    {#if page}
      <button
        class="icon-btn"
        aria-label="Page options"
        aria-haspopup="menu"
        title="Page options"
        onclick={(e) => (ui.menu = { pageId: page.id, anchor: e.currentTarget, inTree: false })}
      >
        <Ellipsis size={16} />
      </button>
    {/if}
    <button
      class="icon-btn"
      aria-label="Settings"
      aria-haspopup="dialog"
      aria-expanded={settingsOpen}
      title="Settings"
      onclick={onOpenSettings}
    >
      <Settings size={16} />
    </button>
  </div>
</header>

<style>
  .topbar {
    display: flex;
    flex: none;
    align-items: center;
    gap: 10px;
    height: var(--topbar-height);
    padding: 0 8px 0 12px;
    border-bottom: 1px solid var(--topbar-line);
    font-size: var(--text-ui);
  }

  .crumbs {
    display: flex;
    align-items: center;
    gap: 4px;
    min-width: 0;
    padding-left: 4px;
    color: var(--muted);
    white-space: nowrap;
  }

  .crumbs :global(svg) {
    flex: none;
    color: var(--faint);
  }

  .crumb {
    min-width: 0;
    max-width: 180px;
    overflow: hidden;
    padding: 3px 6px;
    border: 0;
    border-radius: var(--radius-sm);
    background: none;
    color: var(--muted);
    text-overflow: ellipsis;
  }

  .crumb:hover {
    background: var(--hover);
    color: var(--fg);
  }

  .crumbs b {
    overflow: hidden;
    padding-left: 4px;
    color: var(--fg);
    font-weight: 500;
    text-overflow: ellipsis;
  }

  .emo {
    margin-right: 6px;
    font-family: 'Noto Color Emoji', 'Segoe UI Emoji', 'Apple Color Emoji', sans-serif;
  }

  .right {
    display: flex;
    flex: none;
    align-items: center;
    gap: 6px;
    margin-left: auto;
  }

  .status {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 0 8px;
    color: var(--muted);
    font-size: var(--text-sm);
  }

  .status :global(svg) {
    color: var(--accent);
  }

  .status.error {
    min-height: var(--touch-min);
    border: 0;
    border-radius: var(--radius-sm);
    background: var(--tag-rose-bg);
    color: var(--tag-rose-fg);
  }

  .status.error :global(svg) {
    color: inherit;
  }

  @media (max-width: 760px) {
    .status-text,
    .crumb,
    .crumbs > :global(svg) {
      display: none;
    }
  }
</style>
