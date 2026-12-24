<script lang="ts">
  import { AppWindow, KeyRound, LoaderCircle, Smartphone, Users } from '@lucide/svelte';
  import { onMount } from 'svelte';
  import type { AcceptAs, InviteDetails, ServerCheck, WebSession } from '../backend';
  import { message } from '../errors';

  interface Props {
    session: WebSession;
    ended: boolean;
    onSignedIn: () => Promise<void>;
  }

  let { session, ended, onSignedIn }: Props = $props();

  let server = $state.raw<ServerCheck | null>(null);
  let invite = $state.raw<InviteDetails | null>(null);
  let link = $state<string | null>(null);
  let mode = $state<'existing' | 'new'>('existing');
  let username = $state('');
  let name = $state('');
  let password = $state('');
  let keep = $state(false);
  let busy = $state(false);
  let error = $state<string | null>(null);

  let needsPassword = $derived(invite?.kind !== 'device');
  let making = $derived(mode === 'new' && invite?.kind !== 'device' && invite?.kind !== 'reset');
  let ready = $derived(
    !busy && (invite?.user ? !needsPassword || password.length >= 8 : !!username.trim() && password.length >= (making ? 8 : 1)),
  );
  let heading = $derived.by(() => {
    if (!invite) return making ? 'Make an account' : 'Sign in to Folio';
    if (invite.kind === 'reset') return `New password for ${invite.user?.name}`;
    if (invite.kind === 'device') return `Sign in as ${invite.user?.name}`;
    return invite.workspace ? `Join ${invite.workspace.name}` : 'Make an account';
  });

  onMount(() => {
    void session
      .server()
      .then((s) => (server = s))
      .catch(() => {});
    link = session.link();
    if (link) void readLink(link);
  });

  async function readLink(value: string) {
    try {
      invite = await session.openLink(value);
      if (invite.kind === 'join') mode = 'new';
    } catch (e) {
      link = null;
      error = message(e);
    }
  }

  async function submit(e: SubmitEvent) {
    e.preventDefault();
    if (!ready) return;
    busy = true;
    error = null;
    try {
      const account = { username, name, password };
      if (link && invite?.user) {
        const as: AcceptAs = invite.kind === 'reset' ? { password } : { device: true };
        await session.useLink(link, as, keep);
      } else if (link && making) await session.useLink(link, { account }, keep);
      else if (making) await session.signUp(account, keep);
      else await session.signIn(username, password, keep, link);
      password = '';
      await onSignedIn();
    } catch (e) {
      error = message(e);
    } finally {
      busy = false;
    }
  }
</script>

