<script lang="ts">
  import {
    ArrowLeftRight,
    CalendarDays,
    CircleHelp,
    Download,
    FileDown,
    Files,
    FolderInput,
    FolderOpen,
    FolderSync,
    Keyboard,
    Link2,
    Palette,
    RefreshCw,
    ScanQrCode,
    Server,
    X,
    type LucideIcon,
  } from '@lucide/svelte';
  import { getUpdates } from '../updates.svelte';
  import { onMount, tick } from 'svelte';
  import type { AppearanceStore } from '../appearance.svelte';
  import type { Accent, EditorWidth, Style, TextSize, ThemePreference } from '../appearance';
  import type { AccountInfo, AppInfo, MirrorStatus } from '../backend';
  import { describeSync } from '../sync/status';
  import { message } from '../errors';
  import { trapTab } from '../focusTrap';
  import { device } from '../touch/device.svelte';
  import { layer } from '../touch/layers';
  import { exportWorkspace, importFolder, plural } from '../portability';
  import { shownServer } from '../sync/address';
  import { getAppUi } from '../ui.svelte';
  import { displayTitle } from '../workspace/workspace.svelte';
  import Keys from './Keys.svelte';

  type SettingsSection = 'appearance' | 'daily' | 'servers' | 'files' | 'updates' | 'help';

  interface Props {
    appearance: AppearanceStore;
    info: AppInfo | null;
    section?: SettingsSection;
    onClose: () => void;
    onShowShortcuts: () => void;
  }

  type Preview = { sheet: string; desk: string; ink: string; accent: string };

  let { appearance, info, section = 'appearance', onClose, onShowShortcuts }: Props = $props();

  const styles: { id: Style; name: string; blurb: string }[] = [
    { id: 'graphite', name: 'Graphite', blurb: 'Sharp and focused' },
    { id: 'paper', name: 'Paper', blurb: 'Warm, like a notebook' },
    { id: 'soft', name: 'Soft', blurb: 'Rounded and friendly' },
  ];
  const themes: { id: ThemePreference; name: string }[] = [
    { id: 'dark', name: 'Dark' },
    { id: 'light', name: 'Light' },
    { id: 'system', name: 'System' },
  ];

  const accents: { id: Accent; name: string; dark: string; light: string }[] = [
    { id: 'blue', name: 'Blue', dark: '#7b98ff', light: '#3157d5' },
    { id: 'violet', name: 'Violet', dark: '#b3a1ff', light: '#6d4fd8' },
    { id: 'green', name: 'Green', dark: '#7fd39d', light: '#1f7a45' },
    { id: 'teal', name: 'Teal', dark: '#5fc4b5', light: '#127566' },
    { id: 'orange', name: 'Orange', dark: '#f0a066', light: '#b4511a' },
    { id: 'rose', name: 'Rose', dark: '#f58fa6', light: '#c02c55' },
  ];
  const widths: { id: EditorWidth; name: string }[] = [
    { id: 'narrow', name: 'Narrow' },
    { id: 'wide', name: 'Wide' },
  ];
  const sizes: { id: TextSize; name: string }[] = [
    { id: 'small', name: 'Small' },
    { id: 'default', name: 'Default' },
    { id: 'large', name: 'Large' },
  ];

  const previews: Record<Style, { font: string; radius: string; dark: Preview; light: Preview }> = {
    graphite: {
      font: "'Mona Sans Variable', sans-serif",
      radius: '6px',
      dark: { sheet: '#212526', desk: '#161819', ink: '#e9eceb', accent: '#8fcdea' },
      light: { sheet: '#fdfefe', desk: '#e2e6e6', ink: '#181c1d', accent: '#146189' },
    },
    paper: {
      font: "'Newsreader Variable', serif",
      radius: '2px',
      dark: { sheet: '#24211d', desk: '#171512', ink: '#ece6da', accent: '#8cc0ae' },
      light: { sheet: '#fefcf7', desk: '#e9e2d3', ink: '#2a2722', accent: '#2f5d50' },
    },
    soft: {
      font: "'Figtree Variable', sans-serif",
      radius: '12px',
      dark: { sheet: '#242130', desk: '#17151f', ink: '#eceaf4', accent: '#b3a1ff' },
      light: { sheet: '#ffffff', desk: '#ebe5f8', ink: '#2b2838', accent: '#6d4fd8' },
    },
  };

  const ui = getAppUi();
  const ws = ui.workspace;
  const backend = ws.backend;
  let panel: HTMLElement;
  let body: HTMLElement;
  let tabs: HTMLElement;

  $effect(() => {
    void current;
    const tab = tabs.querySelector<HTMLElement>('[aria-current="true"]');
    if (tab) tabs.scrollTo?.({ left: tab.offsetLeft - (tabs.clientWidth - tab.offsetWidth) / 2 });
  });
  let current = $state<SettingsSection>('appearance');
  let sections = $derived(
    (
      [
        ['appearance', 'Appearance', Palette],
        ['daily', 'Daily notes', CalendarDays],
        ['servers', ui.can.manyServers ? 'Servers and accounts' : 'Account', Server],
        ['files', 'Files', Files],
        ['updates', 'Updates', Download],
        ['help', 'Help', CircleHelp],
      ] as [SettingsSection, string, LucideIcon][]
    ).filter(([id]) => (id !== 'servers' || ui.folio) && (id !== 'updates' || updates?.enabled)),
  );
  let mirror = $state<MirrorStatus | null>(null);
  let mirrorBusy = $state(false);
  let now = $state(Date.now());
  let accounts = $state.raw<AccountInfo[]>([]);
  let signingOut = $state<string | null>(null);
  let rebuilding = $state(false);
  const updates = getUpdates();
  let updateLine = $derived.by(() => {
    if (!updates) return '';
    switch (updates.phase) {
      case 'checking':
        return 'Checking…';
      case 'current':
        return 'You have the newest version.';
      case 'available':
        return updates.found?.download ? `Folio ${updates.found.version} is out.` : `Folio ${updates.found?.version} is ready to install.`;
      case 'downloading':
        return `Downloading Folio ${updates.found?.version}…`;
      case 'installing':
        return 'Installing. Folio will restart on its own.';
      case 'failed':
        return `Couldn't check: ${updates.error}`;
      default:
        return '';
    }
  });

  let mirrorLine = $derived.by(() => {
    if (!mirror?.folder) return '';
    if (mirror.error) return 'Not updating';
    if (mirror.lastSynced === null) return 'Getting ready…';
    return `Up to date · ${plural(mirror.pages, 'page')} · ${ago(mirror.lastSynced, now)}`;
  });

  onMount(() => {
    const returnFocus = document.activeElement instanceof HTMLElement ? document.activeElement : null;
    void tick().then(() => {
      if (section !== 'appearance') jump(section);
      panel.querySelector<HTMLElement>('[aria-current="true"]')?.focus();
    });
    backend
      .mirrorStatus()
      .then((s) => (mirror = s))
      .catch(() => (mirror = null));
    const stop = backend.onMirrorStatus((s) => (mirror = s));
    const timer = setInterval(() => (now = Date.now()), 15_000);
    const loadAccounts = () =>
      ui.folio
        ?.accounts()
        .then((list) => (accounts = list))
        .catch(() => (accounts = []));
    void loadAccounts();
    const stopAccounts = ui.folio?.onAccountsChanged(() => void loadAccounts()) ?? (() => {});
    return () => {
      stop();
      stopAccounts();
      clearInterval(timer);
      returnFocus?.focus?.();
    };
  });

  async function rebuildIndex() {
    rebuilding = true;
    try {
      await ui.rebuildIndex();
    } finally {
      rebuilding = false;
    }
  }

  function manage(account: AccountInfo) {
    onClose();
    ui.dialog = { kind: 'account', account };
  }

  function openDialog(kind: 'sign-in' | 'invite' | 'transfer') {
    onClose();
    ui.dialog = { kind };
  }

  function scan() {
    onClose();
    ui.dialog = { kind: 'invite', scan: true };
  }

  async function signOut(account: AccountInfo) {
    if (signingOut !== account.id) {
      signingOut = account.id;
      return;
    }
    signingOut = null;
    try {
      await ui.folio?.signOut(account.id);
      ui.notify(`Signed out of ${account.serverName}.`);
    } catch (e) {
      ui.notify(`Couldn't sign out: ${message(e)}`);
    }
  }

  function sharedCount(account: AccountInfo): number {
    return ui.workspaces.filter((w) => w.accountId === account.id).length;
  }

  async function chooseMirror() {
    mirrorBusy = true;
    try {
      const status = await backend.chooseMirrorFolder();
      if (status) mirror = status;
    } catch (e) {
      ui.notify(`Couldn't use that folder: ${message(e)}`);
    } finally {
      mirrorBusy = false;
    }
  }

  async function stopMirror() {
    try {
      await backend.stopMirror();
      mirror = await backend.mirrorStatus();
      ui.notify('The Markdown mirror is off. The files already in the folder stay there.');
    } catch (e) {
      ui.notify(`Couldn't stop the mirror: ${message(e)}`);
    }
  }

  async function openMirror() {
    try {
      await backend.openMirrorFolder();
    } catch (e) {
      ui.notify(`Couldn't open the folder: ${message(e)}`);
    }
  }

  function ago(at: number, current: number): string {
    const seconds = Math.max(0, Math.round((current - at) / 1000));
    if (seconds < 45) return 'saved just now';
    const minutes = Math.round(seconds / 60);
    if (minutes < 60) return `saved ${minutes} min ago`;
    return `saved at ${new Date(at).toLocaleTimeString([], { hour: 'numeric', minute: '2-digit' })}`;
  }

  const sectionEl = (id: SettingsSection) => body.querySelector<HTMLElement>(`[data-section="${id}"]`);

  function jump(id: SettingsSection) {
    current = id;
    const el = sectionEl(id);
    if (el) body.scrollTo?.({ top: el.offsetTop - body.offsetTop });
  }

  function followScroll() {
    const line = body.scrollTop + body.clientHeight / 3;
    const atEnd = body.scrollTop + body.clientHeight >= body.scrollHeight - 2;
    const wanted = sectionEl(current);
    if (wanted && atEnd && wanted.offsetTop - body.offsetTop >= body.scrollTop) return;
    for (const [id] of sections) {
      const el = sectionEl(id);
      if (el && el.offsetTop - body.offsetTop <= line) current = id;
    }
  }

  function onKeydown(e: KeyboardEvent) {
    if (e.key === 'Escape') {
      e.stopPropagation();
      onClose();
    }
  }
