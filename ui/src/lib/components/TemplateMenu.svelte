<script lang="ts">
  import { FileText, LayoutTemplate } from '@lucide/svelte';
  import Popover from '../database/Popover.svelte';
  import { getAppUi } from '../ui.svelte';
  import { displayTitle } from '../workspace/workspace.svelte';

  interface Props {
    anchor: HTMLElement;
    parentId?: string | null;
    onClose: () => void;
  }

  let { anchor, parentId = null, onClose }: Props = $props();
  const ui = getAppUi();
  let templates = $derived(ui.workspace.templates);

  function use(id: string) {
    onClose();
    void ui.newFromTemplate(id, parentId);
  }
</script>

<Popover {anchor} label="New from template" width="min(300px, calc(100vw - 16px))" {onClose}>
  <p class="head">New page from a template</p>
  {#each templates as t (t.id)}
    <button type="button" onclick={() => use(t.id)}>
      <span class="icon" aria-hidden="true">{#if t.icon}{t.icon}{:else}<LayoutTemplate size={15} />{/if}</span>
      <span class="name">{displayTitle(t)}</span>
    </button>
  {:else}
    <p class="hint">
      <FileText size={15} />No templates yet. Open any page’s <b>⋯</b> menu and choose <b>Use as template</b>.
    </p>
  {/each}
  {#if templates.length}
    <p class="hint">To make your own, choose <b>Use as template</b> in any page’s <b>⋯</b> menu.</p>
  {/if}
</Popover>

<style>
  .head {
    margin: 0;
    padding: 4px 8px 2px;
    color: var(--muted);
    font-size: var(--text-sm);
    font-weight: 600;
  }

  .icon {
    display: grid;
    flex: none;
    place-items: center;
    width: 18px;
    color: var(--muted);
    font-family: 'Noto Color Emoji', 'Segoe UI Emoji', 'Apple Color Emoji', sans-serif;
  }

  .name {
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
  }

  .hint {
    display: flex;
    gap: 6px;
    margin: 4px 0 0;
    padding: 6px 8px 4px;
    border-top: 1px solid var(--line);
    color: var(--muted);
    font-size: var(--text-sm);
    line-height: 1.4;
  }

  .hint :global(svg) {
    flex: none;
    margin-top: 1px;
  }
</style>
