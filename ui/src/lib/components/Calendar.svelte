<script lang="ts">
  import { ChevronLeft, ChevronRight } from '@lucide/svelte';
  import { onMount, tick } from 'svelte';
  import { addDays, longDate, monthGrid, monthName, parseDate, today, weekdayName } from '../dates';

  interface Props {
    value: string | null;
    marked?: Set<string>;
    label: string;
    onPick: (date: string) => void;
  }

  let { value, marked = new Set(), label, onPick }: Props = $props();

  const now = today();
  // svelte-ignore state_referenced_locally
  const initial = value ?? now;
  let focused = $state(initial);
  let view = $state(startOf(initial));
  let grid = $derived(monthGrid(view.year, view.month));
  let gridEl: HTMLDivElement;

  const HEAD = [1, 2, 3, 4, 5, 6, 0].map((d) => weekdayName(d));

  function startOf(iso: string) {
    const d = parseDate(iso) ?? new Date();
    return { year: d.getFullYear(), month: d.getMonth() };
  }

  function showMonth(step: number) {
    const month = view.month + step;
    view = { year: view.year + Math.floor(month / 12), month: ((month % 12) + 12) % 12 };
    const day = Math.min(Number(focused.slice(8)), new Date(view.year, view.month + 1, 0).getDate());
    focused = `${String(view.year).padStart(4, '0')}-${String(view.month + 1).padStart(2, '0')}-${String(day).padStart(2, '0')}`;
  }

  async function moveFocus(iso: string) {
    focused = iso;
    const target = startOf(iso);
    if (target.year !== view.year || target.month !== view.month) view = target;
    await tick();
    gridEl.querySelector<HTMLButtonElement>(`[data-date="${iso}"]`)?.focus();
  }

  function onKeydown(e: KeyboardEvent) {
    const steps: Record<string, number> = { ArrowLeft: -1, ArrowRight: 1, ArrowUp: -7, ArrowDown: 7 };
    if (e.key in steps) {
      e.preventDefault();
      void moveFocus(addDays(focused, steps[e.key]));
    } else if (e.key === 'PageUp' || e.key === 'PageDown') {
      e.preventDefault();
      showMonth(e.key === 'PageUp' ? -1 : 1);
      void moveFocus(focused);
    }
  }

  onMount(() => {
    gridEl.querySelector<HTMLButtonElement>(`[data-date="${focused}"]`)?.setAttribute('data-autofocus', '');
  });
</script>

<div class="calendar">
  <div class="head">
    <button type="button" class="nav" aria-label="Previous month" onclick={() => showMonth(-1)}><ChevronLeft size={16} /></button>
    <span class="month" aria-live="polite">{monthName(view.month)} {view.year}</span>
    <button type="button" class="nav" aria-label="Next month" onclick={() => showMonth(1)}><ChevronRight size={16} /></button>
  </div>
  <div class="grid" role="grid" aria-label={label} bind:this={gridEl} tabindex="-1" onkeydown={onKeydown}>
    <div class="row" role="row">
      {#each HEAD as name (name)}
        <span class="dow" role="columnheader" aria-label={name}>{name.slice(0, 2)}</span>
      {/each}
    </div>
    {#each [0, 1, 2, 3, 4, 5] as week (week)}
      <div class="row" role="row">
        {#each grid.slice(week * 7, week * 7 + 7) as day (day)}
          <span role="gridcell" aria-selected={day === value}>
            <button
              type="button"
              class="day"
              class:outside={Number(day.slice(5, 7)) !== view.month + 1}
              class:today={day === now}
              class:selected={day === value}
              class:marked={marked.has(day)}
              data-date={day}
              tabindex={day === focused ? 0 : -1}
              aria-label="{longDate(day)}{day === now ? ', today' : ''}{marked.has(day) ? ', has a note' : ''}"
              aria-current={day === now ? 'date' : undefined}
              onclick={() => onPick(day)}
              onfocus={() => (focused = day)}>{Number(day.slice(8))}</button
            >
          </span>
        {/each}
      </div>
    {/each}
  </div>
</div>

<style>
  .calendar {
    display: flex;
    flex-direction: column;
    gap: 4px;
    padding: 2px;
  }

  :global([data-phone]) .calendar {
    width: max-content;
    margin: 0 auto;
  }

  .head {
    display: flex;
    align-items: center;
    justify-content: space-between;
  }

  .month {
    font-weight: 600;
  }

  .calendar .nav {
    display: grid;
    place-items: center;
    width: var(--touch-min);
    min-height: var(--touch-min);
    padding: 0;
    justify-content: center;
    color: var(--muted);
  }

  .grid {
    display: flex;
    flex-direction: column;
    gap: 2px;
    outline: none;
  }

  .row {
    display: grid;
    grid-template-columns: repeat(7, var(--touch-min));
    gap: 2px;
  }

  .dow {
    color: var(--muted);
    font-size: var(--text-xs);
    text-align: center;
  }

  .calendar .day {
    position: relative;
    display: grid;
    place-items: center;
    width: var(--touch-min);
    min-height: var(--touch-min);
    padding: 0;
    border-radius: var(--radius-sm);
    font-variant-numeric: tabular-nums;
    justify-content: center;
  }

  .day.outside {
    color: var(--muted);
  }

  .day.today {
    box-shadow: inset 0 0 0 1px var(--accent);
    color: var(--accent);
    font-weight: 600;
  }

  .calendar .day.selected {
    background: var(--accent);
    color: var(--accent-fg);
  }

  .day.marked::after {
    content: '';
    position: absolute;
    bottom: 4px;
    left: 50%;
    width: 4px;
    height: 4px;
    margin-left: -2px;
    border-radius: 50%;
    background: currentColor;
    opacity: 0.7;
  }
</style>
