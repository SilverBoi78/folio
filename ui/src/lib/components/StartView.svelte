<script lang="ts">
  import { ArrowLeftRight, CalendarDays, Database, FilePlus, FolderInput, Search } from '@lucide/svelte';
  import { onMount, type Component } from 'svelte';
  import type { TaskEntry } from '../backend';
  import { dueLabel, dueState, longDate, today } from '../dates';
  import { importFolder } from '../portability';
  import { rankPages } from '../search/pageSearch';
  import { getAppUi } from '../ui.svelte';
  import { displayTitle } from '../workspace/workspace.svelte';
  import Keys from './Keys.svelte';
  import PageIcon from './PageIcon.svelte';
  import Segments from './Segments.svelte';

  const RECENT = 8;
  const DUE = 5;

  const ui = getAppUi();
  const ws = ui.workspace;
  const now = today();
  let due = $state.raw<TaskEntry[]>([]);
  let empty = $derived(!ws.tree.length);
  let fetching = $derived(ws.shared && empty && (ws.syncStatus?.state === 'connecting' || ws.syncStatus?.state === 'syncing'));
  let recent = $derived(
    rankPages(
      ws.pages.filter((p) => !ws.isTrashed(p.id)),
      '',
      ui.recent,
      RECENT,
      displayTitle,
    ).map((r) => r.page),
  );

  interface Action {
    title: string;
    detail: string;
    icon: Component;
    keys?: string;
    run: () => unknown;
  }

  const actions: Action[] = [
    { title: 'New page', detail: 'Write anything', icon: FilePlus, keys: 'Ctrl+N', run: () => ui.newPage() },
    { title: 'Today’s note', detail: 'A page for the date', icon: CalendarDays, keys: 'Ctrl+J', run: () => ui.openDaily() },
    { title: 'New database', detail: 'A table or board of pages', icon: Database, run: () => ui.newDatabase() },
    { title: 'Import a folder', detail: 'Markdown files or an Obsidian vault', icon: FolderInput, run: () => importFolder(ui) },
  ];
  if (ws.shared && ui.folio && ui.workspaces.length > 1) {
    actions.push({
      title: 'Bring in pages',
      detail: ui.can.privateNotes ? 'From My Notes or another workspace' : 'From another workspace',
      icon: ArrowLeftRight,
      run: () => {
        const from = ui.workspaces.find((w) => w.kind === 'local')?.id;
        ui.dialog = { kind: 'transfer', from, to: ws.info.id };
      },
    });
  }

  onMount(() => {
    void loadDue();
    return ws.backend.onIndexChanged(() => void loadDue());
  });

  async function loadDue() {
    try {
      const tasks = await ws.backend.tasks();
      due = tasks
        .filter((t) => !t.checked && t.due && t.due <= now && ws.byId.has(t.pageId))
        .sort((a, b) => (a.due! < b.due! ? -1 : a.due! > b.due! ? 1 : 0));
    } catch {
      due = [];
    }
  }
</script>

