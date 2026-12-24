<script lang="ts">
  import { ChevronRight, CornerDownLeft, FilePlus, Search, TextSearch, X } from '@lucide/svelte';
  import { onMount, tick, untrack } from 'svelte';
  import type { SearchHit, Segment } from '../backend';
  import { COMMAND_GROUPS, type Command } from '../commands';
  import { fuzzyMatch, highlightIndices } from '../search/fuzzy';
  import { rankPages } from '../search/pageSearch';
  import { device } from '../touch/device.svelte';
  import { layer } from '../touch/layers';
  import { getAppUi } from '../ui.svelte';
  import type { PageMeta } from '../workspace/pages';
  import { displayTitle } from '../workspace/workspace.svelte';
  import Keys from './Keys.svelte';
  import PageIcon from './PageIcon.svelte';
  import Segments from './Segments.svelte';

  interface Props {
    mode: 'pages' | 'commands';
    commands: Command[];
    onClose: () => void;
  }

  type Row =
    | { kind: 'page'; key: string; page: PageMeta; title: Segment[]; path: string }
    | { kind: 'text'; key: string; page: PageMeta; title: string; path: string; snippet: Segment[] }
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
    if (commandMode) return commandGroups(term);
    const live = ws.pages.filter((p) => !ws.isTrashed(p.id) && p.id !== (term ? null : ui.currentId));
    const ranked = rankPages(live, term, ui.recent, PAGE_ROWS, displayTitle);
    const pageRows: Row[] = ranked.map(({ page, indices }) => ({
      kind: 'page',
      key: `page:${page.id}`,
      page,
      title: toSegments(highlightIndices(displayTitle(page), indices)),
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
          page,
          title: displayTitle(page),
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

  function commandGroups(q: string): { label: string; rows: Row[] }[] {
    const rows = commandRows(q);
    if (q) return rows.length ? [{ label: 'Commands', rows }] : [];
    return COMMAND_GROUPS.map((label) => ({ label, rows: rows.filter((r) => r.command.group === label) })).filter((g) => g.rows.length);
  }

  function commandRows(q: string): Extract<Row, { kind: 'command' }>[] {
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

  function run(row: Row | undefined, newTab = false) {
    if (!row) return;
    switch (row.kind) {
      case 'page':
      case 'text':
        onClose();
        ui.open(row.page.id, { newTab });
        break;
      case 'create':
        onClose();
        ui.open(ui.createTitled(row.title), { newTab });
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
      run(rows[active], e.ctrlKey || e.metaKey);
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
  use:layer={onClose}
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
        autocapitalize="none"
        enterkeyhint="go"
        onkeydown={onKeydown}
      />
      {#if device.touch}
        <button class="icon-btn" aria-label="Close" onclick={onClose}><X size={20} /></button>
      {:else}
        <kbd class="esc">Esc</kbd>
      {/if}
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
            onclick={(e) => run(row, e.ctrlKey || e.metaKey)}
          >
            {#if row.kind === 'page' || row.kind === 'text'}
              <PageIcon page={row.page} size={16} />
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
              <span class="pal-hint"><Keys combo="Ctrl+Shift+F" /></span>
            {:else}
              {@const Icon = row.command.icon}
              <span class="pal-icon" aria-hidden="true"><Icon size={16} /></span>
              <span class="pal-main"><span class="pal-title"><Segments segments={row.title} /></span></span>
              {#if row.command.shortcut}<span class="pal-hint"><Keys combo={row.command.shortcut} /></span>{/if}
            {/if}
          </button>
        {/each}
      {:else}
        <p class="pal-empty">{commandMode ? 'No matching commands' : 'No pages yet'}</p>
      {/each}
    </div>

    {#if !device.touch}
    <footer class="pal-foot">
      <span><kbd><CornerDownLeft size={11} /><span class="visually-hidden">Enter</span></kbd> {commandMode ? 'Run' : 'Open'}</span>
      {#if commandMode}
        <span>Delete <kbd>&gt;</kbd> to find pages</span>
      {:else}
        <span><Keys combo="Ctrl+Enter" /> Open in a new tab</span>
        <span class="to-commands">Type <kbd>&gt;</kbd> for commands</span>
      {/if}
    </footer>
    {/if}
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
    padding: 11vh 16px 16px;
    background: var(--scrim);
    animation: scrim-in var(--dur-fast) var(--ease-out);
  }

  .palette {
    display: flex;
    flex-direction: column;
    width: min(640px, 100%);
    max-height: min(580px, 78vh);
    overflow: hidden;
    border: 1px solid var(--line);
    border-radius: var(--radius-lg);
    background: var(--raised);
    box-shadow: var(--shadow);
    font-size: var(--text-md);
    animation: dialog-in var(--dur) var(--ease-out);
  }

  .pal-input {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 0 18px;
    border-bottom: 1px solid var(--line);
  }

  .pal-input :global(svg) {
    flex: none;
    color: var(--accent);
  }

  .pal-input input {
    flex: 1;
    min-width: 0;
    height: 54px;
    border: 0;
    outline: none;
    background: none;
    font-size: 17px;
  }

  .pal-input input::placeholder {
    color: var(--muted);
  }

  .pal-list {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 1px;
    min-height: 0;
    padding: 6px 8px 8px;
    overflow-y: auto;
    scroll-padding: 34px 0 8px;
  }

  .pal-group {
    padding: 12px 10px 4px;
    color: var(--muted);
    font-size: var(--text-sm);
    font-weight: 600;
  }

  .pal-row {
    display: flex;
    flex: none;
    align-items: center;
    gap: 12px;
    min-height: 38px;
    padding: 6px 10px;
    border: 0;
    border-radius: var(--radius-item);
    background: none;
    text-align: left;
  }

  .pal-row[aria-selected='true'] {
    background: var(--accent-soft);
  }

  .pal-row[aria-selected='true'] :global(:is(.pal-icon, .page-glyph)) {
    color: var(--accent);
  }

  .pal-row.muted .pal-icon {
    color: var(--accent);
  }

  .pal-icon {
    display: grid;
    flex: none;
    place-items: center;
    width: 18px;
    color: var(--muted);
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
    display: inline-flex;
    flex: none;
  }

  .pal-empty {
    margin: 0;
    padding: 18px 10px;
    color: var(--muted);
  }

  .pal-foot {
    display: flex;
    flex-wrap: wrap;
    gap: 6px 18px;
    padding: 10px 18px;
    border-top: 1px solid var(--line);
    color: var(--muted);
    font-size: var(--text-sm);
  }

  .pal-foot span {
    display: inline-flex;
    align-items: center;
    gap: 6px;
  }

  .pal-foot span :global(.keys) {
    gap: 2px;
  }

  .pal-foot kbd {
    display: inline-grid;
    place-items: center;
    min-width: 18px;
    min-height: 19px;
  }

  .to-commands {
    margin-left: auto;
  }

  :global([data-phone]) .scrim {
    padding: 0;
  }

  :global([data-phone]) .palette {
    width: 100%;
    height: 100%;
    max-height: none;
    padding: env(safe-area-inset-top) 0 env(safe-area-inset-bottom);
    border: 0;
    border-radius: 0;
    background: var(--bg);
  }

  :global([data-phone]) .pal-input {
    padding-right: 6px;
  }

  :global([data-touch]) .pal-row {
    min-height: 50px;
  }

  @media (max-width: 760px) {
    .scrim {
      padding-top: 16px;
    }

    .pal-path,
    .pal-hint,
    .esc,
    .pal-foot span:nth-child(2) {
      display: none;
    }
  }
</style>
