<script lang="ts">
  import { Copy, Link2, LoaderCircle, LogOut, UserMinus } from '@lucide/svelte';
  import { onMount } from 'svelte';
  import type { CreatedInvite, Member, Role } from '../backend';
  import { colorFor, initials, inkOn } from '../sync/presence.svelte';
  import { getAppUi } from '../ui.svelte';
  import Modal from './Modal.svelte';

  interface Props {
    onClose: () => void;
  }

  let { onClose }: Props = $props();
  const ui = getAppUi();
  const ws = ui.workspace;
  const folio = ui.folio;
  const owner = ws.info.role === 'owner';
  const me = ws.info.user;

  let members = $state.raw<Member[]>([]);
  let loading = $state(true);
  let error = $state<string | null>(null);
  let inviteRole = $state<Role>('editor');
  let invite = $state.raw<CreatedInvite | null>(null);
  let copied = $state(false);
  let busy = $state(false);
  let confirmLeave = $state(false);
  let linkInput = $state<HTMLInputElement>();

  const roleNames: Record<Role, string> = { owner: 'Owner', editor: 'Can edit', viewer: 'Can view' };

  onMount(() => {
    if (ws.shared) void load();
  });

  async function load() {
    try {
      members = await folio!.members(ws.info.id);
      error = null;
    } catch (e) {
      error = message(e);
    } finally {
      loading = false;
    }
  }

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

  function createInvite() {
    void attempt(async () => {
      invite = await folio!.createInvite(ws.info.id, inviteRole);
      copied = false;
    });
  }

  async function copyInvite() {
    if (!invite) return;
    try {
      await navigator.clipboard.writeText(invite.url);
      copied = true;
    } catch {
      linkInput?.select();
      ui.notify('Press Ctrl+C to copy the link.');
    }
  }

  function setRole(member: Member, role: Role) {
    void attempt(async () => {
      await folio!.setMemberRole(ws.info.id, member.user.id, role);
      await load();
    });
  }

  function remove(member: Member) {
    void attempt(async () => {
      await folio!.removeMember(ws.info.id, member.user.id);
      await load();
    });
  }

  function leave() {
    if (!confirmLeave) {
      confirmLeave = true;
      return;
    }
    void attempt(async () => {
      await folio!.leaveWorkspace(ws.info.id);
      onClose();
    });
  }

  function message(e: unknown): string {
    return e instanceof Error ? e.message : String(e);
  }

  function expires(at: number): string {
    return new Date(at).toLocaleDateString(undefined, { weekday: 'long', month: 'long', day: 'numeric' });
  }
</script>

<Modal title={ws.shared ? `Share “${ws.info.name}”` : 'Share'} {onClose} wide>
  {#if !ws.shared || !folio}
    <p>The notes in <b>{ws.info.name}</b> stay on this device and never sync. To work with other people, make a shared workspace on a Folio server.</p>
    <div class="actions">
      <button class="primary" onclick={() => (ui.dialog = { kind: 'new-workspace' })}>New shared workspace</button>
    </div>
  {:else}
    {#if owner}
      <section aria-labelledby="invite-label">
        <h3 id="invite-label">Invite people</h3>
        <div class="row">
          <select bind:value={inviteRole} aria-label="What invited people can do">
            <option value="editor">Can edit</option>
            <option value="viewer">Can view</option>
          </select>
          <button class="secondary" disabled={busy} onclick={createInvite}>
            {#if busy}<LoaderCircle size={15} />{:else}<Link2 size={15} />{/if}Create invite link
          </button>
        </div>
        {#if invite}
          <div class="row">
            <input bind:this={linkInput} readonly value={invite.url} aria-label="Invite link" onfocus={(e) => e.currentTarget.select()} />
            <button class="primary" onclick={copyInvite}><Copy size={15} />{copied ? 'Copied' : 'Copy'}</button>
          </div>
          <p class="hint">Send it to one person. It works once, until {expires(invite.expiresAt)}.</p>
        {/if}
      </section>
    {/if}

    <section aria-labelledby="members-label">
      <h3 id="members-label">People</h3>
      {#if loading}
        <p class="hint">Loading…</p>
      {:else}
        <ul class="members">
          {#each members as m (m.user.id)}
            <li>
              <span class="avatar" style:background={colorFor(m.user.id)} style:color={inkOn(colorFor(m.user.id))} aria-hidden="true">{initials(m.user.name || m.user.username)}</span>
              <span class="who">
                <b>{m.user.name || m.user.username}{m.user.id === me?.id ? ' (you)' : ''}</b>
                <small>{m.user.username}</small>
              </span>
              {#if owner && m.user.id !== me?.id}
                <select
                  value={m.role}
                  aria-label={`What ${m.user.name || m.user.username} can do`}
                  disabled={busy}
                  onchange={(e) => setRole(m, e.currentTarget.value as Role)}
                >
                  <option value="owner">Owner</option>
                  <option value="editor">Can edit</option>
                  <option value="viewer">Can view</option>
                </select>
                <button
                  class="icon-btn"
                  aria-label={`Remove ${m.user.name || m.user.username}`}
                  title="Remove from this workspace"
                  disabled={busy}
                  onclick={() => remove(m)}><UserMinus size={16} /></button
                >
              {:else}
                <span class="role">{roleNames[m.role]}</span>
              {/if}
            </li>
          {/each}
        </ul>
      {/if}
    </section>

    {#if error}<p class="error" role="alert">{error}</p>{/if}

    <div class="actions">
      <button class="secondary danger" disabled={busy} onclick={leave}>
        <LogOut size={15} />{confirmLeave ? 'Click again to leave' : 'Leave workspace'}
      </button>
    </div>
  {/if}
</Modal>

<style>
  section {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  h3 {
    margin: 0;
    color: var(--muted);
    font-size: var(--text-xs);
    font-weight: 600;
    letter-spacing: 0.04em;
    text-transform: uppercase;
  }

  .row {
    display: flex;
    gap: 8px;
  }

  .row input {
    flex: 1;
    min-width: 0;
    font-family: var(--font-mono);
    font-size: var(--text-sm);
  }

  .members {
    display: flex;
    flex-direction: column;
    gap: 2px;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .members li {
    display: flex;
    align-items: center;
    gap: 10px;
    min-height: 44px;
  }

  .avatar {
    display: inline-flex;
    flex: none;
    align-items: center;
    justify-content: center;
    width: 28px;
    height: 28px;
    border-radius: 50%;
    color: #fff;
    font-size: 11px;
    font-weight: 700;
  }

  .who {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-width: 0;
  }

  .who small {
    color: var(--muted);
  }

  .role {
    color: var(--muted);
    font-size: var(--text-sm);
  }

  .danger:hover {
    border-color: var(--tag-rose-fg);
    color: var(--tag-rose-fg);
  }
</style>
