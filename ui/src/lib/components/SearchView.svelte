<script lang="ts">
  import { FileText, Search } from '@lucide/svelte';
  import { onMount, tick } from 'svelte';
  import type { SearchHit } from '../backend';
  import { message } from '../errors';
  import { highlightTerms } from '../search/fuzzy';
  import { getAppUi } from '../ui.svelte';
  import { displayTitle } from '../workspace/workspace.svelte';
  import Segments from './Segments.svelte';

  const LIMIT = 100;
  const DELAY_MS = 120;

  const ui = getAppUi();
  const ws = ui.workspace;
  let input = $state<HTMLInputElement>();
  let list = $state<HTMLUListElement>();
  let hits = $state.raw<SearchHit[]>([]);
  let searched = $state<string | null>(null);
  let failed = $state<string | null>(null);
  let seq = 0;

  let query = $derived(ui.searchQuery ?? '');
  let shown = $derived(hits.filter((h) => ws.byId.has(h.pageId)));

  onMount(() => {
    input?.focus();
    const off = ws.backend.onIndexChanged(() => run(query));
    return off;
  });

  $effect(() => {
    const q = query;
    const timer = setTimeout(() => run(q), DELAY_MS);
    return () => clearTimeout(timer);
  });

  async function run(q: string) {
    const mine = ++seq;
    if (!q.trim()) {
      hits = [];
      searched = null;
      failed = null;
      return;
    }
    try {
      const found = await ws.backend.search(q, LIMIT);
      if (mine !== seq) return;
      hits = found;
      searched = q;
      failed = null;
    } catch (e) {
      if (mine === seq) failed = message(e);
    }
  }

  function onInputKeydown(e: KeyboardEvent) {
    if (e.key === 'ArrowDown') {
      e.preventDefault();
      list?.querySelector<HTMLButtonElement>('button')?.focus();
    } else if (e.key === 'Enter' && shown[0]) {
      e.preventDefault();
      ui.open(shown[0].pageId);
    } else if (e.key === 'Escape') {
      e.preventDefault();
      close();
    }
  }

  function onListKeydown(e: KeyboardEvent) {
    const buttons = [...(list?.querySelectorAll<HTMLButtonElement>('button') ?? [])];
    const i = buttons.indexOf(document.activeElement as HTMLButtonElement);
    if (e.key === 'ArrowDown') {
      e.preventDefault();
      buttons[Math.min(i + 1, buttons.length - 1)]?.focus();
    } else if (e.key === 'ArrowUp') {
      e.preventDefault();
      if (i <= 0) input?.focus();
      else buttons[i - 1]?.focus();
    } else if (e.key === 'Escape') {
      e.preventDefault();
      close();
    }
  }

  function close() {
    ui.searchQuery = null;
    tick().then(() => document.querySelector<HTMLElement>('.page [aria-label="Page content"]')?.focus());
  }
</script>

