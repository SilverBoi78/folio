<script lang="ts">
  import {
    ArrowLeft,
    ChevronRight,
    CircleAlert,
    Cloud,
    CloudOff,
    Ellipsis,
    Eye,
    HardDrive,
    LoaderCircle,
    Users,
  } from '@lucide/svelte';
  import { distinctUsers, initials, inkOn } from '../sync/presence.svelte';
  import { describeSync } from '../sync/status';
  import type { SaveState } from '../sync/SyncedDoc';
  import { device } from '../touch/device.svelte';
  import { getAppUi } from '../ui.svelte';
  import { displayTitle } from '../workspace/workspace.svelte';
  import TabList from './TabList.svelte';

  interface Props {
    saveState: SaveState;
    onRetrySave: () => void;
  }

  let { saveState, onRetrySave }: Props = $props();
  const ui = getAppUi();
  let page = $derived(ui.shownPage ? ui.workspace.byId.get(ui.shownPage) : undefined);
  let trail = $derived(page ? ui.workspace.ancestors(page.id) : []);
  let ws = $derived(ui.workspace);
  let sync = $derived(describeSync(ws.syncStatus));
  let onPage = $derived(page ? distinctUsers(ws.peers.filter((p) => p.page === page.id)) : []);
  let tabsAnchor = $state<HTMLElement | null>(null);
  let quiet = $derived(device.phone && saveState !== 'error' && (!ws.shared || sync.tone === 'ok' || sync.tone === 'busy'));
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
  {#if device.phone && ui.tabs.canGo('back', ui.usable)}
    <button class="icon-btn" aria-label="Back" onclick={() => ui.travel('back')}><ArrowLeft size={20} /></button>
  {/if}
  <nav class="crumbs" aria-label="Location">
    {#if page}
      {#each trail as a (a.id)}
        <button class="crumb" onclick={() => ui.open(a.id)}>
          {#if a.icon}<span class="emo">{a.icon}</span>{/if}{displayTitle(a)}
        </button>
        <ChevronRight size={13} />
      {/each}
      <b aria-current="page" class:shown={ui.titleHidden}>{#if page.icon}<span class="emo">{page.icon}</span>{/if}{displayTitle(page)}</b>
    {:else if ui.searchQuery !== null}
      <b aria-current="page">Search</b>
    {:else if ui.tasksOpen}
      <b aria-current="page">Tasks</b>
    {:else}
      <b>Start</b>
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
    {:else if quiet}
      <span class="visually-hidden" role="status">{ws.shared ? sync.label : 'Saved on this device'}</span>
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
      <span class="status" role="status" title="Your notes are saved on this device.">
        {#if saveState === 'saving'}
          <LoaderCircle size={15} /><span class="status-text">Saving…</span>
        {:else}
          <HardDrive size={15} /><span class="status-text">Saved on this device</span>
        {/if}
      </span>
    {/if}
    {#if device.phone && ui.tabs.list.length > 1}
      <button
        class="icon-btn"
        aria-label="Open tabs ({ui.tabs.list.length})"
        aria-haspopup="dialog"
        onclick={(e) => (tabsAnchor = e.currentTarget)}><span class="tab-count">{ui.tabs.list.length}</span></button
      >
    {/if}
    {#if ws.shared && !device.phone}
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
  </div>
</header>

{#if tabsAnchor}
  <TabList anchor={tabsAnchor} onClose={() => (tabsAnchor = null)} />
{/if}

<style>
  .topbar {
    display: flex;
    flex: none;
    align-items: center;
    gap: 10px;
    height: var(--topbar-height);
    padding: 0 8px 0 14px;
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
    font-weight: 560;
    text-overflow: ellipsis;
    opacity: 0;
    transform: translateY(4px);
    transition:
      opacity var(--dur) var(--ease),
      transform var(--dur) var(--ease-out);
  }

  .crumbs b.shown {
    opacity: 1;
    transform: none;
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

  .status.sync.ok :global(svg) {
    color: var(--tag-green-fg);
  }

  .status :global(.lucide-loader-circle) {
    animation: turn 0.9s linear infinite;
  }

  @keyframes turn {
    to {
      transform: rotate(360deg);
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .status :global(.lucide-loader-circle) {
      animation: none;
    }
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
    padding: 0 12px;
    background: var(--accent-soft);
    color: var(--fg);
    font-size: var(--text-sm);
    font-weight: 600;
  }

  .share :global(svg) {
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

  .tab-count {
    display: grid;
    place-items: center;
    min-width: 21px;
    height: 21px;
    padding: 0 4px;
    border: 1.75px solid currentColor;
    border-radius: 6px;
    font-size: 11.5px;
    font-weight: 700;
    line-height: 1;
    font-variant-numeric: tabular-nums;
  }

  :global([data-phone]) .topbar {
    gap: 2px;
    height: auto;
    min-height: calc(var(--topbar-height) + env(safe-area-inset-top));
    padding: env(safe-area-inset-top) 4px 0;
  }

  :global([data-phone]) .crumbs {
    padding-left: 12px;
  }

  :global([data-phone]) .icon-btn + .crumbs {
    padding-left: 0;
  }

  :global([data-phone]) .right {
    gap: 0;
  }

  :global([data-phone]) .status {
    justify-content: center;
    min-width: var(--touch-min);
    padding: 0;
  }

  :global([data-phone]) .status-text {
    display: none;
  }

  @media (max-width: 760px) {
    .status-text,
    .crumb,
    .crumbs > :global(svg) {
      display: none;
    }
  }
</style>
