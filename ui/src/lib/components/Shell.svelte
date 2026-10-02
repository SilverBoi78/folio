<script lang="ts">
  import { FilePlus } from '@lucide/svelte';
  import { onMount, tick, untrack } from 'svelte';
  import type { AppearanceStore } from '../appearance.svelte';
  import type { AppInfo, Backend, Folio, WorkspaceInfo } from '../backend';
  import { buildCommands } from '../commands';
  import { printPage } from '../portability';
  import type { SaveState, SyncedDoc } from '../sync/SyncedDoc';
  import { AppUi, setAppUi } from '../ui.svelte';
  import type { Workspace } from '../workspace/workspace.svelte';
  import AccountDialog from './AccountDialog.svelte';
  import EmojiPicker from './EmojiPicker.svelte';
  import ShareDialog from './ShareDialog.svelte';
  import ShortcutsDialog from './ShortcutsDialog.svelte';
  import PageMenu from './PageMenu.svelte';
  import Palette from './Palette.svelte';
  import PageView from './PageView.svelte';
  import SearchView from './SearchView.svelte';
  import SettingsPanel from './SettingsPanel.svelte';
  import Sidebar from './Sidebar.svelte';
  import TasksView from './TasksView.svelte';
  import TopBar from './TopBar.svelte';
  import TrashPanel from './TrashPanel.svelte';

  interface Props {
    folio: Folio | null;
    backend: Backend;
    appearance: AppearanceStore;
    workspace: Workspace;
    workspaces?: WorkspaceInfo[];
    notice?: string | null;
    onSwitch?: (id: string) => Promise<void>;
    onNoticeShown?: () => void;
  }

  let {
    folio,
    backend,
    appearance,
    workspace,
    workspaces = [],
    notice = null,
    onSwitch = async () => {},
    onNoticeShown = () => {},
  }: Props = $props();
  // svelte-ignore state_referenced_locally
  const ui = new AppUi(workspace, {
    folio,
    workspaces: () => (workspaces.length ? workspaces : [workspace.info]),
    switchTo: (id) => onSwitch(id),
  });
  setAppUi(ui);

  const NARROW_QUERY = '(max-width: 760px)';
  const SIDEBAR_KEY = 'folio.sidebar';

  let narrow = $state(window.matchMedia?.(NARROW_QUERY).matches ?? false);
  let sidebarPinned = $state(readSidebarPreference());
  let drawerOpen = $state(false);
  let sidebarVisible = $derived(narrow ? drawerOpen : sidebarPinned);
  let settingsOpen = $state(false);
  let fetching = $derived(workspace.shared && !workspace.tree.length && (workspace.syncStatus?.state === 'connecting' || workspace.syncStatus?.state === 'syncing'));
  let shortcutsOpen = $state(false);
  let trashAnchor = $state<HTMLElement | null>(null);
  let info = $state<AppInfo | null>(null);
  let main = $state<HTMLElement>();

  let metaState = $state<SaveState>('saved');
  let pageState = $state<SaveState>('saved');
  let pageDoc: SyncedDoc | null = null;
  let saveState = $derived<SaveState>(
    metaState === 'error' || pageState === 'error'
      ? 'error'
      : metaState === 'saving' || pageState === 'saving'
        ? 'saving'
        : 'saved',
  );

  onMount(() => {
    const media = window.matchMedia?.(NARROW_QUERY);
    const onChange = (e: MediaQueryListEvent) => {
      narrow = e.matches;
      drawerOpen = false;
    };
    media?.addEventListener('change', onChange);
    const root = document.documentElement;
    let screenTheme: string | null = null;
    const beforePrint = () => {
      screenTheme = root.getAttribute('data-theme');
      root.setAttribute('data-theme', 'light');
    };
    const afterPrint = () => {
      if (screenTheme) root.setAttribute('data-theme', screenTheme);
      screenTheme = null;
    };
    window.addEventListener('beforeprint', beforePrint);
    window.addEventListener('afterprint', afterPrint);
    const unsubscribe = workspace.meta.onSaveState((s) => (metaState = s));
    const stopIndex = backend.onIndexChanged(() => void ui.refreshIndexed());
    const stopProblems = backend.onSyncProblem((message) => ui.notify(message));
    void ui.refreshIndexed();
    backend
      .appInfo()
      .then((i) => (info = i))
      .catch(() => (info = null));
    return () => {
      media?.removeEventListener('change', onChange);
      window.removeEventListener('beforeprint', beforePrint);
      window.removeEventListener('afterprint', afterPrint);
      unsubscribe();
      stopIndex();
      stopProblems();
    };
  });

  $effect(() => {
    if (notice) {
      ui.notify(notice);
      onNoticeShown();
    }
  });

  $effect(() => {
    void ui.currentId;
    if (narrow) drawerOpen = false;
  });

  $effect(() => {
    if (ui.sidebarRequests === 0) return;
    untrack(() => {
      if (narrow) drawerOpen = true;
      else if (!sidebarPinned) toggleSidebar();
    });
  });

  let commands = $derived(
    buildCommands({ ui, appearance, toggleSidebar, openSettings, openTrash, openShortcuts }),
  );

  function openTrash() {
    if (!sidebarVisible) toggleSidebar();
    tick().then(() => {
      trashAnchor = document.querySelector<HTMLElement>('[data-trash-button]') ?? main ?? null;
    });
  }

  function toggleSidebar() {
    if (narrow) {
      drawerOpen = !drawerOpen;
      return;
    }
    sidebarPinned = !sidebarPinned;
    try {
      localStorage.setItem(SIDEBAR_KEY, sidebarPinned ? 'shown' : 'hidden');
    } catch {}
  }

  function onKeydown(e: KeyboardEvent) {
    const mod = e.ctrlKey || e.metaKey;
    if (mod && e.key === '\\') {
      e.preventDefault();
      toggleSidebar();
    } else if (mod && !e.shiftKey && !e.altKey && e.key.toLowerCase() === 'n') {
      e.preventDefault();
      ui.newPage();
    } else if (mod && !e.shiftKey && !e.altKey && e.key.toLowerCase() === 'j') {
      e.preventDefault();
      void ui.openDaily();
    } else if (mod && !e.shiftKey && !e.altKey && e.key.toLowerCase() === 'k') {
      e.preventDefault();
      ui.palette = ui.palette === 'pages' ? null : 'pages';
    } else if (mod && e.shiftKey && !e.altKey && e.key.toLowerCase() === 'p') {
      e.preventDefault();
      ui.palette = 'commands';
    } else if (mod && e.shiftKey && !e.altKey && e.key.toLowerCase() === 'f') {
      e.preventDefault();
      ui.openSearch(ui.searchQuery ?? '');
      tick().then(() => document.querySelector<HTMLInputElement>('.search input')?.focus());
    } else if (mod && !e.shiftKey && !e.altKey && e.key.toLowerCase() === 'p') {
      e.preventDefault();
      if (ui.currentId && ui.searchQuery === null) void printPage(ui);
    } else if (mod && !e.altKey && (e.key === '/' || e.code === 'Slash')) {
      e.preventDefault();
      shortcutsOpen = !shortcutsOpen;
    } else if (mod && !e.shiftKey && !e.altKey && e.key === ',') {
      e.preventDefault();
      openSettings();
    } else if (e.key === 'Escape' && narrow && drawerOpen && !settingsOpen && !trashAnchor && !ui.menu) {
      drawerOpen = false;
    }
  }

  function openShortcuts() {
    ui.palette = null;
    shortcutsOpen = true;
  }

  function openSettings() {
    if (narrow) drawerOpen = false;
    settingsOpen = true;
  }

  function retrySave() {
    workspace.meta.retry();
    pageDoc?.retry();
  }

  function readSidebarPreference(): boolean {
    try {
      return localStorage.getItem(SIDEBAR_KEY) !== 'hidden';
    } catch {
      return true;
    }
  }
