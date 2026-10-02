<script lang="ts">
  import {
    ChevronRight,
    CircleAlert,
    Cloud,
    CloudOff,
    Ellipsis,
    Eye,
    HardDrive,
    LoaderCircle,
    PanelLeftOpen,
    Settings,
    Users,
  } from '@lucide/svelte';
  import { distinctUsers, initials, inkOn } from '../sync/presence.svelte';
  import { describeSync } from '../sync/status';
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
  let ws = $derived(ui.workspace);
  let sync = $derived(describeSync(ws.syncStatus));
  let onPage = $derived(page ? distinctUsers(ws.peers.filter((p) => p.page === page.id)) : []);
  const MAX_FACES = 3;

  function onSyncClick() {
    const state = ws.syncStatus?.state;
    if (state === 'signed-out') ui.dialog = { kind: 'sign-in' };
    else if (ws.info.accountId) {
      void ui.folio?.reconnect(ws.info.accountId);
      ui.notify(sync.detail);
    }
  }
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
    {#if onPage.length}
      <div class="faces" role="group" aria-label="Also on this page">
        {#each onPage.slice(0, MAX_FACES) as peer (peer.user.id)}
          <span class="face" style:background={peer.user.color} style:color={inkOn(peer.user.color)} title="{peer.user.name} is on this page">{initials(peer.user.name)}</span>
        {/each}
        {#if onPage.length > MAX_FACES}
          <span class="face more" title={onPage.slice(MAX_FACES).map((p) => p.user.name).join(', ')}>+{onPage.length - MAX_FACES}</span>
        {/if}
      </div>
    {/if}
    {#if !ws.canEdit}
      <span class="status" title="You can read this workspace, but only its editors can change it."
        ><Eye size={15} /><span class="status-text">View only</span></span
      >
    {/if}
    {#if saveState === 'error'}
      <button class="status error" title="Changes are kept in this window. Click to try saving again." onclick={onRetrySave}>
        <CircleAlert size={15} /><span class="status-text">Couldn't save. Retry</span>
      </button>
    {:else if ws.shared}
      <button class="status sync {sync.tone}" title={sync.detail} aria-label="Sync: {sync.label}" onclick={onSyncClick}>
        {#if sync.tone === 'busy' || saveState === 'saving'}
          <LoaderCircle size={15} />
        {:else if sync.tone === 'off'}
          <CloudOff size={15} />
        {:else if sync.tone === 'bad'}
          <CircleAlert size={15} />
        {:else}
          <Cloud size={15} />
        {/if}
        <span class="status-text" role="status">{sync.label}</span>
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
    {#if ws.shared}
      <button class="share" aria-haspopup="dialog" title="Invite people and see who's in this workspace" onclick={() => (ui.dialog = { kind: 'share' })}>
        <Users size={15} /><span class="status-text">Share</span>
      </button>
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

  .faces {
    display: flex;
    align-items: center;
    padding-right: 4px;
  }

  .face {
    display: grid;
    place-items: center;
    width: 24px;
    height: 24px;
    margin-left: -6px;
    border: 2px solid var(--bg);
    border-radius: 50%;
    color: #fff;
    font-size: 9px;
    font-weight: 700;
  }

  .face:first-child {
    margin-left: 0;
  }

  .face.more {
    background: var(--hover);
    color: var(--muted);
  }

  .status.sync,
  .share {
    min-height: var(--touch-min);
    border: 0;
    border-radius: var(--radius-sm);
    background: none;
  }

  .status.sync:hover,
  .share:hover {
    background: var(--hover);
  }

  .status.sync.off :global(svg) {
    color: var(--muted);
  }

  .status.sync.bad {
    color: var(--tag-rose-fg);
  }

  .status.sync.bad :global(svg) {
    color: inherit;
  }

  .share {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 0 10px;
    color: var(--fg);
    font-size: var(--text-sm);
    font-weight: 500;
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
