<script lang="ts">
  import { Database, FileText, LayoutTemplate } from '@lucide/svelte';
  import { onMount } from 'svelte';
  import type { TaskEntry } from '../backend';
  import { dueLabel, dueState, longDate, today } from '../dates';
  import { message } from '../errors';
  import { groupTasks, type TaskFilter } from '../tasks/tasks';
  import { getAppUi } from '../ui.svelte';
  import { displayTitle } from '../workspace/workspace.svelte';
  import Segments from './Segments.svelte';

  const FILTER_KEY = 'folio.tasksFilter';

  const ui = getAppUi();
  const ws = ui.workspace;
  let tasks = $state.raw<TaskEntry[]>([]);
  let loaded = $state(false);
  let failed = $state<string | null>(null);
  let filter = $state<TaskFilter>(readFilter());
  let overrides = $state.raw(new Map<string, boolean>());
  let kept = $state.raw(new Set<string>());
  let seq = 0;
  const now = today();

  const key = (t: Pick<TaskEntry, 'pageId' | 'position'>) => `${t.pageId}:${t.position}`;
  const actual = (t: TaskEntry) => overrides.get(key(t)) ?? t.checked;
  let shown = $derived(tasks.map((t) => ({ ...t, checked: actual(t) })));
  let groups = $derived(
    groupTasks(
      shown.map((t) => (kept.has(key(t)) ? { ...t, checked: filter === 'done' } : t)),
      ws.byId,
      filter,
    ),
  );
  let counts = $derived.by(() => {
    const listed = shown.filter((t) => ws.byId.has(t.pageId));
    const done = listed.filter((t) => t.checked).length;
    return { open: listed.length - done, done };
  });

  onMount(() => {
    void load();
    return ws.backend.onIndexChanged(() => void load());
  });

  async function load() {
    const mine = ++seq;
    try {
      const found = await ws.backend.tasks();
      if (mine !== seq) return;
      tasks = found;
      overrides = new Map([...overrides].filter(([k, v]) => found.some((t) => key(t) === k && t.checked !== v)));
      failed = null;
    } catch (e) {
      if (mine === seq) failed = message(e);
    } finally {
      if (mine === seq) loaded = true;
    }
  }

  async function toggle(task: TaskEntry) {
    const checked = !actual(task);
    kept = new Set(kept).add(key(task));
    overrides = new Map(overrides).set(key(task), checked);
    if (!(await ui.setTaskDone(task, checked))) {
      const next = new Map(overrides);
      next.delete(key(task));
      overrides = next;
    }
  }

  function setFilter(next: TaskFilter) {
    filter = next;
    kept = new Set();
    try {
      localStorage.setItem(FILTER_KEY, next);
    } catch {}
  }

  function readFilter(): TaskFilter {
    try {
      return localStorage.getItem(FILTER_KEY) === 'done' ? 'done' : 'open';
    } catch {
      return 'open';
    }
  }
</script>

