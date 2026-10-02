<script lang="ts">
  import {
    CalendarDays,
    ChevronDown,
    ChevronRight,
    Cloud,
    CloudOff,
    Eye,
    Database,
    FileText,
    Hash,
    HardDrive,
    LayoutTemplate,
    ListChecks,
    PanelLeftClose,
    Plus,
    Search,
    Settings,
    Trash,
    X,
  } from '@lucide/svelte';
  import { today } from '../dates';
  import { initials, inkOn } from '../sync/presence.svelte';
  import { describeSync } from '../sync/status';
  import { getAppUi } from '../ui.svelte';
  import { displayTitle } from '../workspace/workspace.svelte';
  import TemplateMenu from './TemplateMenu.svelte';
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
  let templateAnchor = $state<HTMLElement | null>(null);
  let scrollEl = $state<HTMLElement>();
  let switcherAnchor = $state<HTMLElement | null>(null);
  let sync = $derived(describeSync(ws.syncStatus));
  let here = $derived(ws.collaborators);
  let journalOpen = $derived(!!ui.currentId && !ui.tasksOpen && ui.searchQuery === null && ui.workspace.dailyNotes.get(today()) === ui.currentId);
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

<aside class="sidebar" class:drawer aria-label="Sidebar">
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
    <button class="icon-btn" aria-label="Hide sidebar" title="Hide sidebar (Ctrl+\)" onclick={onHide}>
      <PanelLeftClose size={16} />
    </button>
  </div>

  <button class="item search-item" aria-haspopup="dialog" onclick={() => (ui.palette = 'pages')}>
    <Search size={16} />Search<kbd>Ctrl K</kbd>
  </button>
  <button class="item" class:active={journalOpen} title="Open today’s daily note" onclick={() => ui.openDaily()}>
    <CalendarDays size={16} />Today<kbd>Ctrl J</kbd>
  </button>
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
                  class:active={ui.currentId === page.id}
                  aria-current={ui.currentId === page.id ? 'page' : undefined}
                  onclick={() => ui.open(page.id)}
                >
                  <span class="icon" aria-hidden="true"
                    >{#if page.icon}{page.icon}{:else if page.kind === 'database'}<Database size={15} />{:else if page.kind === 'template'}<LayoutTemplate
                        size={15}
                      />{:else}<FileText
                        size={15}
                      />{/if}</span
                  >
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
        {#if ws.canEdit}<span class="section-actions">
          <button
            class="section-btn"
            aria-label="New from template"
            title="New page from a template"
            aria-haspopup="dialog"
            aria-expanded={!!templateAnchor}
            onclick={(e) => (templateAnchor = e.currentTarget)}><LayoutTemplate size={14} /></button
          >
          <button class="section-btn" aria-label="New database" title="New database (a table or board)" onclick={() => ui.newDatabase()}
            ><Database size={14} /></button
          >
          <button class="section-btn" aria-label="New page" title="New page (Ctrl+N)" onclick={() => ui.newPage()}
            ><Plus size={15} /></button
          >
        </span>{/if}
      </div>

      <nav class="pages" aria-label="Pages">
        <PageTree scroller={scrollEl} />

        {#if ws.canEdit}<button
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

{#if templateAnchor}
  <TemplateMenu anchor={templateAnchor} onClose={() => (templateAnchor = null)} />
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
    padding: 10px 4px 4px 8px;
    color: var(--muted);
    font-size: var(--text-sm);
    font-weight: 600;
    letter-spacing: 0.02em;
  }

  .section-actions {
    display: flex;
    gap: 2px;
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

  .search-item {
    color: var(--muted);
  }

  .item.active {
    background: var(--active-bg);
    color: var(--active-fg);
  }

  .item kbd {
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

  .icon {
    display: grid;
    flex: none;
    place-items: center;
    width: 18px;
    color: var(--muted);
    font-family: 'Noto Color Emoji', 'Segoe UI Emoji', 'Apple Color Emoji', sans-serif;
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
