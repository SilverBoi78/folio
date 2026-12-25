<script lang="ts">
  import { ArrowLeftRight, Cloud, KeyRound, Link2, LoaderCircle, ScanQrCode, ShieldCheck, Smartphone, Users } from '@lucide/svelte';
  import { onMount } from 'svelte';
  import type { AccountInfo, InviteDetails, ServerCheck } from '../backend';
  import { message } from '../errors';
  import { isFolioLink, isPinned, scannedLink, shownServer } from '../sync/address';
  import { getAppUi, type Dialog } from '../ui.svelte';
  import CodeScanner from './CodeScanner.svelte';
  import Modal from './Modal.svelte';

  interface Props {
    dialog: Extract<Dialog, { kind: 'sign-in' | 'invite' | 'new-workspace' }>;
    onClose: () => void;
  }

  let { dialog, onClose }: Props = $props();
  const ui = getAppUi();
  const folio = ui.folio;

  type Step =
    | { kind: 'server' }
    | { kind: 'sign-in'; server: ServerCheck }
    | { kind: 'sign-up'; server: ServerCheck }
    | { kind: 'signed-in'; account: AccountInfo }
    | { kind: 'invite-link' }
    | { kind: 'scan' }
    | { kind: 'invite'; link: string; details: InviteDetails; mode: 'new' | 'existing' }
    | { kind: 'new-workspace' };

  // svelte-ignore state_referenced_locally
  let step = $state<Step>(
    dialog.kind === 'sign-in' ? { kind: 'server' } : dialog.kind === 'invite' ? { kind: dialog.scan ? 'scan' : 'invite-link' } : { kind: 'new-workspace' },
  );
  let busy = $state(false);
  let error = $state<string | null>(null);
  let address = $state('');
  // svelte-ignore state_referenced_locally
  let link = $state(dialog.kind === 'invite' ? (dialog.link ?? '') : '');
  let username = $state('');
  let name = $state('');
  let password = $state('');
  let workspaceName = $state('');
  let accounts = $state.raw<AccountInfo[]>([]);
  let accountId = $state('');

  const title = $derived.by(() => {
    switch (step.kind) {
      case 'server':
        return 'Add a server';
      case 'sign-in':
        return `Sign in to ${step.server.name}`;
      case 'sign-up':
        return `Make an account on ${step.server.name}`;
      case 'signed-in':
        return "You're signed in";
      case 'invite-link':
        return 'Use a link';
      case 'scan':
        return 'Scan a code';
      case 'invite':
        return step.details.kind === 'device'
          ? 'Sign in on this device'
          : step.details.kind === 'reset'
            ? 'Choose a new password'
            : step.details.workspace
              ? 'Join a shared workspace'
              : 'Make an account';
      case 'new-workspace':
        return 'New shared workspace';
    }
  });

  onMount(() => {
    if (link) readLink();
  });

  $effect(() => {
    if (step.kind !== 'new-workspace' || !folio) return;
    folio
      .accounts()
      .then((list) => {
        accounts = list;
        accountId ||= list.find((a) => a.status.state !== 'signed-out')?.id ?? list[0]?.id ?? '';
      })
      .catch(() => (accounts = []));
  });

  async function attempt(work: () => Promise<void>) {
    if (busy) return;
    busy = true;
    error = null;
    try {
      await work();
    } catch (e) {
      error = message(e);
    } finally {
      busy = false;
    }
  }

  function checkServer(e: SubmitEvent) {
    e.preventDefault();
    if (isFolioLink(address)) {
      link = address;
      readLink();
      return;
    }
    void attempt(async () => {
      const server = await folio!.checkServer(address);
      step = { kind: 'sign-in', server };
    });
  }

  function signIn(e: SubmitEvent) {
    e.preventDefault();
    if (step.kind !== 'sign-in') return;
    const server = step.server.server;
    void attempt(async () => {
      const account = await folio!.signIn(server, username, password);
      password = '';
      step = { kind: 'signed-in', account };
    });
  }

  function signUp(e: SubmitEvent) {
    e.preventDefault();
    if (step.kind !== 'sign-up') return;
    const server = step.server.server;
    void attempt(async () => {
      const account = await folio!.signUp(server, { username, name, password });
      password = '';
      step = { kind: 'signed-in', account };
    });
  }

  function readLink(e?: SubmitEvent) {
    e?.preventDefault();
    void attempt(async () => {
      const details = await folio!.inviteDetails(link);
      step = { kind: 'invite', link: link.trim(), details, mode: 'new' };
    });
  }

  function onCode(text: string): boolean {
    const found = scannedLink(text);
    if (!found) return false;
    link = found;
    step = { kind: 'invite-link' };
    readLink();
    return true;
  }

  function acceptForUser(e?: SubmitEvent) {
    e?.preventDefault();
    if (step.kind !== 'invite') return;
    const { details, link: signInLink } = step;
    void attempt(async () => {
      const { accountId: id } = await folio!.acceptInvite(signInLink, details.kind === 'reset' ? { password } : { device: true });
      password = '';
      await finishSignIn(id);
    });
  }

  async function finishSignIn(id: string) {
    const account = (await folio!.accounts()).find((a) => a.id === id);
    if (account) step = { kind: 'signed-in', account };
    else onClose();
  }

  function bringNotes() {
    const from = ui.workspaces.find((w) => w.kind === 'local')?.id;
    ui.dialog = { kind: 'transfer', from };
  }

  function accept(e?: SubmitEvent) {
    e?.preventDefault();
    if (step.kind !== 'invite') return;
    const { details, link: invite, mode } = step;
    void attempt(async () => {
      let account = details.accountId;
      if (!account && mode === 'existing') {
        account = (await folio!.signIn(details.server, username, password)).id;
      }
      const accepted = await folio!.acceptInvite(
        invite,
        account ? { accountId: account } : { account: { username, name, password } },
      );
      password = '';
      if (accepted.workspaceId) await openWorkspace(accepted.workspaceId);
      else await finishSignIn(accepted.accountId);
    });
  }

  function createWorkspace(e: SubmitEvent) {
    e.preventDefault();
    void attempt(async () => {
      const id = await folio!.createWorkspace(accountId, workspaceName.trim());
      await openWorkspace(id);
    });
  }

  async function openWorkspace(id: string) {
    onClose();
    await ui.switchTo(id);
  }

  function roleWords(role: string | null): string {
    return role === 'viewer' ? 'view' : 'edit';
  }

  function accountWorkspaces(account: AccountInfo) {
    return ui.workspaces.filter((w) => w.accountId === account.id);
  }
