<script lang="ts">
  import { FileText } from '@lucide/svelte';
  import { onMount } from 'svelte';
  import type { Backlink } from '../backend';
  import { getAppUi } from '../ui.svelte';
  import { displayTitle } from '../workspace/workspace.svelte';
  import Segments from './Segments.svelte';

  interface Props {
    pageId: string;
  }

  let { pageId }: Props = $props();
  const ui = getAppUi();
  const ws = ui.workspace;
  let backlinks = $state.raw<Backlink[]>([]);
  let seq = 0;

  let shown = $derived(backlinks.filter((b) => ws.byId.has(b.pageId) && !ws.isTrashed(b.pageId)));

  onMount(() => {
    void load();
    return ws.backend.onIndexChanged(() => void load());
  });

  async function load() {
    const mine = ++seq;
    try {
      const found = await ws.backend.backlinks(pageId);
      if (mine === seq) backlinks = found;
    } catch {
      if (mine === seq) backlinks = [];
    }
  }
</script>

{#if shown.length}
  <section class="backlinks" aria-labelledby="backlinks-title">
    <h2 id="backlinks-title">Linked from {shown.length} {shown.length === 1 ? 'page' : 'pages'}</h2>
    {#each shown as link (link.pageId)}
      {@const page = ws.byId.get(link.pageId)!}
      {@const trail = ws.ancestors(link.pageId)}
      <button type="button" class="bl" onclick={() => ui.open(link.pageId)}>
        <span class="bl-title">
          <span class="icon" aria-hidden="true">{#if page.icon}{page.icon}{:else}<FileText size={15} />{/if}</span>
          {#each trail as a (a.id)}<span class="crumb">{displayTitle(a)} ›</span>{/each}
          {displayTitle(page)}
        </span>
        {#each link.contexts as context, i (i)}
          <span class="bl-snip"><Segments segments={context} self={pageId} /></span>
        {/each}
      </button>
    {/each}
  </section>
{/if}

<style>
  .backlinks {
    display: flex;
    flex-direction: column;
    gap: 4px;
    margin-top: var(--space-2);
    padding-top: var(--space-4);
    border-top: 1px solid var(--line);
  }

  h2 {
    margin: 0 0 6px;
    color: var(--muted);
    font-family: var(--font-body);
    font-size: var(--text-ui);
    font-weight: 600;
  }

  .bl {
    display: flex;
    flex-direction: column;
    gap: 2px;
    margin-inline: -10px;
    padding: 8px 10px;
    border: 0;
    border-radius: var(--radius);
    background: none;
    text-align: left;
  }

  .bl:hover {
    background: var(--hover);
  }

  .bl-title {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
    font-size: var(--text-md);
    font-weight: 600;
  }

  .crumb {
    color: var(--muted);
    font-weight: 400;
  }

  .icon {
    display: inline-grid;
    place-items: center;
    width: 18px;
    color: var(--muted);
    font-family: 'Noto Color Emoji', 'Segoe UI Emoji', 'Apple Color Emoji', sans-serif;
  }

  .bl-snip {
    color: var(--muted);
    font-size: var(--text-ui);
    line-height: 1.5;
  }
</style>
