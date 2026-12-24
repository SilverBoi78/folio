<script lang="ts">
  import { LoaderCircle, Server } from '@lucide/svelte';
  import { untrack } from 'svelte';
  import * as Y from 'yjs';
  import type { AccountInfo, TransferResult, TransferSelection, WorkspaceInfo } from '../backend';
  import { message } from '../errors';
  import { plural } from '../portability';
  import { hostOf } from '../sync/address';
  import { getAppUi, type Dialog } from '../ui.svelte';
  import { buildTree, insideDatabase, readPages, subtreeIds, type PageMeta, type TreeNode } from '../workspace/pages';
  import { displayTitle } from '../workspace/workspace.svelte';
  import Modal from './Modal.svelte';
  import PageIcon from './PageIcon.svelte';

  interface Props {
    dialog: Extract<Dialog, { kind: 'transfer' }>;
    onClose: () => void;
  }

  type Row = { page: PageMeta; depth: number };

  const NEW = 'new:';
  const PLACES = 1000;

  let { dialog, onClose }: Props = $props();
  const ui = getAppUi();
  const folio = ui.folio!;
  const start = untrack(() => dialog);
  const single = start.pageId ?? null;

  let accounts = $state.raw<AccountInfo[]>([]);
  let from = $state(start.from ?? ui.workspace.info.id);
  let to = $state(start.to ?? '');
  let newName = $state('');
  let scope = $state<'all' | 'some'>('all');
  let picked = $state<Set<string>>(new Set());
  let withInner = $state(true);
  let move = $state(false);
  let together = $state(true);
  let parent = $state('');
  let source = $state.raw<PageMeta[]>([]);
  let target = $state.raw<PageMeta[]>([]);
  let loading = $state(true);
  let linksLeft = $state(0);
  let busy = $state(false);
  let error = $state<string | null>(null);
  let done = $state.raw<{ result: TransferResult; to: WorkspaceInfo } | null>(null);

  const infoOf = (id: string) => ui.workspaces.find((w) => w.id === id);
  let origin = $derived(infoOf(from));
  let destination = $derived(infoOf(to));
  let newOn = $derived(to.startsWith(NEW) ? accounts.find((a) => a.id === to.slice(NEW.length)) : undefined);
  let targets = $derived(ui.workspaces.filter((w) => w.role !== 'viewer' && (single !== null || w.id !== from)));
  let sameWorkspace = $derived(from === to);
  let canMove = $derived(origin?.role !== 'viewer' && !sameWorkspace);
  let rows = $derived(flatten(buildTree(source)));
  let page = $derived(source.find((p) => p.id === single));
  let innerCount = $derived(single ? subtreeIds(live(source), single).length - 1 : 0);
  let places = $derived(
    flatten(buildTree(target))
      .filter((r) => r.page.kind === 'page')
      .slice(0, PLACES),
  );
  let selection = $derived.by((): TransferSelection => {
    if (single) return { pages: [single], withInner };
    if (scope === 'all') return { pages: null, withInner: true };
    return { pages: rows.filter((r) => picked.has(r.page.id)).map((r) => r.page.id), withInner: false };
  });
  let count = $derived.by(() => {
    if (single) return 1 + (withInner || page?.kind === 'database' ? innerCount : 0);
    const pages = live(source);
    if (scope === 'all') return pages.length;
    const databases = pages.filter((p) => p.kind === 'database' && picked.has(p.id)).map((p) => p.id);
    return new Set([...picked, ...subtreeIds(pages, ...databases)]).size;
  });
  let wholeInto = $derived(!single && scope === 'all' && target.length > 0);
  let ready = $derived(!loading && !busy && count > 0 && (newOn ? !!newName.trim() : !!destination));
  let verb = $derived(move && canMove ? 'Move' : 'Copy');

  $effect(() => {
    folio
      .accounts()
      .then((list) => (accounts = list.filter((a) => a.status.state !== 'signed-out')))
      .catch(() => (accounts = []));
  });

  $effect(() => {
    const id = from;
    loading = true;
    picked = new Set();
    let current = true;
    void ui.flush().then(() =>
      readWorkspace(id)
        .then((pages) => {
          if (current) source = pages;
        })
        .catch((e) => (error = message(e)))
        .finally(() => {
          if (current) loading = false;
        }),
    );
    return () => (current = false);
  });

  $effect(() => {
    const id = destination?.id;
    target = [];
    parent = '';
    if (!id) return;
    let current = true;
    readWorkspace(id)
      .then((pages) => {
        if (current) target = live(pages);
      })
      .catch((e) => (error = message(e)));
    return () => (current = false);
  });

  $effect(() => {
    if (busy || (to && (targets.some((w) => w.id === to) || newOn))) return;
    const fallback = targets.find((w) => w.id !== from) ?? null;
    const id = fallback?.id ?? (accounts[0] ? NEW + accounts[0].id : (targets[0]?.id ?? ''));
    if (id !== untrack(() => to)) to = id;
  });

  $effect(() => {
    if (newOn && !untrack(() => newName)) newName = `${newOn.user.name}’s notes`;
  });

  $effect(() => {
    const wanted = selection;
    const id = from;
    linksLeft = 0;
    if (loading || sameWorkspace || !count) return;
    let current = true;
    folio
      .checkTransfer(id, $state.snapshot(wanted) as TransferSelection)
      .then((check) => {
        if (current) linksLeft = check.linksLeft;
      })
      .catch(() => {});
    return () => (current = false);
  });

  async function readWorkspace(id: string): Promise<PageMeta[]> {
    const doc = new Y.Doc();
    Y.applyUpdate(doc, await folio.open(id).loadDoc(id));
    return readPages(doc);
  }

  function live(pages: PageMeta[]): PageMeta[] {
    const trashed = new Set(subtreeIds(pages, ...pages.filter((p) => p.trashedAt !== null).map((p) => p.id)));
    return pages.filter((p) => !trashed.has(p.id));
  }

  function flatten(nodes: TreeNode[], depth = 0, out: Row[] = []): Row[] {
    for (const node of nodes) {
      out.push({ page: node.page, depth });
      flatten(node.children, depth + 1, out);
    }
    return out;
  }

  function toggle(id: string, on: boolean) {
    const inside = subtreeIds(live(source), id);
    const byId = new Map(source.map((p) => [p.id, p]));
    const next = new Set(picked);
    for (const each of inside) {
      if (on && !insideDatabase(byId, each)) next.add(each);
      else next.delete(each);
    }
    picked = next;
  }

  async function run(e: SubmitEvent) {
    e.preventDefault();
    if (!ready) return;
    busy = true;
    error = null;
    try {
      let id = to;
      if (newOn) {
        id = await folio.createWorkspace(newOn.id, newName.trim());
        to = id;
      }
      const result = await folio.transferPages(from, $state.snapshot(selection) as TransferSelection, {
        workspaceId: id,
        parent: parent || null,
        wrapIn: wholeInto && together ? (origin?.name ?? 'Notes') : null,
        remove: move && canMove,
      });
      const info = infoOf(id) ?? (await folio.workspaces()).find((w) => w.id === id);
      if (info) done = { result, to: info };
      else onClose();
    } catch (e) {
      error = message(e);
    } finally {
      busy = false;
    }
  }

  async function openTarget() {
    if (!done) return;
    const { to: target, result } = done;
    onClose();
    if (target.id === ui.workspace.info.id) ui.open(result.rootIds[0] ?? null);
    else await ui.switchTo(target.id);
  }

  function nameOf(w: WorkspaceInfo): string {
    return w.kind === 'local' ? `${w.name} (this device)` : `${w.name} (${hostOf(w.server)})`;
  }
