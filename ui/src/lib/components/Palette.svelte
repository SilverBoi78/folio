<script lang="ts">
  import { ChevronRight, FilePlus, FileText, Search, SquareTerminal, TextSearch } from '@lucide/svelte';
  import { onMount, tick, untrack } from 'svelte';
  import type { SearchHit, Segment } from '../backend';
  import type { Command } from '../commands';
  import { fuzzyMatch, highlightIndices } from '../search/fuzzy';
  import { rankPages } from '../search/pageSearch';
  import { getAppUi } from '../ui.svelte';
  import { displayTitle } from '../workspace/workspace.svelte';
  import Segments from './Segments.svelte';

  interface Props {
    mode: 'pages' | 'commands';
    commands: Command[];
    onClose: () => void;
  }

  type Row =
    | { kind: 'page'; key: string; id: string; title: Segment[]; icon: string; path: string }
    | { kind: 'text'; key: string; id: string; title: string; icon: string; path: string; snippet: Segment[] }
    | { kind: 'create'; key: string; title: string }
    | { kind: 'search'; key: string; query: string }
    | { kind: 'command'; key: string; command: Command; title: Segment[] };

  const PAGE_ROWS = 8;
  const TEXT_ROWS = 5;
  const SEARCH_DELAY_MS = 120;

  let { mode, commands, onClose }: Props = $props();
  const ui = getAppUi();
  const ws = ui.workspace;

  let input = $state<HTMLInputElement>();
  let list = $state<HTMLDivElement>();
  let query = $state('');
  let active = $state(0);
  let textHits = $state.raw<SearchHit[]>([]);
  let previousFocus: HTMLElement | null = null;
  let searchSeq = 0;

  let commandMode = $derived(query.startsWith('>'));
  let term = $derived(commandMode ? query.slice(1).trim() : query.trim());

  let groups = $derived.by((): { label: string; rows: Row[] }[] => {
    if (commandMode) return [{ label: 'Commands', rows: commandRows(term) }];
    const live = ws.pages.filter((p) => !ws.isTrashed(p.id) && p.id !== (term ? null : ui.currentId));
    const ranked = rankPages(live, term, ui.recent, PAGE_ROWS, displayTitle);
    const pageRows: Row[] = ranked.map(({ page, indices }) => ({
      kind: 'page',
      key: `page:${page.id}`,
      id: page.id,
      title: toSegments(highlightIndices(displayTitle(page), indices)),
      icon: page.icon,
      path: ws.path(page.id),
    }));
    if (!term) return [{ label: pageRows.length ? 'Recent' : '', rows: pageRows }];

    const shown = new Set(ranked.map((r) => r.page.id));
    const textRows: Row[] = textHits
      .filter((h) => !shown.has(h.pageId) && ws.byId.has(h.pageId))
      .slice(0, TEXT_ROWS)
      .map((h) => {
        const page = ws.byId.get(h.pageId)!;
        return {
          kind: 'text',
          key: `text:${h.pageId}`,
          id: h.pageId,
          title: displayTitle(page),
          icon: page.icon,
          path: ws.path(h.pageId),
          snippet: h.snippet,
        };
      });
    const extra: Row[] = [];
    if (!ws.findByTitle(term)) extra.push({ kind: 'create', key: 'create', title: term });
    extra.push({ kind: 'search', key: 'search', query: term });
    return [
      { label: 'Pages', rows: pageRows },
      { label: 'Found in text', rows: textRows },
      { label: '', rows: extra },
    ].filter((g) => g.rows.length);
  });

  let rows = $derived(groups.flatMap((g) => g.rows));

  function commandRows(q: string): Row[] {
    const scored = commands
      .map((command) => {
        const match = fuzzyMatch(q, command.title);
        if (match) return { command, score: match.score, indices: match.indices };
        const keyword = q && command.keywords?.some((k) => k.startsWith(q.toLowerCase()));
        return keyword ? { command, score: -100, indices: [] } : null;
      })
      .filter((m) => m !== null);
    if (q) scored.sort((a, b) => b.score - a.score);
    return scored.map(({ command, indices }) => ({
      kind: 'command',
      key: `command:${command.id}`,
      command,
      title: toSegments(highlightIndices(command.title, indices)),
    }));
  }

  function toSegments(parts: { text: string; hit: boolean }[]): Segment[] {
    return parts.map((p) => (p.hit ? { hit: p.text } : { text: p.text }));
  }

  onMount(() => {
    previousFocus = document.activeElement instanceof HTMLElement ? document.activeElement : null;
  });

  $effect(() => {
    const wanted = mode;
    untrack(() => {
      if ((wanted === 'commands') !== query.startsWith('>')) query = wanted === 'commands' ? '> ' : '';
    });
    input?.focus();
  });

  $effect(() => {
    const typed = commandMode ? 'commands' : 'pages';
    untrack(() => {
      if (ui.palette && ui.palette !== typed) ui.palette = typed;
    });
  });

  $effect(() => {
    void term;
    void commandMode;
    active = 0;
  });

  $effect(() => {
    const q = term;
    const seq = ++searchSeq;
    if (commandMode || !q) {
      textHits = [];
      return;
    }
    const timer = setTimeout(() => {
      ws.backend
        .search(q, PAGE_ROWS + TEXT_ROWS)
        .then((hits) => seq === searchSeq && (textHits = hits))
        .catch(() => seq === searchSeq && (textHits = []));
    }, SEARCH_DELAY_MS);
    return () => clearTimeout(timer);
  });

  $effect(() => {
    if (active >= rows.length) active = Math.max(0, rows.length - 1);
  });

  $effect(() => {
    void active;
    tick().then(() => list?.querySelector('[aria-selected="true"]')?.scrollIntoView({ block: 'nearest' }));
  });

  function dismiss() {
    onClose();
    previousFocus?.focus();
  }

  function run(row: Row | undefined) {
    if (!row) return;
    switch (row.kind) {
      case 'page':
      case 'text':
        onClose();
        ui.open(row.id);
        break;
      case 'create':
        onClose();
        ui.open(ui.createTitled(row.title));
        break;
      case 'search':
        ui.openSearch(row.query);
        break;
      case 'command':
        onClose();
        void row.command.run();
        break;
    }
  }

  function onKeydown(e: KeyboardEvent) {
    const count = rows.length;
    if (e.key === 'ArrowDown') {
      e.preventDefault();
      if (count) active = (active + 1) % count;
    } else if (e.key === 'ArrowUp') {
      e.preventDefault();
      if (count) active = (active - 1 + count) % count;
    } else if (e.key === 'Enter') {
      e.preventDefault();
      run(rows[active]);
    } else if (e.key === 'Escape') {
      e.preventDefault();
      e.stopPropagation();
      dismiss();
    } else if (e.key === 'Tab') {
      e.preventDefault();
    }
  }
