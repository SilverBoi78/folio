<script lang="ts">
  import { ArrowLeft, ArrowRight, House, ListChecks, PanelLeftOpen, Plus, Search, X } from '@lucide/svelte';
  import type { Place, Tab } from '../tabs.svelte';
  import { getAppUi } from '../ui.svelte';
  import { displayTitle } from '../workspace/workspace.svelte';
  import PageIcon from './PageIcon.svelte';

  interface Props {
    sidebarVisible: boolean;
    onShowSidebar: () => void;
  }

  let { sidebarVisible, onShowSidebar }: Props = $props();
  const ui = getAppUi();
  const tabs = ui.tabs;
  let strip = $state<HTMLElement>();
  let dragging = $state<number | null>(null);
  let canGoBack = $derived(tabs.canGo('back', ui.usable));
  let canGoForward = $derived(tabs.canGo('forward', ui.usable));

  $effect(() => {
    const id = tabs.activeId;
    strip?.querySelector(`[data-tab="${id}"]`)?.scrollIntoView({ block: 'nearest', inline: 'nearest' });
  });

  function label(place: Place): string {
    if (place.search !== null) return 'Search';
    if (place.tasks) return 'Tasks';
    return place.page ? displayTitle(ui.workspace.byId.get(place.page)) : 'Start';
  }

  function onAuxClick(e: MouseEvent, tab: Tab) {
    if (e.button !== 1) return;
    e.preventDefault();
    ui.closeTab(tab.id);
  }

  function onDragOver(e: DragEvent, index: number) {
    if (dragging === null) return;
    e.preventDefault();
    ui.moveTab(dragging, index);
  }

  function onWheel(e: WheelEvent) {
    if (strip && !e.deltaX) strip.scrollLeft += e.deltaY;
  }
</script>

