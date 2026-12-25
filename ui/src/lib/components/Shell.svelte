<script lang="ts">
  import { onMount, tick, untrack } from 'svelte';
  import type { AppearanceStore } from '../appearance.svelte';
  import type { AppInfo, Arrival, Backend, Folio, WorkspaceInfo } from '../backend';
  import { buildCommands } from '../commands';
  import { printPage } from '../portability';
  import { browserKey } from '../shortcuts';
  import type { SaveState, SyncedDoc } from '../sync/SyncedDoc';
  import { BackButton } from '../touch/backButton';
  import { device } from '../touch/device.svelte';
  import { openLayer, watchLayers } from '../touch/layers';
  import { swipe } from '../touch/swipe';
  import { AppUi, setAppUi } from '../ui.svelte';
  import type { Workspace } from '../workspace/workspace.svelte';
  import AccountDialog from './AccountDialog.svelte';
  import ArrivalDialog from './ArrivalDialog.svelte';
  import BottomBar from './BottomBar.svelte';
  import EmojiPicker from './EmojiPicker.svelte';
  import ManageAccountDialog from './ManageAccountDialog.svelte';
  import ShareDialog from './ShareDialog.svelte';
  import ShortcutsDialog from './ShortcutsDialog.svelte';
  import PageMenu from './PageMenu.svelte';
  import Palette from './Palette.svelte';
  import PageView from './PageView.svelte';
  import SearchView from './SearchView.svelte';
  import SettingsPanel from './SettingsPanel.svelte';
  import Sidebar from './Sidebar.svelte';
  import StartView from './StartView.svelte';
  import TabStrip from './TabStrip.svelte';
  import TasksView from './TasksView.svelte';
  import TopBar from './TopBar.svelte';
  import TransferDialog from './TransferDialog.svelte';
  import TrashPanel from './TrashPanel.svelte';

  interface Props {
    folio: Folio | null;
    backend: Backend;
    appearance: AppearanceStore;
    workspace: Workspace;
    workspaces?: WorkspaceInfo[];
    notice?: string | null;
    link?: string | null;
    arrival?: Arrival | null;
    onSwitch?: (id: string) => Promise<void>;
    onNoticeShown?: () => void;
    onLinkShown?: () => void;
    onArrivalDone?: () => void;
  }

  let {
    folio,
    backend,
    appearance,
    workspace,
    workspaces = [],
    notice = null,
    link = null,
    arrival = null,
    onSwitch = async () => {},
    onNoticeShown = () => {},
    onLinkShown = () => {},
    onArrivalDone = () => {},
  }: Props = $props();
  // svelte-ignore state_referenced_locally
  const ui = new AppUi(workspace, {
    folio,
    workspaces: () => (workspaces.length ? workspaces : [workspace.info]),
    switchTo: (id) => onSwitch(id),
  });
  setAppUi(ui);
  ui.flushPage = async () => pageDoc?.flush();

  const SIDEBAR_KEY = 'folio.sidebar';
  const SIDEBAR_WIDTH_KEY = 'folio.sidebarWidth';
  const SIDEBAR_WIDTH = 256;
  const SIDEBAR_MIN = 210;
  const SIDEBAR_MAX = 420;
  const RESIZE_STEP = 16;

  let narrow = $derived(device.compact);
  let sidebarPinned = $state(readSidebarPreference());
  let sidebarWidth = $state(readSidebarWidth());
  let resizing = $state(false);
  let drawerOpen = $state(false);
  let sidebarVisible = $derived(narrow ? drawerOpen : sidebarPinned);
  let settingsOpen = $state(false);
  let settingsSection = $state<'appearance' | 'files'>('appearance');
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
    const stopBack = ui.can.backButton ? followBackButton() : () => {};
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
      stopBack();
      window.removeEventListener('beforeprint', beforePrint);
      window.removeEventListener('afterprint', afterPrint);
      unsubscribe();
      stopIndex();
      stopProblems();
    };
  });

  $effect(() => {
    void narrow;
    drawerOpen = false;
  });

  $effect(() => {
    if (narrow && drawerOpen) return openLayer(() => (drawerOpen = false));
  });

  $effect(() => {
    if (notice) {
      ui.notify(notice);
      onNoticeShown();
    }
  });

  $effect(() => {
    if (link) {
      ui.dialog = { kind: 'invite', link };
      onLinkShown();
    }
  });

  $effect(() => {
    const arrived = arrival;
    if (arrived) untrack(() => receive(arrived));
  });

  $effect(() => {
    void ui.currentId;
    void ui.tasksOpen;
    void ui.dialog;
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

  $effect(() => {
    void workspace.byId;
    untrack(() => ui.pruneTabs());
  });

  function resizeSidebar(width: number) {
    sidebarWidth = Math.round(Math.max(SIDEBAR_MIN, Math.min(SIDEBAR_MAX, width)));
    try {
      localStorage.setItem(SIDEBAR_WIDTH_KEY, String(sidebarWidth));
    } catch {}
  }

  function onResizeKeydown(e: KeyboardEvent) {
    const step = { ArrowLeft: -RESIZE_STEP, ArrowRight: RESIZE_STEP }[e.key];
    if (!step) return;
    e.preventDefault();
    resizeSidebar(sidebarWidth + step);
  }

  function followBackButton(): () => void {
    const button = new BackButton({ back: () => ui.stepBack(), forward: () => ui.stepForward() });
    const steps = { opened: () => button.opened(), closed: () => button.closed() };
    ui.onStep = (opened) => (opened ? steps.opened() : steps.closed());
    const stops = [button.start(), watchLayers(steps)];
    return () => {
      ui.onStep = () => {};
      for (const stop of stops) stop();
    };
  }

  function receive(arrived: Arrival) {
    if (arrived.kind === 'share') return;
    onArrivalDone();
    if (arrived.id === 'new-page') ui.newPage();
    else if (arrived.id === 'today') void ui.openDaily();
    else {
      ui.openSearch();
      tick().then(() => document.querySelector<HTMLInputElement>('.search input')?.focus());
    }
    void folio?.showKeyboard().catch(() => {});
  }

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
    const taken = browserKey(e);
    const mod = e.ctrlKey || e.metaKey || taken !== null;
    const alt = e.altKey && taken === null;
    const key = taken ?? e.key.toLowerCase();
    if (onTabKey(e, key, mod, alt)) {
      e.preventDefault();
    } else if (mod && e.key === '\\') {
      e.preventDefault();
      toggleSidebar();
    } else if (mod && !e.shiftKey && !alt && key === 'n') {
      e.preventDefault();
      ui.newPage();
    } else if (mod && !e.shiftKey && !alt && key === 'j') {
      e.preventDefault();
      void ui.openDaily();
    } else if (mod && !e.shiftKey && !alt && key === 'k') {
      e.preventDefault();
      ui.palette = ui.palette === 'pages' ? null : 'pages';
    } else if (mod && e.shiftKey && !alt && key === 'p') {
      e.preventDefault();
      ui.palette = 'commands';
    } else if (mod && e.shiftKey && !alt && key === 'f') {
      e.preventDefault();
      ui.openSearch(ui.searchQuery ?? '');
      tick().then(() => document.querySelector<HTMLInputElement>('.search input')?.focus());
    } else if (mod && !e.shiftKey && !alt && key === 'p') {
      e.preventDefault();
      if (ui.currentId && ui.searchQuery === null) void printPage(ui);
    } else if (mod && !alt && (e.key === '/' || e.code === 'Slash')) {
      e.preventDefault();
      shortcutsOpen = !shortcutsOpen;
    } else if (mod && !e.shiftKey && !alt && e.key === ',') {
      e.preventDefault();
      openSettings();
    } else if (e.key === 'Escape' && narrow && drawerOpen && !settingsOpen && !trashAnchor && !ui.menu) {
      drawerOpen = false;
    }
  }

  function onTabKey(e: KeyboardEvent, key: string, mod: boolean, alt: boolean): boolean {
    if (alt && !mod && !e.shiftKey && (key === 'arrowleft' || key === 'arrowright')) {
      ui.travel(key === 'arrowleft' ? 'back' : 'forward');
    } else if (!mod || alt) {
      return false;
    } else if (key === 'tab' || key === 'pagedown' || key === 'pageup') {
      ui.stepTab(key === 'pageup' || (key === 'tab' && e.shiftKey) ? -1 : 1);
    } else if (key === 't') {
      if (e.shiftKey) ui.reopenTab();
      else ui.newTab();
    } else if (key === 'w' && !e.shiftKey) {
      ui.closeTab();
    } else if (/^[1-9]$/.test(key) && !e.shiftKey) {
      ui.selectTabAt(key === '9' ? -1 : Number(key) - 1);
    } else {
      return false;
    }
    return true;
  }

  function onMouseup(e: MouseEvent) {
    if (e.button !== 3 && e.button !== 4) return;
    e.preventDefault();
    ui.travel(e.button === 3 ? 'back' : 'forward');
  }

  function openShortcuts() {
    ui.palette = null;
    shortcutsOpen = true;
  }

  function openSettings(section: typeof settingsSection = 'appearance') {
    if (narrow) drawerOpen = false;
    settingsSection = section;
    settingsOpen = true;
  }

  function retrySave() {
    workspace.meta.retry();
    pageDoc?.retry();
  }

  function readSidebarWidth(): number {
    try {
      const saved = Number(localStorage.getItem(SIDEBAR_WIDTH_KEY));
      return saved >= SIDEBAR_MIN && saved <= SIDEBAR_MAX ? saved : SIDEBAR_WIDTH;
    } catch {
      return SIDEBAR_WIDTH;
    }
  }

  function readSidebarPreference(): boolean {
    try {
      return localStorage.getItem(SIDEBAR_KEY) !== 'hidden';
    } catch {
      return true;
    }
  }
</script>

<svelte:window onkeydown={onKeydown} onmouseup={onMouseup} />

<div class="shell" class:with-sidebar={sidebarVisible && !narrow} class:resizing style:--sidebar-width="{sidebarWidth}px">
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
      onOpenSettings={() => openSettings()}
    />
    {#if !narrow}
      <!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
      <div
        class="resizer"
        role="separator"
        tabindex="0"
        aria-orientation="vertical"
        aria-label="Sidebar width"
        aria-valuenow={sidebarWidth}
        aria-valuemin={SIDEBAR_MIN}
        aria-valuemax={SIDEBAR_MAX}
        title="Drag to resize. Double-click to reset."
        onkeydown={onResizeKeydown}
        ondblclick={() => resizeSidebar(SIDEBAR_WIDTH)}
        onpointerdown={(e) => {
          resizing = true;
          e.currentTarget.setPointerCapture(e.pointerId);
        }}
        onpointermove={(e) => resizing && resizeSidebar(e.clientX)}
        onpointerup={() => (resizing = false)}
        onpointercancel={() => (resizing = false)}
      ></div>
    {/if}
  {/if}

  <main class="main" bind:this={main} use:swipe={{ towards: 'right', run: () => narrow && (drawerOpen = true) }}>
    {#if !device.phone}
      <TabStrip {sidebarVisible} onShowSidebar={toggleSidebar} />
    {/if}
    <div class="sheet">
      <TopBar {saveState} onRetrySave={retrySave} />
      {#if ui.searchQuery !== null}
        <SearchView />
      {:else if ui.tasksOpen}
        <TasksView />
      {:else if ui.currentId && workspace.byId.has(ui.currentId)}
        {#key ui.tabs.activeId + ui.currentId}
          <PageView
            pageId={ui.currentId}
            {backend}
            onSaveState={(s) => (pageState = s)}
            onDoc={(d) => (pageDoc = d)}
          />
        {/key}
      {:else}
        <StartView />
      {/if}
    </div>
    <div class="dock" bind:this={ui.dock}></div>
    {#if device.phone && !device.keyboard}
      <BottomBar pagesOpen={drawerOpen} onPages={toggleSidebar} />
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
      section={settingsSection}
      onClose={() => (settingsOpen = false)}
      onShowShortcuts={() => {
        settingsOpen = false;
        openShortcuts();
      }}
    />
  {/if}
  {#if arrival?.kind === 'share'}
    {#key arrival}
      <ArrivalDialog shared={arrival} onClose={onArrivalDone} />
    {/key}
  {/if}
  {#if shortcutsOpen}
    <ShortcutsDialog onClose={() => (shortcutsOpen = false)} />
  {/if}
  {#if ui.dialog && ui.dialog.kind === 'share'}
    <ShareDialog onClose={() => (ui.dialog = null)} />
  {:else if ui.dialog && ui.dialog.kind === 'transfer'}
    <TransferDialog dialog={ui.dialog} onClose={() => (ui.dialog = null)} />
  {:else if ui.dialog && ui.dialog.kind === 'account'}
    <ManageAccountDialog account={ui.dialog.account} onClose={() => (ui.dialog = null)} />
  {:else if ui.dialog}
    {#key ui.dialog}
      <AccountDialog dialog={ui.dialog} onClose={() => (ui.dialog = null)} />
    {/key}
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
    position: relative;
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    height: 100%;
    background: var(--side);
  }

  .shell.with-sidebar {
    grid-template-columns: var(--sidebar-width) minmax(0, 1fr);
  }

  .shell.resizing {
    cursor: col-resize;
    user-select: none;
  }

  .main {
    display: flex;
    flex-direction: column;
    min-width: 0;
    min-height: 0;
  }

  .sheet {
    position: relative;
    display: flex;
    flex: 1;
    flex-direction: column;
    min-height: 0;
    margin: 0 var(--desk-gap) var(--desk-gap);
    overflow: clip;
    border-radius: var(--radius-sheet);
    background: var(--bg);
    box-shadow: var(--sheet-shadow);
    container: sheet / inline-size;
  }

  .with-sidebar .sheet {
    margin-left: 0;
  }

  .resizer {
    position: absolute;
    top: 0;
    bottom: 0;
    left: calc(var(--sidebar-width) - 5px);
    z-index: 6;
    width: 8px;
    cursor: col-resize;
    touch-action: none;
  }

  .resizer::after {
    content: '';
    position: absolute;
    inset: 40% 3px;
    border-radius: 1px;
    background: transparent;
    transition:
      background var(--dur-fast) var(--ease),
      inset var(--dur) var(--ease-out);
  }

  .resizer:hover::after,
  .resizer:focus-visible::after,
  .resizing .resizer::after {
    inset-block: 12px;
    background: var(--accent);
  }

  .resizer:focus-visible {
    outline: none;
  }

  .drawer-scrim {
    position: fixed;
    inset: 0;
    z-index: 19;
    border: 0;
    padding: 0;
    background: var(--scrim);
  }

  :global([data-phone]) .sheet {
    margin: 0;
    border-radius: 0 0 var(--radius-sheet) var(--radius-sheet);
  }

  :global([data-phone]) .drawer-scrim {
    animation: scrim-in var(--dur) var(--ease-out);
  }

  .dock {
    flex: none;
    min-width: 0;
  }

  @media (max-width: 760px) {
    .sheet {
      margin: 0;
      border-radius: var(--radius-sheet) var(--radius-sheet) 0 0;
    }
  }
</style>