</script>

<div
  class="scrim"
  role="presentation"
  onmousedown={(e) => {
    if (e.target === e.currentTarget) dismiss();
  }}
>
  <div class="palette" role="dialog" aria-modal="true" aria-label={commandMode ? 'Command palette' : 'Quick switcher'}>
    <div class="pal-input">
      {#if commandMode}<ChevronRight size={18} />{:else}<Search size={18} />{/if}
      <input
        bind:this={input}
        bind:value={query}
        role="combobox"
        aria-expanded="true"
        aria-controls="palette-list"
        aria-autocomplete="list"
        aria-activedescendant={rows.length ? `palette-row-${active}` : undefined}
        aria-label={commandMode ? 'Type a command' : 'Find a page'}
        placeholder={commandMode ? 'Type a command' : 'Search pages'}
        spellcheck="false"
        autocomplete="off"
        onkeydown={onKeydown}
      />
      <kbd class="esc">Esc</kbd>
    </div>

    <div class="pal-list" id="palette-list" role="listbox" aria-label={commandMode ? 'Commands' : 'Pages'} bind:this={list}>
      {#each groups as group (group.label)}
        {#if group.label}<div class="pal-group" role="presentation">{group.label}</div>{/if}
        {#each group.rows as row (row.key)}
          {@const i = rows.indexOf(row)}
          <button
            type="button"
            id="palette-row-{i}"
            role="option"
            tabindex="-1"
            aria-selected={i === active}
            class="pal-row"
            class:muted={row.kind === 'create' || row.kind === 'search'}
            onmousedown={(e) => e.preventDefault()}
            onmousemove={() => (active = i)}
            onclick={() => run(row)}
          >
            {#if row.kind === 'page' || row.kind === 'text'}
              <span class="pal-icon emo" aria-hidden="true">{#if row.icon}{row.icon}{:else}<FileText size={16} />{/if}</span>
              <span class="pal-main">
                <span class="pal-title">{#if row.kind === 'page'}<Segments segments={row.title} />{:else}{row.title}{/if}</span>
                {#if row.kind === 'text'}<small><Segments segments={row.snippet} /></small>{/if}
              </span>
              {#if row.path}<span class="pal-path">{row.path}</span>{/if}
            {:else if row.kind === 'create'}
              <span class="pal-icon" aria-hidden="true"><FilePlus size={16} /></span>
              <span class="pal-main">Create a page called “{row.title}”</span>
            {:else if row.kind === 'search'}
              <span class="pal-icon" aria-hidden="true"><TextSearch size={16} /></span>
              <span class="pal-main">Search every page for “{row.query}”</span>
              <kbd class="pal-hint">Ctrl Shift F</kbd>
            {:else}
              <span class="pal-icon" aria-hidden="true"><SquareTerminal size={16} /></span>
              <span class="pal-main"><span class="pal-title"><Segments segments={row.title} /></span></span>
              {#if row.command.shortcut}<kbd class="pal-hint">{row.command.shortcut}</kbd>{/if}
            {/if}
          </button>
        {/each}
      {:else}
        <p class="pal-empty">{commandMode ? 'No matching commands' : 'No pages yet'}</p>
      {/each}
    </div>

    <footer class="pal-foot">
      <span><kbd>↑</kbd><kbd>↓</kbd> Move</span>
      <span><kbd>Enter</kbd> {commandMode ? 'Run' : 'Open'}</span>
      {#if commandMode}
        <span>Delete <kbd>&gt;</kbd> to find pages</span>
      {:else}
        <span>Type <kbd>&gt;</kbd> or <kbd>Ctrl Shift P</kbd> for all commands</span>
      {/if}
    </footer>
  </div>
</div>

<style>
  .scrim {
    position: fixed;
    inset: 0;
    z-index: 60;
    display: flex;
    align-items: flex-start;
    justify-content: center;
    padding: 12vh 16px 16px;
    background: var(--scrim);
  }

  .palette {
    display: flex;
    flex-direction: column;
    width: min(600px, 100%);
    max-height: min(560px, 76vh);
    overflow: hidden;
    border: 1px solid var(--line);
    border-radius: var(--radius-lg);
    background: var(--raised);
    box-shadow: var(--shadow);
    font-size: var(--text-md);
  }

  .pal-input {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 12px 16px;
    border-bottom: 1px solid var(--line);
  }

  .pal-input :global(svg) {
    flex: none;
    color: var(--muted);
  }

  .pal-input input {
    flex: 1;
    min-width: 0;
    border: 0;
    outline: none;
    background: none;
    font-size: var(--text-lg);
  }

  .pal-input input::placeholder {
    color: var(--faint);
  }

  .pal-list {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 1px;
    min-height: 0;
    padding: 6px;
    overflow-y: auto;
  }

  .pal-group {
    padding: 8px 10px 4px;
    color: var(--muted);
    font-size: var(--text-xs);
    font-weight: 600;
    letter-spacing: 0.04em;
    text-transform: uppercase;
  }

  .pal-row {
    display: flex;
    align-items: center;
    gap: 10px;
    min-height: 36px;
    padding: 6px 10px;
    border: 0;
    border-radius: var(--radius-sm);
    background: none;
    text-align: left;
  }

  .pal-row[aria-selected='true'] {
    background: var(--accent-soft);
  }

  .pal-row.muted {
    color: var(--muted);
  }

  .pal-row.muted .pal-icon {
    color: var(--accent);
  }

  .pal-icon {
    display: grid;
    flex: none;
    place-items: center;
    width: 20px;
    color: var(--muted);
  }

  .emo {
    font-family: 'Noto Color Emoji', 'Segoe UI Emoji', 'Apple Color Emoji', sans-serif;
  }

  .pal-main {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-width: 0;
    line-height: 1.35;
  }

  .pal-title {
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
  }

  .pal-title :global(mark) {
    background: none;
    color: var(--accent);
    font-weight: 700;
  }

  .pal-main small {
    overflow: hidden;
    color: var(--muted);
    font-size: var(--text-sm);
    white-space: nowrap;
    text-overflow: ellipsis;
  }

  .pal-path {
    flex: none;
    max-width: 40%;
    overflow: hidden;
    color: var(--muted);
    font-size: var(--text-sm);
    white-space: nowrap;
    text-overflow: ellipsis;
  }

  .pal-hint {
    flex: none;
  }

  .pal-empty {
    margin: 0;
    padding: 14px 10px;
    color: var(--faint);
  }

  .pal-foot {
    display: flex;
    flex-wrap: wrap;
    gap: 6px 16px;
    padding: 9px 16px;
    border-top: 1px solid var(--line);
    color: var(--muted);
    font-size: var(--text-sm);
  }

  .pal-foot span {
    display: inline-flex;
    align-items: center;
    gap: 4px;
  }

  @media (max-width: 760px) {
    .scrim {
      padding-top: 16px;
    }

    .pal-path,
    .pal-hint,
    .esc,
    .pal-foot span:nth-child(3) {
      display: none;
    }
  }
</style>