</script>

<svelte:window onkeydown={onKeydown} />

<div class="shell" class:with-sidebar={sidebarVisible && !narrow}>
  {#if sidebarVisible}
    {#if narrow}
      <button class="drawer-scrim" aria-label="Close sidebar" onclick={() => (drawerOpen = false)}></button>
    {/if}
    <Sidebar
      drawer={narrow}
      trashOpen={!!trashAnchor}
      {settingsOpen}
      onHide={toggleSidebar}
      onOpenTrash={(anchor) => (trashAnchor = anchor)}
      onOpenSettings={openSettings}
    />
  {/if}

  <main class="main" bind:this={main}>
    <TopBar
      {sidebarVisible}
      {settingsOpen}
      {saveState}
      onShowSidebar={toggleSidebar}
      onOpenSettings={openSettings}
      onRetrySave={retrySave}
    />
    {#if ui.searchQuery !== null}
      <SearchView />
    {:else if ui.tasksOpen}
      <TasksView />
    {:else if ui.currentId && workspace.byId.has(ui.currentId)}
      {#key ui.currentId}
        <PageView
          pageId={ui.currentId}
          {backend}
          onSaveState={(s) => (pageState = s)}
          onDoc={(d) => (pageDoc = d)}
        />
      {/key}
    {:else}
      <div class="empty">
        {#if workspace.tree.length}
          <p>Pick a page in the sidebar{workspace.canEdit ? ', or start a new one' : ''}.</p>
        {:else if fetching}
          <p>Getting this workspace’s pages from the server…</p>
        {:else if workspace.canEdit}
          <p>This workspace is empty. Start with a page.</p>
        {:else}
          <p>Nothing here yet. Pages show up as soon as someone adds them.</p>
        {/if}
        {#if workspace.canEdit && !fetching}
          <button class="primary" onclick={() => ui.newPage()}><FilePlus size={16} />New page</button>
          <p class="hint"><kbd>Ctrl</kbd> <kbd>N</kbd> creates a page from anywhere.</p>
        {/if}
      </div>
    {/if}
  </main>

  {#if ui.palette}
    <Palette mode={ui.palette} {commands} onClose={() => (ui.palette = null)} />
  {/if}
  {#if ui.toast}
    <p class="editor-notice" role="status">{ui.toast}</p>
  {/if}
  {#if settingsOpen}
    <SettingsPanel
      {appearance}
      {info}
      onClose={() => (settingsOpen = false)}
      onShowShortcuts={() => {
        settingsOpen = false;
        openShortcuts();
      }}
    />
  {/if}
  {#if shortcutsOpen}
    <ShortcutsDialog onClose={() => (shortcutsOpen = false)} />
  {/if}
  {#if ui.dialog && ui.dialog.kind === 'share'}
    <ShareDialog onClose={() => (ui.dialog = null)} />
  {:else if ui.dialog}
    <AccountDialog dialog={ui.dialog} onClose={() => (ui.dialog = null)} />
  {/if}
  {#if trashAnchor}
    <TrashPanel anchor={trashAnchor} onClose={() => (trashAnchor = null)} />
  {/if}
  {#if ui.menu}
    <PageMenu pageId={ui.menu.pageId} anchor={ui.menu.anchor} inTree={ui.menu.inTree} />
  {/if}
  {#if ui.iconPicker}
    {@const picker = ui.iconPicker}
    <EmojiPicker
      anchor={picker.anchor}
      onPick={(emoji) => {
        workspace.setIcon(picker.pageId, emoji);
        ui.iconPicker = null;
      }}
      onClose={() => (ui.iconPicker = null)}
    />
  {/if}
</div>

<style>
  .shell {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    height: 100%;
  }

  .shell.with-sidebar {
    grid-template-columns: var(--sidebar-width) minmax(0, 1fr);
  }

  .main {
    display: flex;
    flex-direction: column;
    min-width: 0;
    min-height: 0;
  }

  .drawer-scrim {
    position: fixed;
    inset: 0;
    z-index: 19;
    border: 0;
    padding: 0;
    background: var(--scrim);
  }

  .empty {
    display: flex;
    flex: 1;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: var(--space-3);
    padding: var(--space-8);
    color: var(--muted);
    text-align: center;
  }

  .empty p {
    margin: 0;
  }

  .primary {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    min-height: var(--touch-min);
    padding: 0 14px;
    border: 0;
    border-radius: var(--radius-sm);
    background: var(--accent);
    color: var(--accent-fg);
    font-weight: 600;
  }

  .primary:hover {
    filter: brightness(1.08);
  }

  .hint {
    color: var(--muted);
    font-size: var(--text-sm);
  }
</style>