<div class="scroll">
  <section class="start" aria-labelledby="start-title">
    <h1 id="start-title">{longDate(now)}</h1>
    {#if fetching}
      <p class="lead">Getting this workspace’s pages from the server…</p>
    {:else if empty}
      <p class="lead">
        {ws.canEdit ? 'This workspace is empty. Start with any of these.' : 'Nothing here yet. Pages show up as soon as someone adds them.'}
      </p>
    {:else}
      <button class="find" aria-haspopup="dialog" onclick={() => (ui.palette = 'pages')}>
        <Search size={17} /><span>Find a page</span><Keys combo="Ctrl+K" />
      </button>
    {/if}

    {#if due.length}
      <section aria-labelledby="start-due">
        <h2 id="start-due">Due now</h2>
        <ul>
          {#each due.slice(0, DUE) as task (`${task.pageId}:${task.position}`)}
            <li>
              <button class="row" title="Open on its page" onclick={() => ui.openTask(task)}>
                <span class="due" data-state={dueState(task.due!, now)}>{dueLabel(task.due!, now)}</span>
                <span class="name"><Segments segments={task.text} /></span>
                <span class="where">{displayTitle(ws.byId.get(task.pageId))}</span>
              </button>
            </li>
          {/each}
        </ul>
        {#if due.length > DUE}
          <button class="more" onclick={() => ui.openTasks()}>See all {due.length} in Tasks</button>
        {/if}
      </section>
    {/if}

    <div class="columns">
      {#if !empty}
        <section aria-labelledby="start-recent">
          <h2 id="start-recent">Recent pages</h2>
          <ul>
            {#each recent as page (page.id)}
              {@const path = ws.path(page.id)}
              <li>
                <button class="row" onclick={(e) => ui.open(page.id, { newTab: e.ctrlKey || e.metaKey })}>
                  <PageIcon {page} size={16} />
                  <span class="name">{displayTitle(page)}</span>
                  {#if path}<span class="where">{path}</span>{/if}
                </button>
              </li>
            {/each}
          </ul>
        </section>
      {/if}
      {#if ws.canEdit && !fetching}
        <section aria-labelledby="start-new" class:only={empty}>
          <h2 id="start-new">Start something</h2>
          <ul class="actions">
            {#each actions as action (action.title)}
              <li>
                <button class="action" onclick={() => void action.run()}>
                  <span class="tile"><action.icon size={17} /></span>
                  <span class="text"><b>{action.title}</b><small>{action.detail}</small></span>
                  {#if action.keys}<Keys combo={action.keys} />{/if}
                </button>
              </li>
            {/each}
          </ul>
        </section>
      {/if}
    </div>
  </section>
</div>

<style>
  .scroll {
    flex: 1;
    min-height: 0;
    overflow: auto;
    container-type: inline-size;
  }

  .start {
    max-width: 860px;
    margin-inline: auto;
    padding: var(--space-10) var(--space-16) var(--space-16);
  }

  h1 {
    margin: 0 0 var(--space-5);
    font-family: var(--font-title);
    font-size: var(--title-size);
    font-stretch: var(--title-stretch);
    font-weight: var(--title-weight);
    letter-spacing: var(--title-track);
    line-height: 1.12;
    text-wrap: balance;
  }

  h2 {
    margin: var(--space-8) 0 var(--space-2);
    color: var(--muted);
    font-size: var(--text-ui);
    font-weight: 600;
  }

  .lead {
    margin: 0;
    color: var(--muted);
    font-size: var(--text-lg);
  }

  .find {
    display: flex;
    align-items: center;
    gap: 10px;
    width: 100%;
    min-height: 46px;
    padding: 0 14px;
    border: 1px solid var(--line);
    border-radius: var(--radius-lg);
    background: var(--raised);
    color: var(--muted);
    font-size: var(--text-lg);
    text-align: left;
    transition: border-color var(--dur-fast) var(--ease);
  }

  .find span:first-of-type {
    flex: 1;
  }

  .find:hover {
    border-color: var(--accent);
    color: var(--fg);
  }

  .columns {
    display: grid;
    grid-template-columns: minmax(0, 1.15fr) minmax(0, 1fr);
    gap: 0 var(--space-10);
  }

  .only {
    grid-column: 1 / -1;
  }

  ul {
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .only .actions {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: var(--space-2);
  }

  .only .action {
    margin-inline: 0;
    width: 100%;
    padding: 14px;
    border: 1px solid var(--line);
  }

  .row,
  .action {
    display: flex;
    align-items: center;
    gap: 10px;
    width: calc(100% + 20px);
    min-height: 36px;
    margin-inline: -10px;
    padding: 4px 10px;
    border: 0;
    border-radius: var(--radius);
    background: none;
    font-size: var(--text-md);
    text-align: left;
  }

  .row:hover,
  .action:hover {
    background: var(--hover);
  }

  .name {
    flex: 1 1 auto;
    min-width: 0;
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
  }

  .where {
    flex: 0 1 auto;
    max-width: 45%;
    overflow: hidden;
    color: var(--muted);
    font-size: var(--text-sm);
    white-space: nowrap;
    text-overflow: ellipsis;
  }

  .due {
    flex: none;
  }

  .more {
    min-height: var(--touch-min);
    margin-left: -10px;
    padding: 0 10px;
    border: 0;
    border-radius: var(--radius);
    background: none;
    color: var(--muted);
  }

  .more:hover {
    background: var(--hover);
    color: var(--fg);
  }

  .action {
    min-height: 50px;
  }

  .tile {
    display: grid;
    flex: none;
    place-items: center;
    width: 34px;
    height: 34px;
    border-radius: var(--radius);
    background: var(--accent-soft);
    color: var(--accent);
  }

  .text {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-width: 0;
    line-height: 1.35;
  }

  .text b {
    font-weight: 600;
  }

  .text small {
    color: var(--muted);
    font-size: var(--text-sm);
  }

  :global([data-touch]) .row {
    min-height: 46px;
  }

  @container (max-width: 700px) {
    .start {
      padding: var(--space-6) var(--space-5) var(--space-12);
    }

    .columns,
    .only .actions {
      grid-template-columns: minmax(0, 1fr);
    }
  }
</style>