</script>

<svelte:window onkeydown={onKeydown} />

<div class="scrim" role="presentation" use:layer={onClose} onmousedown={(e) => e.target === e.currentTarget && onClose()}>
  <div
    class="settings"
    role="dialog"
    aria-modal="true"
    aria-labelledby="settings-title"
    tabindex="-1"
    bind:this={panel}
    onkeydown={(e) => trapTab(panel, e)}
  >
    <nav aria-label="Settings sections" bind:this={tabs}>
      <h2 id="settings-title">Settings</h2>
      {#each sections as [id, name, Icon] (id)}
        <button type="button" aria-current={current === id} onclick={() => jump(id)}><Icon size={16} /><span>{name}</span></button>
      {/each}
      {#if info}<p class="version">Folio {info.version}</p>{/if}
    </nav>
    <button class="icon-btn close" aria-label="Close" title="Close" onclick={onClose}><X size={16} /></button>

    <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
    <div class="content" bind:this={body} onscroll={followScroll} tabindex="0" role="group" aria-label="All settings">
      <section data-section="appearance" aria-labelledby="appearance-title">
        <h3 id="appearance-title">Appearance</h3>
        <p class="lead">Saved on this device only, so everyone you share notes with can pick their own look.</p>

        <div class="styles" role="radiogroup" aria-label="Style">
          {#each styles as s (s.id)}
            {@const look = previews[s.id]}
            {@const colors = look[appearance.resolved]}
            <button class="style" role="radio" aria-checked={appearance.style === s.id} onclick={() => appearance.setStyle(s.id)}>
              <span
                class="preview"
                aria-hidden="true"
                style:--desk={colors.desk}
                style:--sheet={colors.sheet}
                style:--ink={colors.ink}
                style:--tint={colors.accent}
                style:--corner={look.radius}
              >
                <span class="p-side"><i></i><i class="on"></i><i></i><i></i></span>
                <span class="p-tab"></span>
                <span class="p-sheet">
                  <span class="p-title" style:font-family={look.font}>Notes</span>
                  <i></i><i class="short"></i>
                </span>
              </span>
              <b>{s.name}</b>
              <small>{s.blurb}</small>
            </button>
          {/each}
        </div>

        <div class="row">
          <h4 id="theme-label">Theme</h4>
          <div class="segmented" role="radiogroup" aria-labelledby="theme-label">
            {#each themes as t (t.id)}
              <button role="radio" aria-checked={appearance.theme === t.id} onclick={() => appearance.setTheme(t.id)}>{t.name}</button>
            {/each}
          </div>
        </div>

        <div class="row">
          <h4 id="accent-label">Accent color</h4>
          <div class="swatches" role="radiogroup" aria-labelledby="accent-label">
            <button
              class="swatch default"
              role="radio"
              aria-checked={appearance.accent === 'default'}
              aria-label="Style default"
              title="Style default"
              style:--swatch={previews[appearance.style][appearance.resolved].accent}
              onclick={() => appearance.setAccent('default')}
            ></button>
            {#each accents as a (a.id)}
              <button
                class="swatch"
                role="radio"
                aria-checked={appearance.accent === a.id}
                aria-label={a.name}
                title={a.name}
                style:--swatch={a[appearance.resolved]}
                onclick={() => appearance.setAccent(a.id)}
              ></button>
            {/each}
          </div>
        </div>

        <div class="row">
          <h4 id="width-label">Page width</h4>
          <div class="segmented" role="radiogroup" aria-labelledby="width-label">
            {#each widths as w (w.id)}
              <button role="radio" aria-checked={appearance.width === w.id} onclick={() => appearance.setWidth(w.id)}>{w.name}</button>
            {/each}
          </div>
        </div>

        <div class="row">
          <h4 id="size-label">Text size</h4>
          <div class="segmented" role="radiogroup" aria-labelledby="size-label">
            {#each sizes as z (z.id)}
              <button role="radio" aria-checked={appearance.textSize === z.id} onclick={() => appearance.setTextSize(z.id)}>{z.name}</button>
            {/each}
          </div>
        </div>
      </section>

      <section data-section="daily" aria-labelledby="daily-title">
        <h3 id="daily-title">Daily notes</h3>
        <p class="lead">
          <b>Today</b> opens a page for the date inside <b>Journal</b>. Pick a template to start each day with the
          same headings or checklist.
        </p>
        <div class="row">
          <h4 id="daily-label">New days start from</h4>
          <select
            class="select"
            aria-labelledby="daily-label"
            disabled={!ws.canEdit}
            value={ws.templates.some((t) => t.id === ws.settings.dailyTemplateId) ? ws.settings.dailyTemplateId : ''}
            onchange={(e) => ws.setSetting('dailyTemplateId', e.currentTarget.value || null)}
          >
            <option value="">A blank page</option>
            {#each ws.templates as t (t.id)}
              <option value={t.id}>{displayTitle(t)}</option>
            {/each}
          </select>
        </div>
      </section>

      {#if ui.folio}
        <section data-section="servers" aria-labelledby="servers-title">
          <h3 id="servers-title">{ui.can.manyServers ? 'Servers and accounts' : 'Account'}</h3>
          <p class="lead">
            {#if !ui.can.manyServers}
              Your notes are on this server. The Folio app for your computer uses the same account.
            {:else}
            Reach your notes from other devices and share them, through a Folio server you or someone you know runs. My Notes stays on this device until you copy or move pages to a server.
            {/if}
          </p>
          {#each accounts as account (account.id)}
            {@const line = describeSync(account.status)}
            <div class="account">
              <span class="account-text">
                <b>{account.serverName}</b>
                <small>{shownServer(account.server).replace(/^https?:\/\//, '')} · {account.user.name || account.user.username}</small>
                <small class="state {line.tone}" title={line.detail}>{account.status.state === 'synced' ? 'Connected' : line.label}</small>
              </span>
              {#if account.status.state === 'signed-out'}
                <button type="button" class="btn" onclick={() => openDialog('sign-in')}>Sign in again</button>
              {:else}
                <button type="button" class="btn" title="Devices, password and people" onclick={() => manage(account)}>Manage…</button>
              {/if}
              <button
                type="button"
                class="btn"
                class:confirm={signingOut === account.id}
                title="Sign out and remove this server's workspaces from this device"
                onclick={() => signOut(account)}
              >
                {signingOut === account.id ? 'Sign out?' : 'Sign out'}
              </button>
            </div>
            {#if signingOut === account.id && sharedCount(account)}
              <p class="hint">
                The copies of {plural(sharedCount(account), 'shared workspace')} leave this device. They stay on the server, so signing
                in again brings them back.
              </p>
            {/if}
          {/each}
          <div class="actions">
            {#if ui.can.manyServers}
              <button type="button" class="btn" onclick={() => openDialog('sign-in')}><Server size={14} />Add a server…</button>
            {/if}
            {#if ui.can.scan}
              <button type="button" class="btn" onclick={scan}><ScanQrCode size={14} />Scan a code…</button>
            {/if}
            <button type="button" class="btn" onclick={() => openDialog('invite')}><Link2 size={14} />Use a link…</button>
            <button type="button" class="btn" onclick={() => openDialog('transfer')}><ArrowLeftRight size={14} />Copy or move pages…</button>
          </div>
        </section>
      {/if}

      <section data-section="files" aria-labelledby="files-title">
        <h3 id="files-title">{ws.shared ? `Files for ${ws.info.name}` : 'Files'}</h3>
        <p class="lead">Your notes are yours. {ui.can.mirror ? 'Keep a live copy as plain files, bring' : 'Bring'} pages in, or take everything out.</p>

        {#if ui.can.mirror}
        <div class="block">
          <h4>Markdown mirror</h4>
          <p class="hint">Keep a plain Markdown copy of every page in a folder, updated as you write. Any notes app can open it.</p>
          {#if mirror?.folder}
            <p class="mirror-state" class:problem={!!mirror.error} role="status">{mirrorLine}</p>
            <p class="path">{mirror.folder}</p>
            {#if mirror.error}
              <p class="warning">{mirror.error}</p>
            {/if}
            {#if mirror.conflicts.length}
              <p class="warning">
                Not written, because a file you made has the same name: {mirror.conflicts.join(', ')}
              </p>
            {/if}
            <div class="actions">
              <button type="button" class="btn" onclick={openMirror}><FolderOpen size={14} />Open folder</button>
              <button type="button" class="btn" disabled={mirrorBusy} onclick={chooseMirror}>Change…</button>
              <button type="button" class="btn" onclick={stopMirror}>Stop</button>
            </div>
          {:else}
            <div class="actions">
              <button type="button" class="btn" disabled={mirrorBusy} onclick={chooseMirror}><FolderSync size={14} />Choose a folder…</button>
            </div>
          {/if}
        </div>
        {/if}

        <div class="block">
          <h4>Import</h4>
          <p class="hint">Bring in a folder of Markdown files. Obsidian vaults work too.</p>
          <div class="actions">
            <button type="button" class="btn" disabled={!ws.canEdit} onclick={() => importFolder(ui)}>
              <FolderInput size={14} />Import a Markdown folder…
            </button>
          </div>
        </div>

        <div class="block">
          <h4>Export all pages</h4>
          <p class="hint">To export or print one page, use its ⋯ menu.</p>
          <div class="actions">
            <button type="button" class="btn" onclick={() => exportWorkspace(ui, 'markdown')}><FileDown size={14} />Markdown</button>
            <button type="button" class="btn" onclick={() => exportWorkspace(ui, 'html')}><FileDown size={14} />HTML</button>
          </div>
        </div>
      </section>

      {#if updates?.enabled}
        <section data-section="updates" aria-labelledby="updates-title">
          <h3 id="updates-title">Updates</h3>
          <label class="check">
            <input type="checkbox" checked={updates.auto} onchange={(e) => updates.setAuto(e.currentTarget.checked)} />
            Check for updates once a day
          </label>
          <div class="actions">
            {#if updates.phase === 'available'}
              <button type="button" class="btn primary" onclick={() => updates.install()}><Download size={14} />{updates.installLabel}</button>
            {:else}
              <button
                type="button"
                class="btn"
                disabled={updates.phase === 'checking' || updates.phase === 'downloading' || updates.phase === 'installing'}
                onclick={() => updates.check()}
              >
                <RefreshCw size={14} />Check for updates
              </button>
            {/if}
            <span class="hint" role="status">{updateLine}</span>
          </div>
        </section>
      {/if}

      <section data-section="help" aria-labelledby="help-title">
        <h3 id="help-title">Help</h3>
        {#if !device.phone}
        <div class="row">
          <div>
            <h4>Keyboard shortcuts</h4>
            <p class="hint">Everything Folio does from the keyboard.</p>
          </div>
          <button type="button" class="btn" onclick={onShowShortcuts}><Keyboard size={14} />Show shortcuts<Keys combo="Ctrl+/" /></button>
        </div>
        {/if}
        <div class="row">
          <div>
            <h4>Search index</h4>
            <p class="hint">
              If search, backlinks, tags or tasks look out of date, rebuilding the index fixes it. Your pages aren’t touched.
            </p>
          </div>
          <button type="button" class="btn" disabled={rebuilding} onclick={rebuildIndex}>
            <RefreshCw size={14} />{rebuilding ? 'Rebuilding…' : 'Rebuild'}
          </button>
        </div>
        {#if info}
          <dl class="about">
            <dt>Version</dt>
            <dd>{info.version}</dd>
            <dt>{ui.can.mirror ? 'Data folder' : 'Notes are kept'}</dt>
            <dd class:path={ui.can.mirror}>{info.dataDir ?? 'In memory (browser preview, nothing is saved)'}</dd>
          </dl>
        {/if}
      </section>
    </div>
  </div>
</div>

<style>
  .scrim {
    position: fixed;
    inset: 0;
    z-index: 60;
    display: grid;
    place-items: center;
    padding: 16px;
    background: var(--scrim);
    animation: scrim-in var(--dur-fast) var(--ease-out);
  }

  .settings {
    position: relative;
    display: grid;
    grid-template-columns: 212px minmax(0, 1fr);
    width: min(860px, 100%);
    height: min(660px, 100%);
    overflow: hidden;
    border: 1px solid var(--line);
    border-radius: var(--radius-lg);
    background: var(--bg);
    box-shadow: var(--shadow);
    font-size: var(--text-md);
    outline: none;
    animation: dialog-in var(--dur) var(--ease-out);
  }

  nav {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-height: 0;
    padding: 20px 10px 14px;
    overflow-y: auto;
    background: var(--side);
  }

  h2 {
    margin: 0 10px 14px;
    font-family: var(--font-title);
    font-size: 19px;
    font-stretch: var(--title-stretch);
    font-weight: var(--h2-weight);
  }

  nav button {
    display: flex;
    align-items: center;
    gap: 10px;
    min-height: 34px;
    padding: 0 10px;
    border: 0;
    border-radius: var(--radius-item);
    background: none;
    color: var(--fg);
    font-size: var(--text-ui);
    text-align: left;
  }

  nav button :global(svg) {
    flex: none;
    color: var(--muted);
  }

  nav button:hover {
    background: var(--side-hover);
  }

  nav button[aria-current='true'] {
    background: var(--bg);
    box-shadow: var(--row-shadow);
    font-weight: 600;
  }

  nav button[aria-current='true'] :global(svg) {
    color: var(--accent);
  }

  .version {
    margin: auto 10px 0;
    padding-top: 12px;
    color: var(--muted);
    font-size: var(--text-sm);
  }

  .close {
    position: absolute;
    top: 12px;
    right: 12px;
    z-index: 1;
    background: var(--bg);
  }

  .content {
    min-height: 0;
    padding: 0 32px;
    overflow-y: auto;
    outline-offset: -3px;
  }

  .content > section {
    padding: 24px 0 30px;
  }

  .content > section + section {
    border-top: 1px solid var(--line);
  }

  h3 {
    margin: 0 44px 0 0;
    font-family: var(--font-title);
    font-size: 21px;
    font-stretch: var(--title-stretch);
    font-weight: var(--h2-weight);
    letter-spacing: var(--title-track);
  }

  h4 {
    margin: 0;
    font-size: var(--text-md);
    font-weight: 600;
  }

  .lead {
    max-width: 62ch;
    margin: 4px 0 18px;
    color: var(--muted);
  }

  .lead b {
    color: var(--fg);
    font-weight: 600;
  }

  .styles {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: 14px;
    margin-bottom: 14px;
  }

  .style {
    display: flex;
    flex-direction: column;
    padding: 0;
    border: 0;
    border-radius: var(--radius);
    background: none;
    text-align: left;
  }

  .style b {
    margin-top: 9px;
    font-weight: 600;
  }

  .style small {
    color: var(--muted);
    font-size: var(--text-sm);
  }

  .style:focus-visible {
    outline-offset: 5px;
  }

  .preview {
    position: relative;
    display: block;
    height: 118px;
    overflow: hidden;
    border-radius: var(--radius);
    background: var(--desk);
    box-shadow: 0 0 0 1px var(--line);
    transition: box-shadow var(--dur-fast) var(--ease-out);
  }

  .style:hover .preview {
    box-shadow: 0 0 0 1px var(--faint);
  }

  .style[aria-checked='true'] .preview {
    box-shadow:
      0 0 0 2px var(--bg),
      0 0 0 4px var(--accent);
  }

  .preview i {
    display: block;
    height: 4px;
    border-radius: 2px;
    background: color-mix(in srgb, var(--ink) 26%, transparent);
  }

  .p-side {
    position: absolute;
    top: 26px;
    left: 9px;
    display: grid;
    gap: 8px;
    width: 23%;
  }

  .p-side i.on {
    background: var(--tint);
  }

  .p-tab {
    position: absolute;
    top: 9px;
    left: calc(23% + 24px);
    width: 44px;
    height: 16px;
    border-radius: var(--corner) var(--corner) 0 0;
    background: var(--sheet);
  }

  .p-sheet {
    position: absolute;
    inset: 22px 7px 7px calc(23% + 18px);
    display: flex;
    flex-direction: column;
    gap: 7px;
    padding: 13px 14px;
    border-radius: var(--corner);
    background: var(--sheet);
  }

  .p-title {
    color: var(--ink);
    font-size: 20px;
    font-weight: 650;
    line-height: 1.1;
  }

  .p-sheet .short {
    width: 62%;
  }

  .row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 24px;
    min-height: 54px;
    padding: 8px 0;
  }

  .row > div:first-child .hint {
    max-width: 46ch;
  }

  .row > .btn {
    flex: none;
  }

  .segmented {
    display: flex;
    gap: 2px;
    padding: 3px;
    border-radius: var(--radius);
    background: var(--hover);
  }

  .segmented button {
    min-width: 74px;
    min-height: 30px;
    padding: 0 12px;
    border: 0;
    border-radius: var(--radius-sm);
    background: none;
    color: var(--muted);
    font-size: var(--text-ui);
  }

  .segmented button:hover {
    color: var(--fg);
  }

  .segmented button[aria-checked='true'] {
    background: var(--active-bg);
    box-shadow: var(--row-shadow);
    color: var(--active-fg);
    font-weight: 600;
  }

  .swatches {
    display: flex;
    flex-wrap: wrap;
    gap: 12px;
  }

  .swatch {
    width: 24px;
    height: 24px;
    padding: 0;
    border: 0;
    border-radius: 50%;
    background: var(--swatch);
    box-shadow: 0 0 0 0 var(--swatch);
    transition: box-shadow var(--dur-fast) var(--ease-out);
  }

  .swatch.default {
    background: conic-gradient(var(--swatch) 0 50%, var(--faint) 0);
  }

  .swatch:hover {
    box-shadow:
      0 0 0 3px var(--bg),
      0 0 0 4px var(--faint);
  }

  .swatch[aria-checked='true'] {
    box-shadow:
      0 0 0 3px var(--bg),
      0 0 0 5px var(--swatch);
  }

  .swatch:focus-visible {
    outline-offset: 7px;
  }

  .select {
    min-width: 220px;
    max-width: 60%;
    min-height: 34px;
    padding: 0 10px;
    border: 1px solid var(--line);
    border-radius: var(--radius-sm);
    background: var(--raised);
  }

  .block {
    padding: 14px 0;
  }

  .block + .block {
    border-top: 1px solid var(--line);
  }

  .hint {
    margin: 2px 0 0;
    color: var(--muted);
    font-size: var(--text-ui);
  }

  .btn {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 7px;
    min-height: 34px;
    padding: 0 13px;
    border: 1px solid var(--line);
    border-radius: var(--radius-sm);
    background: var(--raised);
    font-size: var(--text-ui);
    font-weight: 500;
  }

  .btn:hover:not(:disabled) {
    background: var(--hover);
  }

  .btn:disabled {
    opacity: 0.6;
  }

  .btn.primary {
    border-color: transparent;
    background: var(--accent);
    color: var(--accent-fg);
    font-weight: 600;
  }

  .btn.confirm {
    border-color: var(--tag-rose-fg);
    color: var(--tag-rose-fg);
  }

  .actions {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
    margin-top: 10px;
  }

  .account {
    display: flex;
    align-items: center;
    gap: 8px;
    margin-bottom: 8px;
    padding: 10px 12px 10px 14px;
    border: 1px solid var(--line);
    border-radius: var(--radius);
    background: var(--raised);
  }

  .account-text {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-width: 0;
    line-height: 1.4;
  }

  .account-text small {
    overflow: hidden;
    color: var(--muted);
    font-size: var(--text-sm);
    white-space: nowrap;
    text-overflow: ellipsis;
  }

  .account-text .state.ok {
    color: var(--tag-green-fg);
  }

  .account-text .state.bad {
    color: var(--tag-rose-fg);
  }

  .mirror-state {
    display: flex;
    align-items: center;
    gap: 7px;
    margin: 10px 0 0;
    font-size: var(--text-ui);
  }

  .mirror-state::before {
    content: '';
    width: 7px;
    height: 7px;
    border-radius: 50%;
    background: var(--tag-green-fg);
  }

  .mirror-state.problem::before {
    background: var(--tag-rose-fg);
  }

  .path {
    margin: 2px 0 0;
    font-family: var(--font-mono);
    font-size: var(--text-sm);
    overflow-wrap: anywhere;
  }

  .warning {
    margin: 6px 0 0;
    color: var(--tag-rose-fg);
    font-size: var(--text-ui);
    overflow-wrap: anywhere;
  }

  .check {
    display: flex;
    align-items: center;
    gap: 10px;
    min-height: var(--touch-min);
    margin-top: 8px;
  }

  .check input {
    width: 24px;
    height: 24px;
    margin: 0 -2px 0 -4px;
    accent-color: var(--accent);
  }

  .about {
    display: grid;
    grid-template-columns: max-content minmax(0, 1fr);
    gap: 4px 20px;
    margin: 10px 0 0;
    color: var(--muted);
    font-size: var(--text-ui);
  }

  .about dd {
    margin: 0;
  }

  :global([data-phone]) .scrim {
    padding: 0;
  }

  :global([data-phone]) .settings {
    width: 100%;
    height: 100%;
    padding: var(--safe-top) 0 var(--safe-bottom);
    border: 0;
    border-radius: 0;
  }

  :global([data-phone]) nav {
    flex-wrap: nowrap;
    padding: 58px 8px 6px;
    overflow-x: auto;
    scrollbar-width: none;
  }

  :global([data-phone]) nav h2 {
    position: absolute;
    top: calc(16px + var(--safe-top));
    left: 8px;
  }

  :global([data-phone]) nav button {
    flex: none;
  }

  :global([data-phone]) .close {
    top: calc(8px + var(--safe-top));
    right: 6px;
  }

  :global([data-phone]) .segmented {
    width: 100%;
  }

  :global([data-phone]) .segmented button {
    flex: 1;
    min-width: 0;
  }

  :global([data-phone]) .select {
    width: 100%;
    max-width: none;
  }

  :global([data-touch]) .swatch {
    position: relative;
    width: 32px;
    height: 32px;
  }

  :global([data-touch]) .swatch::after {
    content: '';
    position: absolute;
    inset: -6px;
  }

  @media (max-width: 760px) {
    .scrim {
      padding: 8px;
    }

    .settings {
      grid-template-columns: minmax(0, 1fr);
      grid-template-rows: auto minmax(0, 1fr);
    }

    nav {
      flex-direction: row;
      flex-wrap: wrap;
      padding: 14px 10px 10px;
    }

    nav h2 {
      flex: 1 0 80%;
      margin-bottom: 8px;
    }

    nav button :global(svg),
    .version {
      display: none;
    }

    .close {
      background: none;
    }

    .content {
      padding: 0 18px;
    }

    .styles {
      gap: 10px;
    }

    .style small,
    .p-side {
      display: none;
    }

    .preview {
      height: 88px;
    }

    .p-tab {
      left: 14px;
    }

    .p-sheet {
      left: 7px;
      padding: 11px;
    }

    .row {
      flex-wrap: wrap;
      gap: 8px 24px;
    }
  }
</style>
