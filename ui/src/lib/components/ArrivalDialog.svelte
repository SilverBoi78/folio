<script lang="ts">
  import { CalendarDays, FilePlus, LoaderCircle } from '@lucide/svelte';
  import { onMount } from 'svelte';
  import type { Shared } from '../backend';
  import { message } from '../errors';
  import { plural } from '../portability';
  import { getAppUi } from '../ui.svelte';
  import { onlyLink, placeArrival, type ArrivalPlace } from '../workspace/arrival';
  import { displayTitle } from '../workspace/workspace.svelte';
  import Modal from './Modal.svelte';
  import PageIcon from './PageIcon.svelte';

  interface Props {
    shared: Shared;
    onClose: () => void;
  }

  let { shared, onClose }: Props = $props();
  const ui = getAppUi();
  const ws = ui.workspace;
  const RECENT_ROWS = 4;
  const THUMBS = 4;

  let busy = $state<string | null>(null);
  let error = $state<string | null>(null);
  let thumbs = $state<string[]>([]);

  let title = $derived(shared.title.trim());
  let text = $derived(shared.text.trim());
  let hidden = $derived(shared.pictures.length - THUMBS);
  let empty = $derived(!title && !text && !shared.pictures.length);
  let editable = $derived(ui.workspaces.filter((w) => w.role !== 'viewer'));
  let recent = $derived(
    ui.recent
      .map((id) => ws.byId.get(id))
      .filter((p) => p !== undefined)
      .filter((p) => p.kind === 'page' && !ws.isTrashed(p.id) && p.id !== ws.journalId)
      .slice(0, RECENT_ROWS),
  );

  onMount(() => {
    let gone = false;
    void (async () => {
      for (const picture of shared.pictures.slice(0, THUMBS)) {
        const bytes = await picture.load().catch(() => null);
        if (gone) return;
        if (bytes) thumbs.push(URL.createObjectURL(new Blob([bytes as Uint8Array<ArrayBuffer>])));
      }
    })();
    return () => {
      gone = true;
      for (const url of thumbs) URL.revokeObjectURL(url);
    };
  });

  async function add(place: ArrivalPlace, key: string) {
    if (busy) return;
    busy = key;
    error = null;
    try {
      const { pageId, missed } = await placeArrival(ws, shared, place);
      onClose();
      ui.open(pageId);
      const added = place.kind === 'new' ? 'Saved as a new page.' : `Added to ${place.kind === 'today' ? 'today’s note' : displayTitle(ws.byId.get(pageId))}.`;
      ui.notify(missed ? `${added} ${plural(missed, 'item')} couldn’t be added.` : added);
    } catch (e) {
      error = `Couldn’t add it: ${message(e)}.`;
      busy = null;
    }
  }
</script>

<Modal title="Add to Folio" {onClose}>
  {#if empty}
    <p>Folio can add text, links and pictures. What you shared is something else.</p>
    <div class="actions"><button class="primary" onclick={onClose}>OK</button></div>
  {:else}
    <div class="card what">
      {#if thumbs.length}
        <div class="thumbs">
          {#each thumbs as url (url)}<img src={url} alt="" />{/each}
          {#if hidden > 0}<span>+{hidden}</span>{/if}
        </div>
      {/if}
      {#if title}<b>{title}</b>{/if}
      {#if text}<p class="hint" class:link={onlyLink(text)}>{text}</p>{/if}
      {#if !title && !text}<b>{plural(shared.pictures.length, 'picture')}</b>{/if}
    </div>

    {#if ui.workspaces.length > 1}
      <label>
        Save in
        <select value={ws.info.id} disabled={!!busy} onchange={(e) => ui.switchTo(e.currentTarget.value)}>
          {#if !ws.canEdit}<option value={ws.info.id} disabled>{ws.info.name} (view only)</option>{/if}
          {#each editable as w (w.id)}<option value={w.id}>{w.name}</option>{/each}
        </select>
      </label>
    {/if}

    {#if error}<p class="error" role="alert">{error}</p>{/if}
    {#if ws.canEdit}
      <div class="places">
        <button class="primary" data-autofocus disabled={!!busy} onclick={() => add({ kind: 'today' }, 'today')}>
          {#if busy === 'today'}<LoaderCircle size={16} />{:else}<CalendarDays size={16} />{/if}Today’s note
        </button>
        <button class="secondary" disabled={!!busy} onclick={() => add({ kind: 'new' }, 'new')}>
          {#if busy === 'new'}<LoaderCircle size={16} />{:else}<FilePlus size={16} />{/if}New page
        </button>
      </div>
      {#if recent.length}
        <div class="recent" role="group" aria-label="Recent pages">
          <p class="hint">Or add it to a recent page</p>
          {#each recent as page (page.id)}
            <button class="row" disabled={!!busy} onclick={() => add({ kind: 'page', id: page.id }, page.id)}>
              <PageIcon {page} /><span>{displayTitle(page)}</span>
              {#if busy === page.id}<LoaderCircle size={16} />{/if}
            </button>
          {/each}
        </div>
      {/if}
    {:else}
      <p>You can only view {ws.info.name}. Choose another workspace to save this in.</p>
    {/if}
  {/if}
</Modal>

<style>
  .what {
    overflow: hidden;
  }

  .what b,
  .what p {
    display: -webkit-box;
    overflow: hidden;
    overflow-wrap: anywhere;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 2;
    line-clamp: 2;
  }

  .what p {
    -webkit-line-clamp: 4;
    line-clamp: 4;
  }

  .what p:not(.link) {
    white-space: pre-line;
  }

  .thumbs {
    display: flex;
    gap: 8px;
    align-items: center;
    margin-bottom: 4px;
    color: var(--muted);
  }

  .thumbs img {
    width: 60px;
    height: 60px;
    border-radius: var(--radius-sm);
    object-fit: cover;
  }

  .places {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 8px;
  }

  .places button {
    min-height: 46px;
  }

  .recent {
    display: flex;
    flex-direction: column;
  }

  .row {
    display: flex;
    gap: 10px;
    align-items: center;
    min-height: 44px;
    padding: 0 8px;
    border: 0;
    border-radius: var(--radius-sm);
    background: none;
    color: var(--fg);
    text-align: left;
  }

  .row:hover {
    background: var(--hover);
  }

  .row span {
    flex: 1;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
</style>
