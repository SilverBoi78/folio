<script lang="ts">
  import { computePosition, flip, offset, shift } from '@floating-ui/dom';
  import { FileText, RotateCcw, Trash, X } from '@lucide/svelte';
  import { onMount } from 'svelte';
  import { getAppUi } from '../ui.svelte';
  import { displayTitle } from '../workspace/workspace.svelte';

  interface Props {
    anchor: HTMLElement;
    onClose: () => void;
  }

  let { anchor, onClose }: Props = $props();
  const ui = getAppUi();
  let panel: HTMLDivElement;
  /** Deleting forever asks once more: the id waiting for that second click. */
  let confirming = $state<string | null>(null);

  onMount(() => {
    computePosition(anchor, panel, {
      strategy: 'fixed',
      placement: 'right-end',
      middleware: [offset(8), flip({ padding: 8 }), shift({ padding: 8 })],
    }).then(({ x, y }) => Object.assign(panel.style, { left: `${x}px`, top: `${y}px` }));
    panel.querySelector<HTMLElement>('button')?.focus();
  });

  function when(ms: number): string {
    const d = new Date(ms);
    const today = new Date();
    return d.toDateString() === today.toDateString()
      ? d.toLocaleTimeString([], { hour: 'numeric', minute: '2-digit' })
      : d.toLocaleDateString([], { month: 'short', day: 'numeric' });
  }

  async function deleteForever(id: string) {
    if (confirming !== id) {
      confirming = id;
      return;
    }
    confirming = null;
    await ui.run('delete-forever', id);
  }

  async function emptyTrash() {
    if (confirming !== '*') {
      confirming = '*';
      return;
    }
    confirming = null;
    const removed = ui.currentId && ui.workspace.isTrashed(ui.currentId);
    await ui.workspace.emptyTrash();
    if (removed) ui.open(ui.workspace.tree[0]?.page.id ?? null);
  }

  function onKeydown(e: KeyboardEvent) {
    if (e.key === 'Escape') {
      e.stopPropagation();
      onClose();
    }
  }
</script>

<button class="backdrop" tabindex="-1" aria-label="Close trash" onclick={onClose}></button>
<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<div class="panel" role="dialog" aria-labelledby="trash-title" tabindex="-1" bind:this={panel} onkeydown={onKeydown}>
  <header>
    <h2 id="trash-title">Trash</h2>
    <button class="icon-btn" aria-label="Close" onclick={onClose}><X size={16} /></button>
  </header>

  {#if ui.workspace.trash.length}
    <ul>
      {#each ui.workspace.trash as page (page.id)}
        <li>
          <button
            class="open"
            onclick={() => {
              ui.open(page.id);
              onClose();
            }}
          >
            <span class="icon" aria-hidden="true">{#if page.icon}{page.icon}{:else}<FileText size={15} />{/if}</span>
            <span class="title">{displayTitle(page)}</span>
            <small>{when(page.trashedAt ?? 0)}</small>
          </button>
          <button class="act" title="Restore" aria-label="Restore {displayTitle(page)}" onclick={() => ui.run('restore', page.id)}
            ><RotateCcw size={15} /></button
          >
          <button
            class="act danger"
            class:confirm={confirming === page.id}
            title="Delete forever"
            aria-label={confirming === page.id ? `Confirm deleting ${displayTitle(page)} forever` : `Delete ${displayTitle(page)} forever`}
            onclick={() => deleteForever(page.id)}
          >
            {#if confirming === page.id}Delete?{:else}<Trash size={15} />{/if}
          </button>
        </li>
      {/each}
    </ul>
    <footer>
      <p>Subpages go with their parent. Deleting forever can't be undone.</p>
      <button class="empty" class:confirm={confirming === '*'} onclick={emptyTrash}>
        {confirming === '*' ? 'Click again to empty' : 'Empty trash'}
      </button>
    </footer>
  {:else}
    <p class="none">The trash is empty. Pages you delete wait here until you empty it.</p>
  {/if}
</div>

<style>
  .backdrop {
    position: fixed;
    inset: 0;
    z-index: 30;
    border: 0;
    padding: 0;
    background: transparent;
  }

  .panel {
    position: fixed;
    z-index: 31;
    display: flex;
    flex-direction: column;
    width: min(360px, calc(100vw - 16px));
    max-height: min(480px, 80vh);
    padding: var(--space-3);
    border: 1px solid var(--line);
    border-radius: var(--radius-lg);
    background: var(--raised);
    box-shadow: var(--shadow);
    font-size: var(--text-ui);
  }

  header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    margin: -2px -2px var(--space-2) 4px;
  }

  h2 {
    margin: 0;
    font-size: var(--text-lg);
    font-weight: 600;
  }

  ul {
    flex: 1;
    min-height: 0;
    margin: 0;
    padding: 0;
    overflow-y: auto;
    list-style: none;
  }

  li {
    display: flex;
    align-items: center;
    gap: 2px;
    border-radius: var(--radius-item);
  }

  li:hover {
    background: var(--hover);
  }

  .open {
    display: flex;
    flex: 1;
    align-items: center;
    gap: 8px;
    min-width: 0;
    min-height: var(--touch-min);
    padding: 0 6px;
    border: 0;
    background: none;
    text-align: left;
  }

  .icon {
    display: grid;
    place-items: center;
    width: 18px;
    color: var(--muted);
    font-family: 'Noto Color Emoji', 'Segoe UI Emoji', 'Apple Color Emoji', sans-serif;
  }

  .title {
    flex: 1;
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
  }

  small {
    color: var(--faint);
    font-size: var(--text-xs);
    white-space: nowrap;
  }

  .act {
    display: grid;
    place-items: center;
    min-width: 28px;
    height: 28px;
    padding: 0 4px;
    border: 0;
    border-radius: var(--radius-sm);
    background: none;
    color: var(--muted);
    white-space: nowrap;
  }

  .act:hover {
    background: var(--active-bg);
    color: var(--fg);
  }

  .danger:hover,
  .confirm {
    color: var(--tag-rose-fg);
  }

  .confirm {
    background: var(--tag-rose-bg);
    font-size: var(--text-sm);
    font-weight: 600;
  }

  footer {
    display: flex;
    align-items: center;
    gap: var(--space-3);
    margin-top: var(--space-2);
    padding-top: var(--space-3);
    border-top: 1px solid var(--line);
  }

  footer p {
    flex: 1;
    margin: 0;
    color: var(--faint);
    font-size: var(--text-sm);
  }

  .empty {
    flex: none;
    min-height: var(--touch-min);
    padding: 0 10px;
    border: 1px solid var(--line);
    border-radius: var(--radius-sm);
    background: none;
  }

  .empty:hover {
    background: var(--hover);
  }

  .empty.confirm {
    border-color: transparent;
  }

  .none {
    margin: 4px;
    color: var(--muted);
  }
</style>
