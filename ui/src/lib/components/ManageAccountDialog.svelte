<script lang="ts">
  import { Copy, KeyRound, Laptop, LoaderCircle, Smartphone, UserMinus, UserPlus } from '@lucide/svelte';
  import { onMount, untrack } from 'svelte';
  import type { AccountInfo, CreatedLink, Device, Person } from '../backend';
  import { message } from '../errors';
  import { hostOf } from '../sync/address';
  import { getAppUi } from '../ui.svelte';
  import Modal from './Modal.svelte';
  import QrCode from './QrCode.svelte';

  interface Props {
    account: AccountInfo;
    onClose: () => void;
  }

  type Shown = { link: CreatedLink; label: string; hint: string; qr: boolean };

  let { account, onClose }: Props = $props();
  const ui = getAppUi();
  const folio = ui.folio!;
  const { id, user, admin } = untrack(() => account);

  let devices = $state.raw<Device[]>([]);
  let people = $state.raw<Person[]>([]);
  let loading = $state(true);
  let busy = $state(false);
  let error = $state<string | null>(null);
  let deviceLink = $state.raw<Shown | null>(null);
  let personLink = $state.raw<Shown | null>(null);
  let copied = $state<string | null>(null);
  let changing = $state(false);
  let deleting = $state(false);
  let removing = $state<string | null>(null);
  let currentPassword = $state('');
  let newPassword = $state('');
  let confirmPassword = $state('');

  onMount(() => void load());

  async function load() {
    try {
      [devices, people] = await Promise.all([folio.devices(id), admin ? folio.people(id) : []]);
      error = null;
    } catch (e) {
      error = message(e);
    } finally {
      loading = false;
    }
  }

  async function attempt(work: () => Promise<unknown>) {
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

  const addDevice = () =>
    attempt(async () => {
      deviceLink = {
        link: await folio.createDeviceLink(id),
        label: 'Sign-in link',
        hint: `Open it on your other device, or paste it into “Use a link” there. It signs that device in as ${user.name}, works once, and lasts 10 minutes. Don’t send it to anyone else.`,
        qr: true,
      };
    });

  const signOutDevice = (device: Device) =>
    attempt(async () => {
      await folio.signOutDevice(id, device.id);
      await load();
    });

  const invite = () =>
    attempt(async () => {
      personLink = {
        link: await folio.invitePerson(id),
        label: 'Invite link',
        hint: 'Send it to one person. They choose a username and password. It works once and lasts 7 days.',
        qr: false,
      };
    });

  const reset = (person: Person) =>
    attempt(async () => {
      personLink = {
        link: await folio.createResetLink(id, person.user.id),
        label: `New password link for ${person.user.name}`,
        hint: `Send it to ${person.user.name}. They choose a new password with it. It works once and lasts a day.`,
        qr: false,
      };
    });

  const setAdmin = (person: Person, value: boolean) =>
    attempt(async () => {
      try {
        await folio.setAdmin(id, person.user.id, value);
      } finally {
        await load();
      }
    });

  function remove(person: Person) {
    if (removing !== person.user.id) {
      removing = person.user.id;
      return;
    }
    removing = null;
    void attempt(async () => {
      await folio.removePerson(id, person.user.id);
      await load();
    });
  }

  function changePassword(e: SubmitEvent) {
    e.preventDefault();
    void attempt(async () => {
      await folio.changePassword(id, currentPassword, newPassword);
      currentPassword = newPassword = '';
      changing = false;
      ui.notify('Password changed. Your other devices need to sign in again.');
      await load();
    });
  }

  function deleteAccount(e: SubmitEvent) {
    e.preventDefault();
    void attempt(async () => {
      await folio.deleteAccount(id, confirmPassword);
      ui.notify(`Your account on ${hostOf(account.server)} is gone.`);
      onClose();
    });
  }

  async function copy(url: string) {
    try {
      await navigator.clipboard.writeText(url);
      copied = url;
    } catch {
      ui.notify('Folio can’t reach the clipboard. Select the link and copy it yourself.');
    }
  }

  function seen(at: number | null): string {
    if (at === null) return 'Not signed in anywhere';
    const minutes = (Date.now() - at) / 60_000;
    if (minutes < 90) return 'Used in the last hour';
    return `Last used ${new Date(at).toLocaleDateString(undefined, { month: 'long', day: 'numeric', year: 'numeric' })}`;
  }
</script>

{#snippet shown({ link, label, hint, qr }: Shown)}
  <div class="card">
    {#if qr}<QrCode text={link.url} label="The sign-in link as a QR code" />{/if}
    <div class="row">
      <input readonly value={link.url} aria-label={label} onfocus={(e) => e.currentTarget.select()} />
      <button class="secondary" onclick={() => copy(link.url)}><Copy size={15} />{copied === link.url ? 'Copied' : 'Copy'}</button>
    </div>
    <p class="hint">{hint}</p>
  </div>
{/snippet}

<Modal title={`${user.name} on ${hostOf(account.server)}`} {onClose} size="medium">
  <section aria-labelledby="devices-title">
    <h3 id="devices-title">Your devices</h3>
    {#if loading}
      <p class="hint">Loading…</p>
    {:else}
      <ul>
        {#each devices as d (d.id)}
          <li>
            <Laptop size={17} />
            <span class="who"><b>{d.name ?? 'Unnamed device'}</b><small>{d.current ? 'This device' : seen(d.lastSeenAt)}</small></span>
            {#if !d.current}
              <button class="secondary" disabled={busy} aria-label={`Sign out ${d.name ?? 'this device'}`} onclick={() => signOutDevice(d)}>Sign out</button>
            {/if}
          </li>
        {/each}
      </ul>
    {/if}
    {#if deviceLink}
      {@render shown(deviceLink)}
    {:else}
      <button class="secondary start" disabled={busy} onclick={addDevice}><Smartphone size={15} />Add a device</button>
    {/if}
  </section>

  {#if admin}
    <section aria-labelledby="people-title">
      <h3 id="people-title">People on this server</h3>
      <ul>
        {#each people as p (p.user.id)}
          <li>
            <span class="who"><b>{p.user.name}{p.user.id === user.id ? ' (you)' : ''}</b><small>{p.user.username} · {seen(p.lastSeenAt)}</small></span>
            {#if p.user.id !== user.id}
              <select value={p.admin ? 'admin' : 'member'} disabled={busy} aria-label={`What ${p.user.name} can do on this server`} onchange={(e) => setAdmin(p, e.currentTarget.value === 'admin')}>
                <option value="member">Member</option>
                <option value="admin">Manages the server</option>
              </select>
              <button class="icon-btn" disabled={busy} aria-label={`Make a new password link for ${p.user.name}`} title="New password link" onclick={() => reset(p)}><KeyRound size={16} /></button>
              <button
                class="icon-btn"
                class:confirm={removing === p.user.id}
                disabled={busy}
                aria-label={removing === p.user.id ? `Really remove ${p.user.name}?` : `Remove ${p.user.name}`}
                title="Remove from this server"
                onclick={() => remove(p)}><UserMinus size={16} /></button
              >
            {:else}
              <span class="hint">Manages the server</span>
            {/if}
          </li>
          {#if removing === p.user.id}
            <li class="hint">Press again to delete {p.user.name}’s account and the workspaces only they use.</li>
          {/if}
        {/each}
      </ul>
      {#if personLink}{@render shown(personLink)}{/if}
      <button class="secondary start" disabled={busy} onclick={invite}><UserPlus size={15} />Invite someone</button>
    </section>
  {/if}

  <section aria-labelledby="account-title">
    <h3 id="account-title">Password and account</h3>
    {#if changing}
      <form onsubmit={changePassword}>
        <label>Current password <input type="password" bind:value={currentPassword} autocomplete="current-password" /></label>
        <label>New password <input type="password" bind:value={newPassword} autocomplete="new-password" minlength="8" /></label>
        <div class="actions">
          <button type="button" class="secondary" onclick={() => (changing = false)}>Cancel</button>
          <button class="primary" disabled={busy || !currentPassword || newPassword.length < 8}>
            {#if busy}<LoaderCircle size={15} />{/if}Change password
          </button>
        </div>
      </form>
    {:else if deleting}
      <form onsubmit={deleteAccount}>
        <p>
          This deletes your account on {hostOf(account.server)} and every workspace there that only you use. It can’t be undone. My Notes on
          this device stays.
        </p>
        <label>Password <input type="password" bind:value={confirmPassword} autocomplete="current-password" /></label>
        <div class="actions">
          <button type="button" class="secondary" onclick={() => (deleting = false)}>Cancel</button>
          <button class="primary danger" disabled={busy || !confirmPassword}>Delete my account</button>
        </div>
      </form>
    {:else}
      <div class="actions left">
        <button class="secondary" onclick={() => (changing = true)}>Change password</button>
        <button class="secondary danger-text" onclick={() => (deleting = true)}>Delete account…</button>
      </div>
    {/if}
  </section>

  {#if error}<p class="error" role="alert">{error}</p>{/if}
</Modal>

<style>
  section,
  form {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  section + section {
    padding-top: 16px;
    border-top: 1px solid var(--line);
  }

  h3 {
    margin: 0;
    font-size: var(--text-md);
    font-weight: 600;
  }

  ul {
    display: flex;
    flex-direction: column;
    gap: 4px;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  li {
    display: flex;
    align-items: center;
    gap: 10px;
    min-height: 44px;
  }

  li.hint {
    min-height: 0;
  }

  .who {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-width: 0;
  }

  .who b {
    overflow: hidden;
    font-weight: 500;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .who small {
    color: var(--muted);
    font-size: var(--text-sm);
  }

  .row {
    display: flex;
    gap: 8px;
  }

  .row input {
    flex: 1;
    min-width: 0;
  }

  .start {
    align-self: flex-start;
  }

  .actions.left {
    justify-content: flex-start;
  }

  .confirm,
  .danger-text {
    color: var(--tag-rose-fg) !important;
  }

  .danger {
    background: var(--tag-rose-bg) !important;
    color: var(--tag-rose-fg) !important;
  }
</style>