</script>

<Modal {title} {onClose} step={step.kind}>
  {#if !folio}
    <p>Shared workspaces aren't available here.</p>
  {:else if step.kind === 'server'}
    <form onsubmit={checkServer}>
      <p>
        A Folio server keeps shared workspaces in sync between you and the people you invite. Whoever runs it can tell you its
        address.
      </p>
      <label>
        Server address
        <input bind:value={address} placeholder="notes.example.com" autocomplete="url" inputmode="url" autocapitalize="none" spellcheck="false" />
      </label>
      {#if error}<p class="error" role="alert">{error}</p>{/if}
      {#if ui.can.scan}
        <button type="button" class="secondary scan" onclick={() => (step = { kind: 'scan' })}><ScanQrCode size={17} />Scan a code instead</button>
        <p class="hint">On a device that’s signed in: <b>Settings › Servers and accounts › Manage… › Add a device</b>.</p>
      {/if}
      <div class="actions">
        <button type="button" class="link" onclick={() => (step = { kind: 'invite-link' })}>I have a link</button>
        <button class="primary" disabled={busy || !address.trim()}>
          {#if busy}<LoaderCircle size={15} />{/if}Continue
        </button>
      </div>
    </form>
  {:else if step.kind === 'sign-in'}
    <form onsubmit={signIn}>
      <p>{shownServer(step.server.server)}</p>
      {#if isPinned(step.server.server)}
        <p class="pinned"><ShieldCheck size={15} />Checked against the fingerprint of its own certificate.</p>
      {/if}
      <label>Username <input bind:value={username} autocomplete="username" autocapitalize="none" spellcheck="false" /></label>
      <label>Password <input type="password" bind:value={password} autocomplete="current-password" /></label>
      {#if error}<p class="error" role="alert">{error}</p>{/if}
      <div class="actions">
        {#if step.server.openSignup}
          <button type="button" class="link" onclick={() => step.kind === 'sign-in' && (step = { kind: 'sign-up', server: step.server })}
            >Make an account instead</button
          >
        {/if}
        <button class="primary" disabled={busy || !username.trim() || !password}>
          {#if busy}<LoaderCircle size={15} />{/if}Sign in
        </button>
      </div>
    </form>
  {:else if step.kind === 'sign-up'}
    <form onsubmit={signUp}>
      <p>{shownServer(step.server.server)}</p>
      {#if isPinned(step.server.server)}
        <p class="pinned"><ShieldCheck size={15} />Checked against the fingerprint of its own certificate.</p>
      {/if}
      <label>Username <input bind:value={username} autocomplete="username" autocapitalize="none" spellcheck="false" /></label>
      <label>Your name <input bind:value={name} autocomplete="name" placeholder="Shown to people you share with" /></label>
      <label>Password <input type="password" bind:value={password} autocomplete="new-password" /></label>
      {#if error}<p class="error" role="alert">{error}</p>{/if}
      <div class="actions">
        <button type="button" class="link" onclick={() => step.kind === 'sign-up' && (step = { kind: 'sign-in', server: step.server })}
          >I already have an account</button
        >
        <button class="primary" disabled={busy || !username.trim() || !password}>
          {#if busy}<LoaderCircle size={15} />{/if}Make account
        </button>
      </div>
    </form>
  {:else if step.kind === 'signed-in'}
    {@const mine = accountWorkspaces(step.account)}
    <p>
      Signed in to <b>{step.account.serverName}</b> as <b>{step.account.user.name || step.account.user.username}</b>.
      {#if !step.account.remembered}Folio couldn't save your sign-in in the system keychain, so you'll need to sign in again next time.{/if}
    </p>
    {#if mine.length}
      <p>Your shared workspaces:</p>
      <div class="choices">
        {#each mine as w (w.id)}
          <button class="secondary choice" onclick={() => openWorkspace(w.id)}><Cloud size={15} />{w.name}</button>
        {/each}
      </div>
    {:else}
      <p>You're not in any workspaces on this server yet. Make one, or ask someone for an invite link.</p>
    {/if}
    {#if ui.can.privateNotes}
      <div class="card bring">
        <b>Bring your notes along?</b>
        <span class="hint">My Notes is only on this device. Copy or move any of it to the server to have it everywhere.</span>
        <button class="secondary" onclick={bringNotes}><ArrowLeftRight size={15} />Choose what to bring</button>
      </div>
    {/if}
    <div class="actions">
      <button class="link" onclick={() => (step = { kind: 'new-workspace' })}>New shared workspace</button>
      <button class="primary" data-autofocus onclick={onClose}>Done</button>
    </div>
  {:else if step.kind === 'invite-link'}
    <form onsubmit={readLink}>
      <p>Paste the link you were sent, or one you made with <b>Add a device</b> on your other device.</p>
      <label>
        Link
        <input bind:value={link} inputmode="url" autocapitalize="none" placeholder="https://notes.example.com/invite/…" spellcheck="false" />
      </label>
      {#if error}<p class="error" role="alert">{error}</p>{/if}
      <div class="actions">
        {#if ui.can.scan}
          <button type="button" class="secondary" onclick={() => (step = { kind: 'scan' })}><ScanQrCode size={15} />Scan a code</button>
        {/if}
        <button class="primary" disabled={busy || !link.trim()}>
          {#if busy}<LoaderCircle size={15} />{/if}Continue
        </button>
      </div>
    </form>
  {:else if step.kind === 'scan'}
    <CodeScanner {onCode} />
    <div class="actions">
      <button type="button" class="link" onclick={() => (step = { kind: 'invite-link' })}>Paste a link instead</button>
    </div>
  {:else if step.kind === 'invite' && step.details.user}
    {@const d = step.details}
    <div class="card">
      <span>{#if d.kind === 'reset'}<KeyRound size={15} />{:else}<Smartphone size={15} />{/if} <b>{d.user?.name}</b></span>
      <span class="hint">{d.user?.username} on {shownServer(d.server)}</span>
    </div>
    <form onsubmit={acceptForUser}>
      {#if d.kind === 'reset'}
        <label>New password <input type="password" bind:value={password} autocomplete="new-password" minlength="8" /></label>
        <p class="hint">At least 8 characters. Your other devices will need it too.</p>
      {:else}
        <p>This signs you in here. Your workspaces on that server will show up on this device.</p>
      {/if}
      {#if error}<p class="error" role="alert">{error}</p>{/if}
      <div class="actions">
        <button class="primary" data-autofocus disabled={busy || (d.kind === 'reset' && password.length < 8)}>
          {#if busy}<LoaderCircle size={15} />{/if}{d.kind === 'reset' ? 'Save and sign in' : 'Sign in'}
        </button>
      </div>
    </form>
  {:else if step.kind === 'invite'}
    {@const d = step.details}
    <div class="card">
      <span><Users size={15} /> <b>{d.workspace?.name ?? d.serverName}</b></span>
      <span class="hint">
        {#if d.workspace}{d.invitedBy ?? 'Someone'} invited you to {roleWords(d.role)} this workspace on {d.serverName}.{:else}An invite to make an account on {d.serverName}.{/if}
      </span>
    </div>
    {#if d.alreadyMember && d.workspace}
      <p>You're already in this workspace.</p>
      <div class="actions">
        <button class="primary" onclick={() => d.workspace && openWorkspace(d.workspace.id)}>Open it</button>
      </div>
    {:else if d.accountId}
      {#if error}<p class="error" role="alert">{error}</p>{/if}
      <div class="actions">
        <button class="primary" data-autofocus disabled={busy} onclick={() => accept()}>
          {#if busy}<LoaderCircle size={15} />{/if}Join
        </button>
      </div>
    {:else}
      <div class="tabs" role="tablist" aria-label="How to join">
        <button
          role="tab"
          aria-selected={step.mode === 'new'}
          onclick={() => step.kind === 'invite' && (step = { ...step, mode: 'new' })}>Make an account</button
        >
        <button
          role="tab"
          aria-selected={step.mode === 'existing'}
          onclick={() => step.kind === 'invite' && (step = { ...step, mode: 'existing' })}>I have an account</button
        >
      </div>
      <form onsubmit={accept}>
        <label>Username <input bind:value={username} autocomplete="username" autocapitalize="none" spellcheck="false" /></label>
        {#if step.mode === 'new'}
          <label>Your name <input bind:value={name} autocomplete="name" placeholder="Shown to people you share with" /></label>
        {/if}
        <label
          >Password <input
            type="password"
            bind:value={password}
            autocomplete={step.mode === 'new' ? 'new-password' : 'current-password'}
          /></label
        >
        {#if error}<p class="error" role="alert">{error}</p>{/if}
        <div class="actions">
          <button class="primary" disabled={busy || !username.trim() || !password}>
            {#if busy}<LoaderCircle size={15} />{/if}Join
          </button>
        </div>
      </form>
    {/if}
  {:else if step.kind === 'new-workspace'}
    {#if accounts.length}
      <form onsubmit={createWorkspace}>
        <p>Everyone you invite sees the same pages and edits them with you in real time.</p>
        <label>Name <input bind:value={workspaceName} placeholder="Trip planning" /></label>
        {#if accounts.length > 1}
          <label>
            Server
            <select bind:value={accountId}>
              {#each accounts as a (a.id)}
                <option value={a.id}>{a.serverName} ({a.user.username})</option>
              {/each}
            </select>
          </label>
        {/if}
        {#if error}<p class="error" role="alert">{error}</p>{/if}
        <div class="actions">
          <button class="primary" disabled={busy || !workspaceName.trim() || !accountId}>
            {#if busy}<LoaderCircle size={15} />{/if}Create
          </button>
        </div>
      </form>
    {:else}
      <p>Shared workspaces live on a Folio server. Add one first, or use an invite link.</p>
      <div class="actions">
        <button class="secondary" onclick={() => (step = { kind: 'invite-link' })}><Link2 size={15} />Use a link</button>
        <button class="primary" onclick={() => (step = { kind: 'server' })}>Add a server</button>
      </div>
    {/if}
  {/if}
</Modal>

<style>
  form {
    display: flex;
    flex-direction: column;
    gap: 14px;
  }

  .pinned {
    display: flex;
    align-items: center;
    gap: 6px;
    margin-top: -8px;
    color: var(--muted);
    font-size: 0.875em;
  }

  .scan {
    align-self: stretch;
  }

  .scan + .hint {
    margin-top: -6px;
  }

  .choices {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .choice {
    justify-content: flex-start;
  }

  .bring {
    align-items: flex-start;
    gap: 8px;
  }

  .card span {
    display: inline-flex;
    align-items: center;
    gap: 6px;
  }

  .tabs {
    display: flex;
    gap: 4px;
    padding: 3px;
    border-radius: var(--radius-sm);
    background: var(--hover);
  }

  .tabs button {
    flex: 1;
    min-height: 30px;
    border: 0;
    border-radius: var(--radius-sm);
    background: none;
    color: var(--muted);
    font-weight: 500;
  }

  .tabs button[aria-selected='true'] {
    background: var(--active-bg);
    color: var(--active-fg);
    box-shadow: var(--row-shadow);
  }
</style>
