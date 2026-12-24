<script lang="ts">
  import { CalendarDays, ChevronLeft, ChevronRight } from '@lucide/svelte';
  import { longDate, shortDate, today, weekday, weekdayName } from '../dates';
  import Popover from '../database/Popover.svelte';
  import { device } from '../touch/device.svelte';
  import { getAppUi } from '../ui.svelte';
  import { adjacentNote } from '../workspace/journal';
  import Calendar from './Calendar.svelte';

  interface Props {
    date: string | null;
  }

  let { date }: Props = $props();
  const ui = getAppUi();
  const now = today();
  let notes = $derived(ui.workspace.dailyNotes);
  let prev = $derived(adjacentNote(notes, date ?? now, -1));
  let next = $derived(date ? adjacentNote(notes, date, 1) : null);
  let marked = $derived(new Set(notes.keys()));
  let anchor = $state<HTMLElement | null>(null);

  function go(day: string | null) {
    if (day) void ui.openDaily(day);
  }
</script>

<nav class="daybar" aria-label="Daily notes">
  <button
    type="button"
    class="step"
    aria-label="Previous daily note"
    title={prev ? `Previous note: ${longDate(prev)}` : 'No earlier daily notes'}
    disabled={!prev}
    onclick={() => go(prev)}><ChevronLeft size={16} /></button
  >
  <button
    type="button"
    class="pick"
    aria-haspopup="dialog"
    aria-expanded={!!anchor}
    aria-label="{date ? longDate(date) : 'Pick a day'}. Jump to another day"
    title="Jump to another day"
    onclick={(e) => (anchor = e.currentTarget)}
  >
    <CalendarDays size={15} />{date ? (device.phone ? `${weekdayName(weekday(date))}, ${shortDate(date, now)}` : longDate(date)) : 'Pick a day'}
  </button>
  <button
    type="button"
    class="step"
    aria-label="Next daily note"
    title={next ? `Next note: ${longDate(next)}` : 'No later daily notes'}
    disabled={!next}
    onclick={() => go(next)}><ChevronRight size={16} /></button
  >
  {#if date !== now}
    <button type="button" class="today" onclick={() => go(now)}>Today</button>
  {/if}
</nav>

{#if anchor}
  <Popover {anchor} label="Jump to a day" width="auto" onClose={() => (anchor = null)}>
    <Calendar
      value={date}
      {marked}
      label="Daily notes"
      onPick={(day) => {
        anchor = null;
        go(day);
      }}
    />
  </Popover>
{/if}

<style>
  .daybar {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 2px;
    margin: 0 0 var(--space-4) -8px;
    color: var(--muted);
  }

  button {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    min-height: var(--touch-min);
    padding: 0 8px;
    border: 0;
    border-radius: var(--radius-sm);
    background: none;
    color: inherit;
  }

  button:hover:not(:disabled) {
    background: var(--hover);
    color: var(--fg);
  }

  button:disabled {
    opacity: 0.4;
  }

  .step {
    justify-content: center;
    width: var(--touch-min);
    padding: 0;
  }

  .pick {
    font-weight: 500;
  }

  .today {
    margin-left: 4px;
    border: 1px solid var(--line);
  }
</style>
