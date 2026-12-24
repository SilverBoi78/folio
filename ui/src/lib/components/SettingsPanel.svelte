<script lang="ts">
  import { Check, Download, FolderInput, FolderOpen, FolderSync, Keyboard, Link2, RefreshCw, Server, X } from '@lucide/svelte';
  import { getUpdates } from '../updates.svelte';
  import { onMount } from 'svelte';
  import type { AppearanceStore } from '../appearance.svelte';
  import type { Accent, EditorWidth, Style, TextSize, ThemePreference } from '../appearance';
  import type { AccountInfo, AppInfo, MirrorStatus } from '../backend';
  import { describeSync } from '../sync/status';
  import { message } from '../errors';
  import { exportWorkspace, importFolder, plural } from '../portability';
  import { shownServer } from '../sync/address';
  import { getAppUi } from '../ui.svelte';
  import { displayTitle } from '../workspace/workspace.svelte';

  interface Props {
    appearance: AppearanceStore;
    info: AppInfo | null;
    onClose: () => void;
    onShowShortcuts: () => void;
  }

  let { appearance, info, onClose, onShowShortcuts }: Props = $props();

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

  const previews: Record<Style, Record<'dark' | 'light', [string, string, string]>> = {
    graphite: { dark: ['#121418', '#0d0f12', '#7b98ff'], light: ['#ffffff', '#f5f6f8', '#3157d5'] },
    paper: { dark: ['#1e1c19', '#191714', '#8cc0ae'], light: ['#fbf9f4', '#f3f0e8', '#2f5d50'] },
    soft: { dark: ['#1b1a22', '#211f2b', '#b3a1ff'], light: ['#ffffff', '#f6f3fb', '#6d4fd8'] },
  };

  const ui = getAppUi();
  const ws = ui.workspace;
  const backend = ws.backend;
  let panel: HTMLElement;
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
        return `Folio ${updates.found?.version} is ready to install.`;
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
    panel.querySelector<HTMLElement>('[aria-checked="true"]')?.focus();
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

  function openDialog(kind: 'sign-in' | 'invite') {
    onClose();
    ui.dialog = { kind };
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

  function onKeydown(e: KeyboardEvent) {
    if (e.key === 'Escape') {
      e.stopPropagation();
      onClose();
    }
  }
</script>

<svelte:window onkeydown={onKeydown} />

<button class="backdrop" aria-label="Close settings" tabindex="-1" onclick={onClose}></button>

<div class="panel" role="dialog" aria-labelledby="settings-title" bind:this={panel}>
  <header>
    <h2 id="settings-title">Settings</h2>
    <button class="icon-btn" aria-label="Close" onclick={onClose}><X size={16} /></button>
  </header>
  {#if ui.folio}
    <p class="group">Servers and accounts</p>
    <section aria-label="Servers and accounts">
      {#each accounts as account (account.id)}
        {@const line = describeSync(account.status)}
        <div class="account">
          <span class="account-text">
            <b>{account.serverName}</b>
            <small>{shownServer(account.server).replace(/^https?:\/\//, '')} · {account.user.name || account.user.username}</small>
            <small class="state {line.tone}" title={line.detail}>{account.status.state === 'synced' ? 'Connected' : line.label}</small>
          </span>
          {#if account.status.state === 'signed-out'}
            <button type="button" onclick={() => openDialog('sign-in')}>Sign in again</button>
          {/if}
          <button
            type="button"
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
      {:else}
        <p class="hint">
          Share workspaces with friends through a Folio server you or someone you know runs. Your own notes stay on this device.
        </p>
      {/each}
      <div class="actions">
        <button type="button" onclick={() => openDialog('sign-in')}><Server size={14} />Add a server…</button>
        <button type="button" onclick={() => openDialog('invite')}><Link2 size={14} />Join with an invite link…</button>
      </div>
    </section>
  {/if}

  <p class="group" class:files={!!ui.folio}>Appearance</p>

  <h3 id="style-label">Style</h3>
  <div class="styles" role="radiogroup" aria-labelledby="style-label">
    {#each styles as s (s.id)}
      {@const [bg, side, accent] = previews[s.id][appearance.resolved]}
      <button
        class="style"
        role="radio"
        aria-checked={appearance.style === s.id}
        onclick={() => appearance.setStyle(s.id)}
      >
        <span class="preview" style:background={bg} aria-hidden="true">
          <span class="preview-side" style:background={side}></span>
          <span class="preview-line" style:background={accent}></span>
        </span>
        <span class="style-text">
          <b>{s.name}</b>
          <small>{s.blurb}</small>
        </span>
        {#if appearance.style === s.id}<Check size={16} />{/if}
      </button>
    {/each}
  </div>

  <h3 id="theme-label">Theme</h3>
  <div class="segmented" role="radiogroup" aria-labelledby="theme-label">
    {#each themes as t (t.id)}
      <button role="radio" aria-checked={appearance.theme === t.id} onclick={() => appearance.setTheme(t.id)}>
        {t.name}
      </button>
    {/each}
  </div>

  <h3 id="accent-label">Accent color</h3>
  <div class="swatches" role="radiogroup" aria-labelledby="accent-label">
    <button
      class="swatch default"
      role="radio"
      aria-checked={appearance.accent === 'default'}
      aria-label="Style default"
      title="Style default"
      style:--swatch={previews[appearance.style][appearance.resolved][2]}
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

  <h3 id="width-label">Page width</h3>
  <div class="segmented" role="radiogroup" aria-labelledby="width-label">
    {#each widths as w (w.id)}
      <button role="radio" aria-checked={appearance.width === w.id} onclick={() => appearance.setWidth(w.id)}>
        {w.name}
      </button>
    {/each}
  </div>

  <h3 id="size-label">Text size</h3>
  <div class="segmented" role="radiogroup" aria-labelledby="size-label">
    {#each sizes as z (z.id)}
      <button role="radio" aria-checked={appearance.textSize === z.id} onclick={() => appearance.setTextSize(z.id)}>
        {z.name}
      </button>
    {/each}
  </div>

  <p class="note">Saved on this computer only, so everyone you share notes with can pick their own look.</p>

  <p class="group files">Daily notes</p>

  <h3 id="daily-label">New days start from</h3>
  <section aria-labelledby="daily-label">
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
    <p class="hint">
      <b>Today</b> in the sidebar (<kbd>Ctrl</kbd> <kbd>J</kbd>) opens a page for the date inside <b>Journal</b>. Pick a
      template to start each day with the same headings or checklist.
    </p>
  </section>

  <p class="group files">{ws.shared ? `Files for ${ws.info.name}` : 'Your files'}</p>

  <h3 id="mirror-label">Markdown mirror</h3>
  <section aria-labelledby="mirror-label">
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
        <button type="button" onclick={openMirror}><FolderOpen size={14} />Open folder</button>
        <button type="button" disabled={mirrorBusy} onclick={chooseMirror}>Change…</button>
        <button type="button" onclick={stopMirror}>Stop</button>
      </div>
    {:else}
      <div class="actions">
        <button type="button" class="wide" disabled={mirrorBusy} onclick={chooseMirror}>
          <FolderSync size={14} />Choose a folder…
        </button>
      </div>
    {/if}
  </section>

  <h3 id="transfer-label">Import and export</h3>
  <section aria-labelledby="transfer-label">
    <div class="actions">
      <button type="button" class="wide" disabled={!ws.canEdit} onclick={() => importFolder(ui)}>
        <FolderInput size={14} />Import a Markdown folder…
      </button>
    </div>
    <div class="actions export">
      <span>Export all pages as</span>
      <button type="button" onclick={() => exportWorkspace(ui, 'markdown')}>Markdown</button>
      <button type="button" onclick={() => exportWorkspace(ui, 'html')}>HTML</button>
    </div>
    <p class="hint">Obsidian vaults import too. To export or print one page, use its ⋯ menu.</p>
  </section>

  {#if updates?.enabled}
    <h3 id="updates-label">Updates</h3>
    <section aria-labelledby="updates-label">
      <label class="check">
        <input type="checkbox" checked={updates.auto} onchange={(e) => updates.setAuto(e.currentTarget.checked)} />
        Check for updates once a day
      </label>
      <div class="actions">
        {#if updates.phase === 'available'}
          <button type="button" class="wide" onclick={() => updates.install()}><Download size={14} />Restart and update</button>
        {:else}
          <button type="button" class="wide" disabled={updates.phase === 'checking' || updates.phase === 'downloading' || updates.phase === 'installing'} onclick={() => updates.check()}>
            <RefreshCw size={14} />Check for updates
          </button>
        {/if}
      </div>
      <p class="hint" role="status">{updateLine}</p>
    </section>
  {/if}

  <h3 id="help-label">Help</h3>
  <section aria-labelledby="help-label">
    <div class="actions">
      <button type="button" class="wide" onclick={onShowShortcuts}><Keyboard size={14} />Keyboard shortcuts<kbd>Ctrl /</kbd></button>
      <button type="button" class="wide" disabled={rebuilding} onclick={rebuildIndex}>
        <RefreshCw size={14} />{rebuilding ? 'Rebuilding the search index…' : 'Rebuild the search index'}
      </button>
    </div>
    <p class="hint">If search, backlinks, tags or tasks look out of date, rebuilding the index fixes it. Your pages aren’t touched.</p>
  </section>

  {#if info}
    <dl class="about">
      <dt>Version</dt>
      <dd>{info.version}</dd>
      <dt>Data folder</dt>
      <dd class="path">{info.dataDir ?? 'In memory (browser preview, nothing is saved)'}</dd>
    </dl>
  {/if}
</div>

<style>
  .account {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 8px 0;
  }

  .account-text {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-width: 0;
    line-height: 1.35;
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

  .account > button {
    flex: none;
    min-height: var(--touch-min);
    padding: 0 10px;
    border: 1px solid var(--line);
    border-radius: var(--radius-sm);
    background: none;
    color: var(--fg);
  }

  .account > button:hover {
    background: var(--hover);
  }

  .account > button.confirm {
    border-color: var(--tag-rose-fg);
    color: var(--tag-rose-fg);
  }

  .backdrop {
    position: fixed;
    inset: 0;
    z-index: 30;
    border: 0;
    padding: 0;
    background: transparent;
  }

  .panel {
    max-height: calc(100vh - var(--topbar-height) - 16px);
    overflow-y: auto;
    position: fixed;
    top: calc(var(--topbar-height) + 4px);
    right: 12px;
    z-index: 31;
    width: min(340px, calc(100vw - 24px));
    padding: var(--space-4);
    border: 1px solid var(--line);
    border-radius: var(--radius-lg);
    background: var(--raised);
    box-shadow: var(--shadow);
    font-size: var(--text-ui);
    animation: pop var(--dur-fast) var(--ease);
  }

  @keyframes pop {
    from {
      opacity: 0;
      transform: translateY(-4px);
    }
  }

  header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    margin: -4px -4px var(--space-2) 0;
  }

  h2 {
    margin: 0;
    font-size: var(--text-lg);
    font-weight: 600;
  }

  .group {
    margin: 0;
    color: var(--fg);
    font-weight: 600;
  }

  .swatches {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }

  .swatch {
    width: 30px;
    height: 30px;
    padding: 0;
    border: 2px solid transparent;
    border-radius: 50%;
    background: var(--swatch);
    box-shadow: inset 0 0 0 3px var(--raised);
  }

  .swatch.default {
    background: conic-gradient(var(--swatch) 0 50%, var(--line) 0);
  }

  .swatch[aria-checked='true'] {
    border-color: var(--swatch);
  }

  .about {
    display: grid;
    grid-template-columns: max-content minmax(0, 1fr);
    gap: 2px var(--space-3);
    margin: var(--space-3) 0 0;
    padding-top: var(--space-3);
    border-top: 1px solid var(--line);
    color: var(--muted);
    font-size: var(--text-sm);
  }

  .about dd {
    margin: 0;
  }

  .path {
    font-family: var(--font-mono);
    font-size: var(--text-xs);
    overflow-wrap: anywhere;
  }

  h3 {
    margin: var(--space-4) 0 var(--space-2);
    color: var(--muted);
    font-size: var(--text-sm);
    font-weight: 600;
  }

  .styles {
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
  }

  .style {
    display: flex;
    align-items: center;
    gap: var(--space-3);
    padding: var(--space-2);
    border: 1px solid transparent;
    border-radius: var(--radius);
    background: none;
    text-align: left;
  }

  .style:hover {
    background: var(--hover);
  }

  .style[aria-checked='true'] {
    border-color: var(--accent);
    background: var(--accent-soft);
  }

  .style :global(svg) {
    margin-left: auto;
    color: var(--accent);
  }

  .preview {
    position: relative;
    flex: none;
    width: 52px;
    height: 36px;
    overflow: hidden;
    border: 1px solid var(--line);
    border-radius: var(--radius-sm);
  }

  .preview-side {
    position: absolute;
    inset: 0 auto 0 0;
    width: 16px;
  }

  .preview-line {
    position: absolute;
    top: 12px;
    left: 22px;
    width: 22px;
    height: 4px;
    border-radius: 2px;
  }

  .style-text {
    display: flex;
    flex-direction: column;
    line-height: 1.3;
  }

  .style-text b {
    font-weight: 600;
  }

  .style-text small {
    color: var(--muted);
    font-size: var(--text-sm);
  }

  .segmented {
    display: flex;
    gap: 2px;
    padding: 3px;
    border: 1px solid var(--line);
    border-radius: var(--radius);
    background: var(--bg);
  }

  .segmented button {
    flex: 1;
    min-height: 30px;
    border: 0;
    border-radius: var(--radius-sm);
    background: none;
    color: var(--muted);
  }

  .segmented button:hover {
    color: var(--fg);
  }

  .segmented button[aria-checked='true'] {
    background: var(--active-bg);
    color: var(--active-fg);
    font-weight: 600;
  }

  .note {
    margin: var(--space-4) 0 0;
    color: var(--muted);
    font-size: var(--text-sm);
  }

  .group.files {
    margin-top: var(--space-5);
    padding-top: var(--space-4);
    border-top: 1px solid var(--line);
  }

  .select {
    width: 100%;
    min-height: var(--touch-min);
    margin-bottom: var(--space-2);
    padding: 0 8px;
    border: 1px solid var(--line);
    border-radius: var(--radius-sm);
    background: var(--bg);
  }

  .hint {
    margin: 0 0 var(--space-2);
    color: var(--muted);
    font-size: var(--text-sm);
  }

  .mirror-state {
    display: flex;
    align-items: center;
    gap: 6px;
    margin: 0;
    font-size: var(--text-sm);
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

  .warning {
    margin: var(--space-1) 0 0;
    color: var(--tag-rose-fg);
    font-size: var(--text-sm);
    overflow-wrap: anywhere;
  }

  .check {
    display: flex;
    align-items: center;
    gap: 10px;
    min-height: var(--touch-min);
    margin-top: var(--space-1);
  }

  .check input {
    width: 24px;
    height: 24px;
    margin: 0 -4px;
    accent-color: var(--accent);
  }

  .actions {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--space-2);
    margin-top: var(--space-2);
  }

  .actions button {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 6px;
    min-height: var(--touch-min);
    padding: 0 12px;
    border: 1px solid var(--line);
    border-radius: var(--radius-sm);
    background: var(--bg);
  }

  .actions button:hover:not(:disabled) {
    background: var(--hover);
  }

  .actions button:disabled {
    opacity: 0.6;
  }

  .actions .wide {
    flex: 1;
  }

  .actions.export span {
    flex: 1 0 100%;
    color: var(--muted);
    font-size: var(--text-sm);
  }

  .actions.export button {
    flex: 1;
  }
</style>