<div class="scroll">
  <section class="tasks" aria-labelledby="tasks-title">
    <h1 id="tasks-title">Tasks</h1>
    <p class="lead">Every checklist item in your pages. Check one off here or on its page.</p>

    <div class="tabs" role="tablist" aria-label="Show">
      <button type="button" role="tab" aria-selected={filter === 'open'} onclick={() => setFilter('open')}
        >To do <span class="count">{counts.open}</span></button
      >
      <button type="button" role="tab" aria-selected={filter === 'done'} onclick={() => setFilter('done')}
        >Done <span class="count">{counts.done}</span></button
      >
    </div>

    {#if failed}
      <p class="note error" role="alert">Tasks couldn't be loaded: {failed}</p>
    {:else if loaded && !groups.length}
      <div class="empty">
        {#if filter === 'open'}
          <p>Nothing to do.</p>
          <p class="faint">
            Add a checklist to any page by typing <kbd>[]</kbd> or <kbd>/checklist</kbd>. Type <kbd>@</kbd> in a task to give
            it a due date.
          </p>
        {:else}
          <p>No finished tasks yet.</p>
        {/if}
      </div>
    {/if}

    {#each groups as group (group.page.id)}
      {@const path = ws.path(group.page.id)}
      <section class="group" aria-label={displayTitle(group.page)}>
        <button type="button" class="page" onclick={() => ui.open(group.page.id)}>
          <span class="icon" aria-hidden="true"
            >{#if group.page.icon}{group.page.icon}{:else if group.page.kind === 'database'}<Database
                size={15}
              />{:else if group.page.kind === 'template'}<LayoutTemplate size={15} />{:else}<FileText size={15} />{/if}</span
          >
          <span class="name">{displayTitle(group.page)}</span>
          {#if path}<small>{path}</small>{/if}
        </button>
        <ul>
          {#each group.tasks as listed (key(listed))}
            {@const task = { ...listed, checked: actual(listed) }}
            <li class:done={task.checked}>
              <button
                type="button"
                class="check"
                role="checkbox"
                aria-checked={task.checked}
                aria-label={task.checked ? 'Mark as not done' : 'Mark as done'}
                disabled={!ui.canEdit}
                onclick={() => toggle(listed)}
              ></button>
              <button type="button" class="text" title="Open on its page" onclick={() => ui.openTask(task)}>
                {#if task.text.length}<Segments segments={task.text} />{:else}<span class="faint">Untitled task</span>{/if}
              </button>
              {#if task.due}
                <time
                  class="due"
                  datetime={task.due}
                  data-state={task.checked ? 'later' : dueState(task.due, now)}
                  title="Due {longDate(task.due)}">{dueLabel(task.due, now)}</time
                >
              {/if}
            </li>
          {/each}
        </ul>
      </section>
    {/each}
  </section>
</div>

<style>
  .scroll {
    flex: 1;
    min-height: 0;
    overflow: auto;
  }

  .tasks {
    max-width: var(--page-width);
    margin-inline: auto;
    padding: var(--space-10) var(--space-16) var(--space-16);
  }

  h1 {
    margin: 0 0 var(--space-2);
    font-family: var(--font-title);
    font-size: calc(var(--title-size) * 0.8);
    font-weight: var(--title-weight);
    letter-spacing: var(--title-track);
  }

  .lead {
    margin: 0 0 var(--space-5);
    color: var(--muted);
  }

  .tabs {
    display: inline-flex;
    gap: 2px;
    padding: 2px;
    border: 1px solid var(--line);
    border-radius: var(--radius);
    background: var(--raised);
  }

  .tabs button {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    min-height: 30px;
    padding: 0 12px;
    border: 0;
    border-radius: var(--radius-sm);
    background: none;
    color: var(--muted);
  }

  .tabs button[aria-selected='true'] {
    background: var(--active-bg);
    color: var(--active-fg);
    font-weight: 600;
  }

  .count {
    font-variant-numeric: tabular-nums;
    opacity: 0.75;
  }

  .group {
    margin-top: var(--space-6);
  }

  .page {
    display: flex;
    align-items: baseline;
    gap: 6px;
    max-width: 100%;
    min-height: var(--touch-min);
    margin-inline: -8px;
    padding: 4px 8px;
    border: 0;
    border-radius: var(--radius);
    background: none;
    font-size: var(--text-md);
    font-weight: 600;
    text-align: left;
  }

  .page:hover {
    background: var(--hover);
  }

  .page small {
    overflow: hidden;
    color: var(--muted);
    font-size: var(--text-sm);
    font-weight: 400;
    white-space: nowrap;
    text-overflow: ellipsis;
  }

  .icon {
    display: inline-grid;
    align-self: center;
    place-items: center;
    width: 18px;
    color: var(--muted);
    font-family: 'Noto Color Emoji', 'Segoe UI Emoji', 'Apple Color Emoji', sans-serif;
  }

  .name {
    flex: 0 1 auto;
    min-width: 0;
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
  }

  ul {
    margin: 2px 0 0;
    padding: 0;
    list-style: none;
  }

  li {
    display: flex;
    align-items: center;
    gap: 6px;
    min-height: var(--touch-min);
  }

  .check {
    position: relative;
    flex: none;
    width: var(--touch-min);
    height: var(--touch-min);
    margin-left: -7px;
    padding: 0;
    border: 0;
    border-radius: var(--radius-sm);
    background: none;
  }

  .check::before {
    content: '';
    position: absolute;
    inset: 7px;
    border: 1.5px solid var(--faint);
    border-radius: var(--radius-check);
  }

  .check:hover::before {
    border-color: var(--accent);
  }

  .check[aria-checked='true']::before {
    border-color: var(--accent);
    background: var(--accent);
  }

  .check[aria-checked='true']::after {
    content: '';
    position: absolute;
    top: 12px;
    left: 11.5px;
    width: 9px;
    height: 5px;
    border-left: 2px solid var(--accent-fg);
    border-bottom: 2px solid var(--accent-fg);
    transform: rotate(-45deg);
  }

  .text {
    flex: 1;
    min-width: 0;
    min-height: var(--touch-min);
    padding: 4px 6px;
    border: 0;
    border-radius: var(--radius-sm);
    background: none;
    font-size: var(--text-md);
    text-align: left;
  }

  .text:hover {
    background: var(--hover);
  }

  li.done .text {
    color: var(--muted);
    text-decoration: line-through;
    text-decoration-color: var(--faint);
  }

  .due {
    flex: none;
  }

  .empty {
    margin-top: var(--space-8);
    color: var(--muted);
  }

  .empty p {
    margin: 0 0 var(--space-2);
  }

  .faint {
    color: var(--muted);
  }

  .note {
    margin: var(--space-4) 0 0;
  }

  .error {
    color: var(--tag-rose-fg);
  }

  @media (max-width: 760px) {
    .tasks {
      padding: var(--space-8) var(--space-5) var(--space-12);
    }
  }
</style>
