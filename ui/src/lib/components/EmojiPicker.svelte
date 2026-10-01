<script lang="ts">
  import { computePosition, flip, offset, shift } from '@floating-ui/dom';
  import { Search } from '@lucide/svelte';
  import { onMount } from 'svelte';
  import { EMOJI_GROUPS, randomEmoji, searchEmoji } from './emoji';

  interface Props {
    anchor: HTMLElement;
    /** Called with the chosen emoji, or '' to remove the icon. */
    onPick: (emoji: string) => void;
    onClose: () => void;
  }

  let { anchor, onPick, onClose }: Props = $props();

  let query = $state('');
  let panel: HTMLDivElement;
  let results = $derived(query.trim() ? searchEmoji(query) : null);

  onMount(() => {
    computePosition(anchor, panel, {
      strategy: 'fixed',
      placement: 'bottom-start',
      middleware: [offset(6), flip({ padding: 8 }), shift({ padding: 8 })],
    }).then(({ x, y }) => Object.assign(panel.style, { left: `${x}px`, top: `${y}px` }));
    panel.querySelector('input')?.focus();
  });

  function onKeydown(e: KeyboardEvent) {
    if (e.key === 'Escape') {
      e.stopPropagation();
      onClose();
    } else if (e.key === 'Enter' && results?.length) {
      e.preventDefault();
      onPick(results[0]);
    }
  }
</script>

<button class="backdrop" tabindex="-1" aria-label="Close icon picker" onclick={onClose}></button>
<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<div class="picker" role="dialog" aria-label="Choose an icon" tabindex="-1" bind:this={panel} onkeydown={onKeydown}>
  <div class="bar">
    <label class="search">
      <Search size={14} />
      <input placeholder="Search icons" aria-label="Search icons" bind:value={query} />
    </label>
    <button class="text-btn" onclick={() => onPick(randomEmoji())}>Random</button>
    <button class="text-btn" onclick={() => onPick('')}>Remove</button>
  </div>

  <div class="scroll">
    {#if results}
      <div class="grid">
        {#each results as e (e)}
          <button class="emoji" aria-label={e} onclick={() => onPick(e)}>{e}</button>
        {:else}
          <p class="none">No icons match “{query}”.</p>
        {/each}
      </div>
    {:else}
      {#each EMOJI_GROUPS as group (group.name)}
        <h3>{group.name}</h3>
        <div class="grid">
          {#each group.emoji as [e, words] (e)}
            <button class="emoji" aria-label={words.split(' ')[0]} title={words.split(' ')[0]} onclick={() => onPick(e)}
              >{e}</button
            >
          {/each}
        </div>
      {/each}
    {/if}
  </div>
</div>

<style>
  .backdrop {
    position: fixed;
    inset: 0;
    z-index: 44;
    border: 0;
    padding: 0;
    background: transparent;
  }

  .picker {
    position: fixed;
    z-index: 45;
    display: flex;
    flex-direction: column;
    width: min(340px, calc(100vw - 16px));
    height: min(360px, 70vh);
    border: 1px solid var(--line);
    border-radius: var(--radius-lg);
    background: var(--raised);
    box-shadow: var(--shadow);
    font-size: var(--text-ui);
  }

  .bar {
    display: flex;
    align-items: center;
    gap: 4px;
    padding: 8px;
    border-bottom: 1px solid var(--line);
  }

  .search {
    display: flex;
    flex: 1;
    align-items: center;
    gap: 6px;
    min-width: 0;
    height: 30px;
    padding: 0 8px;
    border: 1px solid var(--line);
    border-radius: var(--radius-sm);
    background: var(--bg);
    color: var(--muted);
  }

  .search input {
    flex: 1;
    min-width: 0;
    border: 0;
    outline: none;
    background: none;
    color: var(--fg);
  }

  .text-btn {
    height: 30px;
    padding: 0 8px;
    border: 0;
    border-radius: var(--radius-sm);
    background: none;
    color: var(--muted);
  }

  .text-btn:hover {
    background: var(--hover);
    color: var(--fg);
  }

  .scroll {
    flex: 1;
    overflow-y: auto;
    padding: 4px 8px 8px;
  }

  h3 {
    margin: 8px 4px 4px;
    color: var(--muted);
    font-size: var(--text-xs);
    font-weight: 600;
  }

  .grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(36px, 1fr));
  }

  .emoji {
    display: grid;
    place-items: center;
    height: 36px;
    padding: 0;
    border: 0;
    border-radius: var(--radius-sm);
    background: none;
    font-family: 'Noto Color Emoji', 'Segoe UI Emoji', 'Apple Color Emoji', sans-serif;
    font-size: 20px;
  }

  .emoji:hover,
  .emoji:focus-visible {
    background: var(--hover);
  }

  .none {
    grid-column: 1 / -1;
    margin: 12px 4px;
    color: var(--faint);
  }
</style>
