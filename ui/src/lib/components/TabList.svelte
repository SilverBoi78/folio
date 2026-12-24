<script lang="ts">
  import { House, ListChecks, Plus, Search, X } from '@lucide/svelte';
  import Popover from '../database/Popover.svelte';
  import { getAppUi } from '../ui.svelte';
  import PageIcon from './PageIcon.svelte';

  interface Props {
    anchor: HTMLElement;
    onClose: () => void;
  }

  let { anchor, onClose }: Props = $props();
  const ui = getAppUi();
  const tabs = ui.tabs;

  function pick(id: number) {
    onClose();
    ui.selectTab(id);
  }

  function add() {
    onClose();
    ui.newTab();
  }
</script>

<Popover {anchor} label="Open tabs" width="min(320px, calc(100vw - 16px))" {onClose}>
  <ul>
    {#each tabs.list as tab (tab.id)}
      {@const page = tab.place.page ? ui.workspace.byId.get(tab.place.page) : undefined}
      <li>
        <button type="button" class="tab" aria-current={tab.id === tabs.activeId ? 'true' : undefined} onclick={() => pick(tab.id)}>
          {#if tab.place.search !== null}<Search size={16} />{:else if tab.place.tasks}<ListChecks size={16} />{:else if page}<PageIcon
              {page}
              size={16}
            />{:else}<House size={16} />{/if}
          <span>{ui.placeName(tab.place)}</span>
        </button>
        <button type="button" class="close" aria-label="Close {ui.placeName(tab.place)}" onclick={() => ui.closeTab(tab.id)}><X size={16} /></button>
      </li>
    {/each}
  </ul>
  <button type="button" onclick={add}><Plus size={16} />New tab</button>
</Popover>

<style>
  ul {
    margin: 0;
    padding: 0;
    list-style: none;
  }

  li {
    display: flex;
    align-items: center;
  }

  .tab {
    flex: 1;
    min-width: 0;
  }

  .tab span {
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
  }

  .tab[aria-current='true'] {
    font-weight: 600;
  }

  .tab[aria-current='true'] :global(svg) {
    color: var(--accent);
  }

  .close {
    flex: none;
    justify-content: center;
    width: var(--touch-min);
  }
</style>
