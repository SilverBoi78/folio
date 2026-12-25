<script lang="ts">
  import { onMount } from 'svelte';
  import { AppearanceStore } from './lib/appearance.svelte';
  import type { Arrival, Folio, WorkspaceInfo } from './lib/backend';
  import Modal from './lib/components/Modal.svelte';
  import Shell from './lib/components/Shell.svelte';
  import SignIn from './lib/components/SignIn.svelte';
  import UpdateBanner from './lib/components/UpdateBanner.svelte';
  import { device } from './lib/touch/device.svelte';
  import { closeTopLayer } from './lib/touch/layers';
  import { setUpdates, Updates } from './lib/updates.svelte';
  import { welcome } from './lib/workspace/starter';
  import { Workspace } from './lib/workspace/workspace.svelte';
  import { message } from './lib/errors';

  const CURRENT_KEY = 'folio.workspace';

  interface Props {
    folio: Folio;
  }

  let { folio }: Props = $props();
  // svelte-ignore state_referenced_locally
  const session = folio.session;
  // svelte-ignore state_referenced_locally
  const updates = new Updates(folio);
  setUpdates(updates);
  const appearance = new AppearanceStore((theme) => {
    folio.setWindowTheme(theme).catch(() => {});
  });

  let workspace = $state.raw<Workspace | null>(null);
  let workspaces = $state.raw<WorkspaceInfo[]>([]);
  let error = $state<string | null>(null);
  let notice = $state<string | null>(null);
  let repairs = $state<string[]>([]);
  let link = $state<string | null>(null);
  let arrival = $state.raw<Arrival | null>(null);
  let gate = $state<'closed' | 'open' | 'ended'>('closed');
  let switching: Promise<void> = Promise.resolve();

  onMount(() => {
    const stop = folio.onWorkspacesChanged(() => void refreshList());
    const stopLinks = folio.onLinkOpened(() => void readLink());
    const stopArrivals = folio.onArrival(() => void readArrival());
    const stopSession = session?.onEnded(() => void onSessionEnded()) ?? (() => {});
    void start();
    return () => {
      stopSession();
      stop();
      stopLinks();
      stopArrivals();
      void workspace?.close();
    };
  });

  async function start() {
    try {
      if (session && !(await session.resume())) {
        gate = 'open';
        return;
      }
      await enter();
    } catch (e) {
      error = message(e);
    }
  }

  async function onSessionEnded() {
    const previous = workspace;
    workspace = null;
    gate = 'ended';
    await previous?.close().catch(() => {});
  }

  async function enter() {
    gate = 'closed';
    try {
      const problem = await folio.startupProblem();
      if (problem) {
        error = problem;
        return;
      }
      const localId = await folio.localWorkspaceId();
      const list = await folio.workspaces();
      workspaces = list;
      const saved = readCurrent();
      await open(list.some((w) => w.id === saved) ? saved! : localId);
      notice ??= session?.notice() ?? null;
      repairs = await folio.startupNotices();
      await readLink();
      await readArrival();
      void updates.start();
    } catch (e) {
      error = message(e);
    }
  }

  async function readLink() {
    link = (await folio.takeOpenedLink().catch(() => null)) ?? link;
  }

  async function readArrival() {
    if (!workspace) return;
    const next = await folio.takeArrival().catch(() => null);
    if (!next) return;
    while (closeTopLayer());
    arrival = next;
  }

  async function refreshList() {
    try {
      workspaces = await folio.workspaces();
    } catch {
      return;
    }
    const current = workspace;
    if (!current) return;
    const fresh = workspaces.find((w) => w.id === current.info.id);
    if (!fresh) {
      await switchTo(await folio.localWorkspaceId());
      notice = `“${current.info.name}” is no longer on this device, so Folio opened your own notes.`;
    } else if (fresh.role !== current.info.role || fresh.name !== current.info.name) {
      await switchTo(fresh.id, true);
      if (fresh.role !== current.info.role) {
        notice = fresh.role === 'viewer' ? `You can now only view “${fresh.name}”.` : `You can now edit “${fresh.name}”.`;
      }
    }
  }

  async function open(id: string) {
    const previous = workspace;
    const next = await Workspace.open(folio.open(id));
    if (next.info.kind === 'local' || session?.isNew(id)) {
      try {
        await welcome(next, { touch: device.touch, mirror: folio.can.mirror });
      } catch (e) {
        console.error('Folio: the welcome pages could not be added', e);
      }
    }
    workspace = next;
    writeCurrent(id);
    if (previous && previous !== next) await previous.close();
  }

  function switchTo(id: string, reopen = false): Promise<void> {
    switching = switching.then(async () => {
      if (workspace?.info.id === id && !reopen) return;
      try {
        await open(id);
      } catch (e) {
        notice = `Couldn't open that workspace: ${message(e)}`;
      }
    });
    return switching;
  }

  function readCurrent(): string | null {
    try {
      return localStorage.getItem(CURRENT_KEY);
    } catch {
      return null;
    }
  }

  function writeCurrent(id: string) {
    try {
      localStorage.setItem(CURRENT_KEY, id);
    } catch {}
  }
</script>

{#if gate !== 'closed' && session}
  <SignIn {session} ended={gate === 'ended'} onSignedIn={enter} />
{:else if workspace}
  {#key workspace}
    <Shell
      {folio}
      backend={workspace.backend}
      {appearance}
      {workspace}
      {workspaces}
      {notice}
      {link}
      {arrival}
      onSwitch={(id) => switchTo(id)}
      onNoticeShown={() => (notice = null)}
      onLinkShown={() => (link = null)}
      onArrivalDone={() => (arrival = null)}
    />
  {/key}
{:else if error}
  <div class="startup" role="alert">
    <h1>Folio couldn't open your notes</h1>
    <p>{error}</p>
    <p class="hint">
      Nothing has been deleted. {session ? 'Check your connection, then reload the page.' : 'Once the problem is fixed, restart Folio.'}
    </p>
  </div>
{/if}

<UpdateBanner {updates} />

{#if repairs.length}
  <Modal title="Folio repaired your notes" onClose={() => (repairs = [])}>
    {#each repairs as message, i (i)}
      <p>{message}</p>
    {/each}
    <div class="actions">
      <button class="primary" data-autofocus onclick={() => (repairs = [])}>OK</button>
    </div>
  </Modal>
{/if}

<style>
  .startup {
    max-width: 520px;
    margin: 18vh auto 0;
    padding: 0 var(--space-6);
  }

  h1 {
    margin: 0 0 var(--space-3);
    font-size: var(--text-lg);
  }

  p {
    color: var(--muted);
  }

  .hint {
    color: var(--muted);
  }
</style>
