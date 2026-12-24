<script lang="ts">
  import { Database, FilePlus } from '@lucide/svelte';
  import Popover from '../database/Popover.svelte';
  import { getAppUi } from '../ui.svelte';
  import { displayTitle } from '../workspace/workspace.svelte';
  import Keys from './Keys.svelte';
  import PageIcon from './PageIcon.svelte';

  interface Props {
    anchor: HTMLElement;
    onClose: () => void;
  }

  let { anchor, onClose }: Props = $props();
  const ui = getAppUi();
  let templates = $derived(ui.workspace.templates);

  function choose(make: () => unknown) {
    onClose();
    void make();
  }
</script>

<Popover {anchor} label="New" width="min(300px, calc(100vw - 16px))" {onClose}>
  <button type="button" class="kind" onclick={() => choose(() => ui.newPage())}>
    <span class="menu-icon"><FilePlus size={16} /></span>
    <span class="text"><b>Page</b><small>Write anything</small></span>
    <Keys combo="Ctrl+N" />
  </button>
  <button type="button" class="kind" onclick={() => choose(() => ui.newDatabase())}>
    <span class="menu-icon"><Database size={16} /></span>
    <span class="text"><b>Database</b><small>A table or board of pages</small></span>
  </button>
  <p class="head">From a template</p>
  {#each templates as t (t.id)}
    <button type="button" onclick={() => choose(() => ui.newFromTemplate(t.id))}>
      <PageIcon page={t} /><span class="name">{displayTitle(t)}</span>
    </button>
  {:else}
    <p class="hint">No templates yet. Choose <b>Use as template</b> in any page’s <b>⋯</b> menu to make one.</p>
  {/each}
</Popover>

<style>
  .kind {
    min-height: 46px;
  }

  .menu-icon {
    color: var(--accent);
  }

  .text {
    display: flex;
    flex: 1;
    flex-direction: column;
    line-height: 1.3;
  }

  .text b {
    font-weight: 600;
  }

  small {
    color: var(--muted);
    font-size: var(--text-sm);
  }

  .head {
    margin: 4px 0 0;
    padding: 8px 8px 2px;
    border-top: 1px solid var(--line);
    color: var(--muted);
    font-size: var(--text-sm);
    font-weight: 600;
  }

  .name {
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
  }

  .hint {
    margin: 0;
    padding: 2px 8px 6px;
    color: var(--muted);
    font-size: var(--text-sm);
    line-height: 1.45;
  }
</style>
