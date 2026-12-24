<script lang="ts">
  import { CalendarDays, House, Menu, Plus, Search } from '@lucide/svelte';
  import { today } from '../dates';
  import { hold } from '../touch/hold';
  import { getAppUi } from '../ui.svelte';
  import NewMenu from './NewMenu.svelte';

  interface Props {
    pagesOpen: boolean;
    onPages: () => void;
  }

  let { pagesOpen, onPages }: Props = $props();
  const ui = getAppUi();
  let newAnchor = $state<HTMLElement | null>(null);
  let onStart = $derived(!ui.currentId && !ui.tasksOpen && ui.searchQuery === null);
  let onToday = $derived(!!ui.shownPage && ui.workspace.dailyNotes.get(today()) === ui.shownPage);
</script>

<nav class="bottom" aria-label="Main">
  <button class:active={onStart} aria-current={onStart ? 'page' : undefined} onclick={() => ui.open(null)}>
    <House size={21} /><span>Start</span>
  </button>
  <button aria-haspopup="dialog" class:active={ui.searchQuery !== null} onclick={() => (ui.palette = 'pages')}>
    <Search size={21} /><span>Search</span>
  </button>
  {#if ui.canEdit}
    <button
      class="new"
      onclick={() => ui.newPage()}
      oncontextmenu={(e) => {
        e.preventDefault();
        newAnchor = e.currentTarget;
      }}
      use:hold={{ pick: (target) => target.closest('button'), hold: (el) => (newAnchor = el) }}
    >
      <span class="plus"><Plus size={22} /></span><span>New</span>
    </button>
  {/if}
  <button class:active={onToday} aria-current={onToday ? 'page' : undefined} onclick={() => ui.openDaily()}>
    <CalendarDays size={21} /><span>Today</span>
  </button>
  <button aria-expanded={pagesOpen} onclick={onPages}>
    <Menu size={21} /><span>Pages</span>
  </button>
</nav>

{#if newAnchor}
  <NewMenu anchor={newAnchor} onClose={() => (newAnchor = null)} />
{/if}

<style>
  .bottom {
    display: flex;
    flex: none;
    padding: 5px 4px calc(5px + env(safe-area-inset-bottom));
    touch-action: manipulation;
  }

  button {
    display: flex;
    flex: 1 1 0;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 3px;
    min-width: 0;
    min-height: 52px;
    padding: 0;
    border: 0;
    border-radius: var(--radius);
    background: none;
    color: var(--muted);
    font-size: 11.5px;
    font-weight: 560;
    line-height: 1.2;
    user-select: none;
    -webkit-touch-callout: none;
  }

  button:active {
    background: var(--side-hover);
  }

  .active {
    color: var(--fg);
  }

  .active :global(svg) {
    color: var(--accent);
  }

  .new {
    color: var(--fg);
  }

  .plus {
    display: grid;
    place-items: center;
    width: 44px;
    height: 27px;
    margin: -3px 0;
    border-radius: 14px;
    background: var(--accent);
    color: var(--accent-fg);
  }

  .new :global(.plus + span) {
    margin-top: 1px;
  }
</style>