<div class="strip">
  <div class="travel">
    {#if !sidebarVisible}
      <button class="icon-btn" aria-label="Show sidebar" title="Show sidebar (Ctrl+\)" onclick={onShowSidebar}>
        <PanelLeftOpen size={16} />
      </button>
    {/if}
    <button class="icon-btn" aria-label="Back" title="Back (Alt+←)" disabled={!canGoBack} onclick={() => ui.travel('back')}>
      <ArrowLeft size={16} />
    </button>
    <button class="icon-btn" aria-label="Forward" title="Forward (Alt+→)" disabled={!canGoForward} onclick={() => ui.travel('forward')}>
      <ArrowRight size={16} />
    </button>
  </div>

  <nav class="tabs" aria-label="Open tabs" bind:this={strip} onwheel={onWheel}>
    <ul>
      {#each tabs.list as tab, i (tab.id)}
        {@const active = tab.id === tabs.activeId}
        {@const page = tab.place.page ? ui.workspace.byId.get(tab.place.page) : undefined}
        <li
          class="tab"
          class:active
          class:dragging={dragging === tab.id}
          data-tab={tab.id}
          draggable="true"
          ondragstart={(e) => {
            dragging = tab.id;
            if (e.dataTransfer) e.dataTransfer.effectAllowed = 'move';
          }}
          ondragover={(e) => onDragOver(e, i)}
          ondragend={() => (dragging = null)}
        >
          <button
            class="tab-main"
            aria-current={active ? 'true' : undefined}
            title={label(tab.place)}
            onclick={() => ui.selectTab(tab.id)}
            onauxclick={(e) => onAuxClick(e, tab)}
          >
            {#if tab.place.search !== null}<Search size={14} />{:else if tab.place.tasks}<ListChecks size={14} />{:else if page}<PageIcon
                {page}
                size={14}
              />{:else}<House size={14} />{/if}
            <span class="tab-label">{label(tab.place)}</span>
          </button>
          {#if tabs.list.length > 1 || tab.place.page}
            <button class="tab-close" aria-label="Close {label(tab.place)}" title="Close tab (Ctrl+W)" onclick={() => ui.closeTab(tab.id)}
              ><X size={13} /></button
            >
          {/if}
        </li>
      {/each}
    </ul>
    <button class="icon-btn new-tab" aria-label="New tab" title="New tab (Ctrl+T)" onclick={() => ui.newTab()}><Plus size={16} /></button>
  </nav>
</div>

<style>
  .strip {
    display: flex;
    flex: none;
    align-items: stretch;
    height: var(--strip-height);
    padding: 6px var(--desk-gap) 0;
    font-size: var(--text-ui);
  }

  .travel {
    display: flex;
    flex: none;
    align-items: center;
    padding-right: 8px;
    --hover: var(--side-hover);
  }

  .travel .icon-btn:disabled {
    color: var(--faint);
    opacity: 0.45;
  }

  .travel .icon-btn:disabled:hover {
    background: none;
  }

  .tabs {
    display: flex;
    flex: 1;
    align-items: stretch;
    min-width: 0;
    overflow-x: auto;
    overflow-y: hidden;
    scrollbar-width: none;
    --hover: var(--side-hover);
  }

  ul {
    display: flex;
    min-width: 0;
    margin: 0;
    padding: 0 var(--radius-tab);
    list-style: none;
  }

  .tab {
    position: relative;
    display: flex;
    flex: 0 1 auto;
    align-items: center;
    min-width: 84px;
    max-width: 220px;
    padding-bottom: 2px;
    color: var(--muted);
  }

  .tab:not(.active) {
    animation: tab-in var(--dur) var(--ease-out);
  }

  @keyframes tab-in {
    from {
      opacity: 0;
      transform: translateY(6px);
    }
  }

  .tab::before {
    content: '';
    position: absolute;
    inset: 0 1px 4px;
    border-radius: var(--radius-tab);
    transition: background var(--dur-fast) var(--ease);
  }

  .tab:not(.active):hover::before {
    background: var(--side-hover);
  }

  .tab:not(.active) + .tab:not(.active)::after {
    content: '';
    position: absolute;
    top: 10px;
    bottom: 13px;
    left: 0;
    width: 1px;
    background: color-mix(in srgb, var(--muted) 30%, transparent);
  }

  .tab.active {
    z-index: 1;
    color: var(--fg);
  }

  .tab.active::before {
    inset: 0;
    border-radius: var(--radius-tab) var(--radius-tab) 0 0;
    background: var(--bg);
  }

  .tab.active::after {
    content: '';
    position: absolute;
    bottom: 0;
    left: calc(-1 * var(--radius-tab));
    width: calc(100% + 2 * var(--radius-tab));
    height: var(--radius-tab);
    background:
      radial-gradient(circle at 0 0, transparent calc(var(--radius-tab) - 0.5px), var(--bg) var(--radius-tab)) 0 0 / var(--radius-tab) 100% no-repeat,
      radial-gradient(circle at 100% 0, transparent calc(var(--radius-tab) - 0.5px), var(--bg) var(--radius-tab)) 100% 0 / var(--radius-tab) 100%
        no-repeat;
    pointer-events: none;
  }

  .tab.dragging {
    opacity: 0.6;
  }

  .tab-main {
    position: relative;
    z-index: 1;
    display: flex;
    flex: 1;
    align-items: center;
    gap: 6px;
    min-width: 0;
    height: 100%;
    padding: 0 4px 0 10px;
    border: 0;
    border-radius: var(--radius-tab);
    background: none;
    color: inherit;
    text-align: left;
    outline-offset: -3px;
  }

  .tab.active .tab-main {
    font-weight: 560;
  }

  .tab-main :global(svg) {
    flex: none;
  }

  .tab-label {
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
  }

  .tab-close {
    position: relative;
    z-index: 1;
    display: grid;
    flex: none;
    place-items: center;
    width: 24px;
    height: 24px;
    margin-right: 5px;
    padding: 0;
    border: 0;
    border-radius: var(--radius-sm);
    background: none;
    color: var(--muted);
    opacity: 0;
  }

  .tab:hover .tab-close,
  .tab.active .tab-close,
  .tab-close:focus-visible {
    opacity: 1;
  }

  .tab-close:hover {
    background: color-mix(in srgb, var(--fg) 12%, transparent);
    color: var(--fg);
  }

  .new-tab {
    position: sticky;
    right: 0;
    align-self: center;
    margin-bottom: 4px;
    background: var(--side);
  }

  .new-tab:hover {
    background: var(--side-hover);
  }

  @media (max-width: 760px) {
    .strip {
      padding-inline: 4px;
    }
  }
</style>