</script>

<Modal title={done ? (move ? 'Moved' : 'Copied') : 'Copy or move pages'} {onClose} size="medium" step={done ? 'done' : 'choose'}>
  {#if done}
    <p>
      {move ? 'Moved' : 'Copied'} <b>{plural(done.result.pages, 'page')}</b> to <b>{done.to.name}</b>.
      {#if move}The originals are in the trash, in case you want them back.{/if}
    </p>
    {#if done.to.kind === 'shared'}
      <p class="hint">They upload in the background. The cloud icon says when everything has reached the server.</p>
    {/if}
    {#if done.result.imagesMissing}
      <p class="error" role="alert">
        {plural(done.result.imagesMissing, 'image')} hadn’t been downloaded to this device yet, so {done.result.imagesMissing === 1 ? 'it' : 'they'}
        won’t show in the copy. Open the original pages once while you’re online, then copy them again.
      </p>
    {/if}
    <div class="actions">
      <button class="secondary" onclick={onClose}>Stay here</button>
      <button class="primary" data-autofocus onclick={openTarget}>Open {done.to.name}</button>
    </div>
  {:else}
    <form onsubmit={run}>
      {#if single}
        {#if page}
          <p class="what"><PageIcon {page} /><b>{displayTitle(page)}</b></p>
          {#if innerCount && page.kind !== 'database'}
            <label class="check"><input type="checkbox" bind:checked={withInner} />Include {plural(innerCount, 'page')} inside it</label>
          {/if}
        {/if}
      {:else}
        <label>
          From
          <select bind:value={from}>
            {#each ui.workspaces as w (w.id)}<option value={w.id}>{nameOf(w)}</option>{/each}
          </select>
        </label>
        <div class="segments" role="radiogroup" aria-label="Which pages">
          <button type="button" role="radio" aria-checked={scope === 'all'} onclick={() => (scope = 'all')}>Everything</button>
          <button type="button" role="radio" aria-checked={scope === 'some'} onclick={() => (scope = 'some')}>Let me choose</button>
        </div>
        {#if scope === 'some'}
          <ul class="tree" aria-label="Pages to take along">
            {#each rows as { page: p, depth } (p.id)}
              <li style:--depth={Math.min(depth, 6)}>
                <label class="check">
                  <input type="checkbox" checked={picked.has(p.id)} onchange={(e) => toggle(p.id, e.currentTarget.checked)} />
                  <PageIcon page={p} size={15} /><span class="name">{displayTitle(p)}</span>
                </label>
              </li>
            {:else}
              <li class="hint">{loading ? 'Loading…' : 'There are no pages here.'}</li>
            {/each}
          </ul>
        {/if}
      {/if}

      <label>
        To
        <select bind:value={to}>
          {#each targets as w (w.id)}<option value={w.id}>{nameOf(w)}{w.id === ui.workspace.info.id && single ? ', where it is now' : ''}</option>{/each}
          {#each accounts as a (a.id)}<option value={NEW + a.id}>A new workspace on {hostOf(a.server)}…</option>{/each}
        </select>
      </label>
      {#if newOn}
        <label>Name <input bind:value={newName} /></label>
      {:else if places.length}
        <label>
          Inside
          <select bind:value={parent}>
            <option value="">Top level</option>
            {#each places as { page: p, depth } (p.id)}
              <option value={p.id}>{'\u2003'.repeat(Math.min(depth, 6))}{displayTitle(p)}</option>
            {/each}
          </select>
        </label>
      {/if}
      {#if wholeInto}
        <label class="check"><input type="checkbox" bind:checked={together} />Keep them together in a page called “{origin?.name}”</label>
      {/if}

      <div class="segments" role="radiogroup" aria-label="Copy or move">
        <button type="button" role="radio" aria-checked={verb === 'Copy'} onclick={() => (move = false)}>Copy</button>
        <button type="button" role="radio" aria-checked={verb === 'Move'} disabled={!canMove} onclick={() => (move = true)}>Move</button>
      </div>
      <p class="hint">
        {verb === 'Move' ? 'The originals go to the trash here.' : 'The originals stay where they are. The copies change separately.'}
        {#if newOn}Whoever runs {hostOf(newOn.server)} can read what’s stored there.{:else if destination?.kind === 'shared' && !sameWorkspace}Everyone in {destination.name} will be able to read them.{/if}
        {#if linksLeft}{plural(linksLeft, 'link')} to pages you’re leaving behind will turn into plain text.{/if}
      </p>

      {#if error}<p class="error" role="alert">{error}</p>{/if}
      <div class="actions">
        {#if !accounts.length}
          <button type="button" class="link add" onclick={() => (ui.dialog = { kind: 'sign-in' })}><Server size={14} />Add a server</button>
        {/if}
        <button class="primary" disabled={!ready}>
          {#if busy}<LoaderCircle size={15} />{/if}{verb} {plural(count, 'page')}
        </button>
      </div>
    </form>
  {/if}
</Modal>

<style>
  form {
    display: flex;
    flex-direction: column;
    gap: 14px;
  }

  .what {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .what b {
    overflow: hidden;
    color: var(--fg);
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  form .check {
    flex-direction: row;
    align-items: center;
    gap: 8px;
    min-height: 28px;
    color: var(--fg);
    font-size: var(--text-md);
    font-weight: 400;
  }

  .check input {
    flex: none;
    width: 18px;
    min-height: 0;
    height: 18px;
    margin: 0;
    accent-color: var(--accent);
  }

  .segments {
    display: flex;
    gap: 4px;
    padding: 3px;
    border-radius: var(--radius-sm);
    background: var(--hover);
  }

  .segments button {
    flex: 1;
    min-height: 30px;
    border: 0;
    border-radius: var(--radius-sm);
    background: none;
    color: var(--muted);
    font-weight: 500;
  }

  .segments button[aria-checked='true'] {
    background: var(--active-bg);
    color: var(--active-fg);
    box-shadow: var(--row-shadow);
  }

  .segments button:disabled {
    opacity: 0.5;
  }

  .tree {
    max-height: 34vh;
    margin: 0;
    padding: 6px 10px;
    overflow-y: auto;
    border: 1px solid var(--line);
    border-radius: var(--radius-sm);
    background: var(--bg);
    list-style: none;
  }

  .tree li {
    padding-left: calc(var(--depth, 0) * 20px);
  }

  .name {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .add {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    margin-right: auto;
  }
</style>
