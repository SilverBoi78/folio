<script lang="ts">
  import type { Segment } from '../backend';
  import { getAppUi } from '../ui.svelte';
  import { displayTitle } from '../workspace/workspace.svelte';

  interface Props {
    segments: Segment[];
    self?: string;
  }

  let { segments, self }: Props = $props();
  const ui = getAppUi();
</script>

{#each segments as s, i (i)}{#if 'hit' in s}<mark>{s.hit}</mark>{:else if 'link' in s}{@const p =
      ui.workspace.byId.get(s.link)}<span class="ref" class:self={s.link === self}
      >{#if p?.icon}<span class="emo">{p.icon}</span>{/if}{p ? displayTitle(p) : 'Deleted page'}</span
    >{:else}{s.text}{/if}{/each}

<style>
  mark,
  .self {
    border-radius: 3px;
    background: var(--accent-soft);
    color: var(--fg);
  }

  mark {
    padding: 0 1px;
  }

  .ref {
    color: var(--fg);
    font-weight: 500;
    text-decoration: underline;
    text-decoration-color: var(--faint);
    text-underline-offset: 3px;
  }

  .self {
    padding: 0 2px;
    text-decoration: none;
  }

  .emo {
    margin-right: 3px;
    font-family: 'Noto Color Emoji', 'Segoe UI Emoji', 'Apple Color Emoji', sans-serif;
    font-size: 0.92em;
  }
</style>
