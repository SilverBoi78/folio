<script lang="ts">
  import {
    CalendarDays,
    ChevronDown,
    ChevronRight,
    Cloud,
    CloudOff,
    Eye,
    Hash,
    HardDrive,
    ListChecks,
    PanelLeftClose,
    Plus,
    Search,
    Settings,
    Trash,
    Users,
    X,
  } from '@lucide/svelte';
  import { today } from '../dates';
  import { initials, inkOn } from '../sync/presence.svelte';
  import { describeSync } from '../sync/status';
  import { device } from '../touch/device.svelte';
  import { swipe } from '../touch/swipe';
  import { getAppUi } from '../ui.svelte';
  import { displayTitle } from '../workspace/workspace.svelte';
  import Keys from './Keys.svelte';
  import NewMenu from './NewMenu.svelte';
  import PageIcon from './PageIcon.svelte';
  import PageTree from './PageTree.svelte';
  import WorkspaceMenu from './WorkspaceMenu.svelte';

  const TAGS_OPEN_KEY = 'folio.tagsOpen';

  interface Props {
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
  let tagsOpen = $state(readTagsOpen());
  let newAnchor = $state<HTMLElement | null>(null);
  let scrollEl = $state<HTMLElement>();
  let switcherAnchor = $state<HTMLElement | null>(null);
  let sync = $derived(describeSync(ws.syncStatus));
  let here = $derived(ws.collaborators);
  let journalOpen = $derived(!!ui.shownPage && ui.workspace.dailyNotes.get(today()) === ui.shownPage);
  let tagged = $derived(ui.taggedPages.map((id) => ws.byId.get(id)).filter((p) => p !== undefined));

  function toggleTags() {
    tagsOpen = !tagsOpen;
    try {
      localStorage.setItem(TAGS_OPEN_KEY, tagsOpen ? 'open' : 'closed');
    } catch {}
  }

  function readTagsOpen(): boolean {
    try {
      return localStorage.getItem(TAGS_OPEN_KEY) !== 'closed';
    } catch {
      return true;
    }
  }
</script>

<aside class="sidebar" class:drawer aria-label="Sidebar" use:swipe={{ towards: 'left', run: () => drawer && onHide() }}>
  <div class="workspace-row">
    <button
      class="workspace"
      aria-haspopup="dialog"
      aria-expanded={!!switcherAnchor}
      aria-label="Switch workspace (now in {ws.info.name})"
      title="Switch workspace"
      onclick={(e) => (switcherAnchor = e.currentTarget)}
    >
      <span class="badge" class:shared={ws.shared} aria-hidden="true">{ws.info.name.slice(0, 1).toUpperCase()}</span>
      <span class="workspace-text">
        <b>{ws.info.name}</b>
        {#if ws.shared}
          <small title={sync.detail}
            >{#if sync.tone === 'off' || sync.tone === 'bad'}<CloudOff size={13} />{:else}<Cloud size={13} />{/if}{sync.label}{#if !ws.canEdit}
              · <Eye size={13} />View only{/if}</small
          >
        {:else}
          <small><HardDrive size={13} />On this device</small>
        {/if}
      </span>
      <ChevronDown size={14} />
    </button>
    {#if !device.phone}
      <button class="icon-btn" aria-label="Hide sidebar" title={device.touch ? 'Hide sidebar' : 'Hide sidebar (Ctrl+\\)'} onclick={onHide}>
        <PanelLeftClose size={16} />
      </button>
    {:else if ws.shared}
      <button
        class="icon-btn"
        aria-label="Share"
        aria-haspopup="dialog"
        onclick={() => {
          onHide();
          ui.dialog = { kind: 'share' };
        }}><Users size={18} /></button
      >
    {/if}
  </div>

  {#if !device.phone}
  <button class="item search-item" aria-haspopup="dialog" onclick={() => (ui.palette = 'pages')}>
    <Search size={16} />Search<Keys combo="Ctrl+K" />
  </button>
  <button class="item" class:active={journalOpen} title="Open today’s daily note" onclick={() => ui.openDaily()}>
    <CalendarDays size={16} />Today<Keys combo="Ctrl+J" />
  </button>
  {/if}
  <button class="item" class:active={ui.tasksOpen} aria-current={ui.tasksOpen ? 'page' : undefined} onclick={() => ui.openTasks()}>
    <ListChecks size={16} />Tasks
  </button>

  <div class="scroll" bind:this={scrollEl}>
    {#if ui.tagFilter}
      <div class="section">
        <span class="filter">Pages tagged <span class="chip">#{ui.tagFilter}</span></span>
        <button class="section-btn" aria-label="Show all pages" title="Show all pages" onclick={() => ui.filterByTag(null)}
          ><X size={15} /></button
        >
      </div>
      <nav class="pages" aria-label="Pages tagged #{ui.tagFilter}">
        {#if tagged.length}
          <ul class="flat">
            {#each tagged as page (page.id)}
              <li>
                <button
                  class="item"
                  class:active={ui.shownPage === page.id}
                  aria-current={ui.shownPage === page.id ? 'page' : undefined}
                  onclick={(e) => ui.open(page.id, { newTab: e.ctrlKey || e.metaKey })}
                >
                  <PageIcon {page} />
                  <span class="title">{displayTitle(page)}</span>
                </button>
              </li>
            {/each}
          </ul>
        {:else}
          <p class="none">No pages are tagged #{ui.tagFilter} right now.</p>
        {/if}
      </nav>
    {:else}
      <div class="section">
        <span>Pages</span>
        {#if ws.canEdit}
          <button
            class="new"
            aria-haspopup="dialog"
            aria-expanded={!!newAnchor}
            title="New page, database or copy of a template"
            onclick={(e) => (newAnchor = e.currentTarget)}><Plus size={14} />New<ChevronDown size={13} /></button
          >
        {/if}
      </div>

      <nav class="pages" aria-label="Pages">
        <PageTree scroller={scrollEl} />

        {#if ws.canEdit}<button
          class="item new-page"
          class:drop={rootDrop || (ui.drag?.zone === 'after' && ui.drag.overId === null)}
          data-root-drop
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
        </button>{:else if !ws.tree.length}<p class="none">
          {ws.syncStatus?.state === 'connecting' || ws.syncStatus?.state === 'syncing' ? 'Getting pages from the server…' : 'Nothing here yet.'}
        </p>{/if}
      </nav>
    {/if}

    {#if here.length}
      <div class="section"><span>Here now</span></div>
      <ul class="flat" aria-label="Here now">
        {#each here as peer (peer.user.id)}
          {@const page = peer.page ? ws.byId.get(peer.page) : undefined}
          <li>
            <button
              class="item"
              title={page ? `Go to ${displayTitle(page)}` : `${peer.user.name} is here`}
              disabled={!page}
              onclick={() => page && ui.open(page.id)}
            >
              <span class="avatar" style:background={peer.user.color} style:color={inkOn(peer.user.color)} aria-hidden="true">{initials(peer.user.name)}</span>
              <span class="title">{peer.user.name}</span>
              {#if page}<span class="where">{displayTitle(page)}</span>{/if}
            </button>
          </li>
        {/each}
      </ul>
    {/if}

    {#if ui.tags.length}
      <div class="section">
        <button class="section-toggle" aria-expanded={tagsOpen} onclick={toggleTags}>
          <span class="chev" class:open={tagsOpen}><ChevronRight size={14} /></span>Tags
        </button>
      </div>
      {#if tagsOpen}
        <ul class="flat" aria-label="Tags">
          {#each ui.tags as tag (tag.name)}
            <li>
              <button
                class="item"
                aria-pressed={ui.tagFilter === tag.name}
                title={ui.tagFilter === tag.name ? 'Show all pages' : `Show only pages tagged #${tag.name}`}
                onclick={() => ui.filterByTag(ui.tagFilter === tag.name ? null : tag.name)}
              >
                <Hash size={15} /><span class="title">{tag.name}</span><span class="count">{tag.count}</span>
              </button>
            </li>
          {/each}
        </ul>
      {/if}
    {/if}
  </div>

  <div class="footer">
    <button
      class="item"
      data-trash-button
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

{#if newAnchor}
  <NewMenu anchor={newAnchor} onClose={() => (newAnchor = null)} />
{/if}
{#if switcherAnchor}
  <WorkspaceMenu anchor={switcherAnchor} onClose={() => (switcherAnchor = null)} />
{/if}

<style>
  .sidebar {
    display: flex;
    flex-direction: column;
    gap: 1px;
    min-width: 0;
    min-height: 0;
    padding: 8px;
    background: var(--side);
    font-size: var(--side-size);
    --hover: var(--side-hover);
    --active-bg: var(--bg);
    --active-fg: var(--fg);
  }

  .sidebar.drawer {
    position: fixed;
    inset: 0 auto 0 0;
    z-index: 20;
    width: min(340px, 86vw);
    padding: calc(8px + env(safe-area-inset-top)) 8px calc(8px + env(safe-area-inset-bottom)) calc(8px + env(safe-area-inset-left));
    overscroll-behavior: contain;
    border-radius: 0 var(--radius-lg) var(--radius-lg) 0;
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
    gap: 2px;
    margin-bottom: 8px;
  }

  .workspace {
    display: flex;
    flex: 1;
    align-items: center;
    gap: 10px;
    min-width: 0;
    min-height: var(--touch-min);
    padding: 6px 8px;
    border: 0;
    border-radius: var(--radius-sm);
    background: none;
    color: var(--fg);
    text-align: left;
  }

  .workspace:hover,
  .workspace[aria-expanded='true'] {
    background: var(--hover);
  }

  .workspace > :global(svg) {
    flex: none;
    margin-left: auto;
    color: var(--muted);
  }

  .badge.shared {
    background: var(--tag-green-bg);
    color: var(--tag-green-fg);
  }

  .avatar {
    display: inline-grid;
    flex: none;
    place-items: center;
    width: 20px;
    height: 20px;
    border-radius: 50%;
    color: #fff;
    font-size: 9px;
    font-weight: 700;
  }

  .where {
    overflow: hidden;
    max-width: 45%;
    margin-left: auto;
    color: var(--muted);
    font-size: var(--text-sm);
    white-space: nowrap;
    text-overflow: ellipsis;
  }

  .badge {
    display: grid;
    place-items: center;
    flex: none;
    width: 28px;
    height: 28px;
    border-radius: var(--radius);
    background: var(--accent);
    color: var(--accent-fg);
    font-weight: 750;
    font-size: 14px;
  }

  .workspace-text {
    display: flex;
    flex-direction: column;
    min-width: 0;
    line-height: 1.25;
  }

  .workspace-text b {
    overflow: hidden;
    font-weight: 600;
    white-space: nowrap;
    text-overflow: ellipsis;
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
    min-height: 38px;
    padding: 8px 2px 4px 8px;
    color: var(--muted);
    font-size: var(--text-sm);
    font-weight: 600;
    letter-spacing: 0.02em;
  }

  .new {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    min-height: 26px;
    padding: 0 6px;
    border: 0;
    border-radius: var(--radius-sm);
    background: none;
    color: var(--muted);
    font-size: var(--text-sm);
    font-weight: 600;
  }

  .new:hover,
  .new[aria-expanded='true'] {
    background: var(--side-hover);
    color: var(--fg);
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

  .scroll {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
  }

  .item.search-item {
    min-height: 34px;
    margin-bottom: 6px;
    border: 1px solid color-mix(in srgb, var(--muted) 26%, transparent);
    background: color-mix(in srgb, var(--bg) 55%, var(--side));
    color: var(--muted);
  }

  .item.search-item:hover {
    border-color: color-mix(in srgb, var(--muted) 55%, transparent);
    color: var(--fg);
  }

  .item.active {
    background: var(--active-bg);
    color: var(--active-fg);
    font-weight: 600;
    box-shadow: var(--row-shadow);
  }

  .item.active > :global(svg) {
    color: var(--accent);
  }

  .item > :global(.keys) {
    margin-left: auto;
  }

  .filter {
    display: flex;
    align-items: center;
    gap: 6px;
    min-width: 0;
  }

  .chip {
    overflow: hidden;
    padding: 0 6px;
    border-radius: var(--radius-tag);
    background: var(--tag-blue-bg);
    color: var(--tag-blue-fg);
    font-weight: 500;
    letter-spacing: 0;
    white-space: nowrap;
    text-overflow: ellipsis;
  }

  .flat {
    list-style: none;
  }

  .flat .item.active,
  .flat .item[aria-pressed='true'] {
    background: var(--active-bg);
    color: var(--active-fg);
  }

  .title {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
  }

  .none {
    margin: 0;
    padding: 6px 8px;
    color: var(--muted);
    font-size: var(--text-sm);
  }

  .section-toggle {
    display: flex;
    align-items: center;
    gap: 2px;
    min-height: 24px;
    margin-left: -4px;
    padding: 0 4px 0 0;
    border: 0;
    border-radius: var(--radius-sm);
    background: none;
    color: inherit;
    font: inherit;
  }

  .section-toggle:hover {
    color: var(--fg);
  }

  .chev {
    display: grid;
    place-items: center;
    transition: transform var(--dur-fast) var(--ease);
  }

  .chev.open {
    transform: rotate(90deg);
  }

  ul {
    margin: 0;
    padding: 0;
  }

  .footer {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 4px;
    padding-top: 8px;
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