<div class="scroll">
  <section class="search" aria-labelledby="search-title">
    <h1 id="search-title">Search</h1>
    <div class="box">
      <Search size={18} />
      <input
        bind:this={input}
        value={query}
        oninput={(e) => (ui.searchQuery = e.currentTarget.value)}
        onkeydown={onInputKeydown}
        type="search"
        placeholder="Search the text of every page"
        aria-label="Search the text of every page"
        aria-controls="search-results"
        spellcheck="false"
        autocomplete="off"
      />
    </div>

    {#if failed}
      <p class="note error" role="alert">Search didn't work: {failed}</p>
    {:else if !query.trim()}
      <p class="note">Finds words anywhere in your pages, including the start of words: <b>gard</b> finds “garden”.</p>
      <p class="note faint">To jump to a page by its title, press <kbd>Ctrl</kbd> <kbd>K</kbd> from anywhere.</p>
    {:else if searched !== null}
      <p class="note" role="status">
        {#if shown.length}{shown.length === LIMIT ? `The first ${LIMIT}` : shown.length}
          {shown.length === 1 ? 'page contains' : 'pages contain'} “{searched}”{:else}No pages contain “{searched}”.{/if}
      </p>
    {/if}

    {#if query.trim() && shown.length}
      <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
      <ul id="search-results" bind:this={list} onkeydown={onListKeydown}>
        {#each shown as hit (hit.pageId)}
          {@const page = ws.byId.get(hit.pageId)!}
          {@const path = ws.path(hit.pageId)}
          <li>
            <button type="button" onclick={() => ui.open(hit.pageId)}>
              <span class="title">
                <span class="icon" aria-hidden="true">{#if page.icon}{page.icon}{:else}<FileText size={15} />{/if}</span>
                {#each highlightTerms(displayTitle(page), searched ?? '') as part, i (i)}{#if part.hit}<mark
                      >{part.text}</mark
                    >{:else}{part.text}{/if}{/each}
                {#if path}<small>{path}</small>{/if}
              </span>
              {#if hit.snippet.length}<span class="snippet"><Segments segments={hit.snippet} /></span>{/if}
            </button>
          </li>
        {/each}
      </ul>
    {/if}
  </section>
</div>

<style>
  .scroll {
    flex: 1;
    min-height: 0;
    overflow: auto;
  }

  .search {
    max-width: var(--page-width);
    margin-inline: auto;
    padding: var(--space-10) var(--space-16) var(--space-16);
  }

  h1 {
    margin: 0 0 var(--space-4);
    font-family: var(--font-title);
    font-size: calc(var(--title-size) * 0.8);
    font-weight: var(--title-weight);
    letter-spacing: var(--title-track);
  }

  .box {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 0 12px;
    border: 1px solid var(--line);
    border-radius: var(--radius);
    background: var(--raised);
  }

  .box:focus-within {
    border-color: var(--accent);
  }

  .box :global(svg) {
    flex: none;
    color: var(--muted);
  }

  input {
    flex: 1;
    min-width: 0;
    min-height: 42px;
    border: 0;
    outline: none;
    background: none;
    font-size: var(--text-lg);
  }

  input::-webkit-search-cancel-button {
    display: none;
  }

  .note {
    margin: var(--space-4) 0 0;
    color: var(--muted);
  }

  .faint {
    color: var(--muted);
  }

  .error {
    color: var(--tag-rose-fg);
  }

  ul {
    display: flex;
    flex-direction: column;
    gap: 2px;
    margin: var(--space-3) 0 0;
    padding: 0;
    list-style: none;
  }

  li button {
    display: flex;
    flex-direction: column;
    gap: 3px;
    width: 100%;
    margin-inline: -10px;
    padding: 9px 10px;
    border: 0;
    border-radius: var(--radius);
    background: none;
    text-align: left;
    box-sizing: content-box;
  }

  li button:hover,
  li button:focus-visible {
    background: var(--hover);
  }

  li button:focus-visible {
    outline-offset: -2px;
  }

  .title {
    display: flex;
    align-items: baseline;
    gap: 6px;
    min-width: 0;
    font-size: var(--text-md);
    font-weight: 600;
  }

  .title small {
    overflow: hidden;
    color: var(--muted);
    font-size: var(--text-sm);
    font-weight: 400;
    white-space: nowrap;
    text-overflow: ellipsis;
  }

  .icon {
    display: inline-grid;
    place-items: center;
    align-self: center;
    width: 18px;
    color: var(--muted);
    font-family: 'Noto Color Emoji', 'Segoe UI Emoji', 'Apple Color Emoji', sans-serif;
  }

  .snippet {
    color: var(--muted);
    font-size: var(--text-ui);
    line-height: 1.5;
  }

  mark {
    border-radius: 3px;
    background: var(--accent-soft);
    color: var(--fg);
  }

  @media (max-width: 760px) {
    .search {
      padding: var(--space-8) var(--space-5) var(--space-12);
    }
  }
</style>