<main class="gate">
  <form onsubmit={submit} aria-labelledby="sign-in-title">
    <img src="/icon-192.png" alt="" width="44" height="44" />
    <h1 id="sign-in-title">{heading}</h1>
    {#if ended}<p class="note" role="status">Your sign-in has ended. Sign in again to go on.</p>{/if}
    {#if invite?.workspace}
      <p class="lead">
        <Users size={15} />{invite.invitedBy ?? 'Someone'} invited you to {invite.role === 'viewer' ? 'view' : 'edit'} it.
      </p>
    {:else if invite?.kind === 'reset'}
      <p class="lead"><KeyRound size={15} />{invite.user?.username} on {invite.serverName}</p>
    {:else if invite?.kind === 'device'}
      <p class="lead"><Smartphone size={15} />{invite.user?.username} on {invite.serverName}</p>
    {:else if server}
      <p class="lead">{server.name}</p>
    {/if}

    {#if !invite?.user}
      <label>
        Username
        <!-- svelte-ignore a11y_autofocus -->
        <input bind:value={username} autocomplete="username" autocapitalize="none" spellcheck="false" autofocus />
      </label>
      {#if making}
        <label>Your name <input bind:value={name} autocomplete="name" placeholder="Shown to people you share with" /></label>
      {/if}
    {/if}
    {#if needsPassword}
      <label>
        {invite?.kind === 'reset' ? 'New password' : 'Password'}
        <input
          type="password"
          bind:value={password}
          autocomplete={making || invite?.kind === 'reset' ? 'new-password' : 'current-password'}
          minlength={making || invite?.kind === 'reset' ? 8 : undefined}
        />
      </label>
    {/if}
    <label class="check">
      <input type="checkbox" bind:checked={keep} />
      <span><b>Keep my notes on this device</b><small>Opens faster and works offline. Leave it off on a shared computer.</small></span>
    </label>

    {#if error}<p class="error" role="alert">{error}</p>{/if}
    <button class="primary" disabled={!ready}>
      {#if busy}<LoaderCircle size={16} />{/if}{invite?.kind === 'reset'
        ? 'Save and sign in'
        : invite?.kind === 'join'
          ? 'Join'
          : making
            ? 'Make account'
            : 'Sign in'}
    </button>

    <div class="more">
      {#if !invite?.user && (invite || server?.openSignup)}
        <button type="button" class="link" onclick={() => (mode = making ? 'existing' : 'new')}>
          {making ? 'I already have an account' : 'Make an account instead'}
        </button>
      {/if}
      {#if link && invite}
        <a class="link" href="folio://open?link={encodeURIComponent(location.origin + link)}"><AppWindow size={14} />Open in the Folio app</a>
      {/if}
      {#if !invite && !server?.openSignup}
        <p class="hint">Forgot your password, or new here? Ask whoever runs this server for a link.</p>
      {/if}
    </div>
  </form>
</main>

<style>
  .gate {
    display: grid;
    place-items: center;
    min-height: 100dvh;
    padding: 24px 16px;
    background: var(--side);
  }

  form {
    display: flex;
    flex-direction: column;
    gap: 14px;
    width: min(400px, 100%);
    padding: 28px;
    border: 1px solid var(--line);
    border-radius: var(--radius-lg);
    background: var(--bg);
    box-shadow: var(--card-shadow);
  }

  img {
    border-radius: var(--radius);
  }

  h1 {
    margin: 0;
    font-family: var(--font-title);
    font-size: 26px;
    font-stretch: var(--title-stretch);
    font-weight: var(--title-weight);
    line-height: 1.2;
  }

  p {
    margin: 0;
  }

  .lead,
  .hint {
    display: flex;
    align-items: center;
    gap: 6px;
    color: var(--muted);
  }

  .hint {
    font-size: var(--text-sm);
  }

  label {
    display: flex;
    flex-direction: column;
    gap: 6px;
    color: var(--muted);
    font-size: var(--text-sm);
    font-weight: 500;
  }

  label input:not([type='checkbox']) {
    min-height: 40px;
    padding: 0 12px;
    border: 1px solid var(--line);
    border-radius: var(--radius-sm);
    background: var(--raised);
    color: var(--fg);
    font-size: 16px;
  }

  .check {
    flex-direction: row;
    align-items: flex-start;
    gap: 10px;
    padding: 4px 0;
  }

  .check input {
    flex: none;
    width: 20px;
    height: 20px;
    margin: 0;
    accent-color: var(--accent);
  }

  .check span {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .check b {
    color: var(--fg);
    font-weight: 500;
    font-size: var(--text-md);
  }

  .check small {
    font-weight: 400;
    font-size: var(--text-sm);
  }

  .primary {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 8px;
    min-height: 42px;
    border: 0;
    border-radius: var(--radius-sm);
    background: var(--accent);
    color: var(--accent-fg);
    font-weight: 600;
  }

  .primary:disabled {
    opacity: 0.6;
  }

  .more {
    display: flex;
    flex-wrap: wrap;
    gap: 8px 16px;
  }

  .link {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    min-height: 28px;
    padding: 0;
    border: 0;
    background: none;
    color: var(--accent);
    font-weight: 500;
    text-decoration: none;
  }

  .link:hover {
    text-decoration: underline;
  }

  .note,
  .error {
    padding: 8px 12px;
    border-radius: var(--radius-sm);
    font-size: var(--text-sm);
  }

  .note {
    background: var(--hover);
  }

  .error {
    background: var(--tag-rose-bg);
    color: var(--tag-rose-fg);
  }
</style>
