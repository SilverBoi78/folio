<script lang="ts">
  import type { Heading } from '../editor/outline';

  interface Props {
    headings: Heading[];
    scroller: HTMLElement;
    elementAt: (pos: number) => HTMLElement | null;
    onPick: (pos: number) => void;
  }

  let { headings, scroller, elementAt, onPick }: Props = $props();
  const READING_LINE = 120;
  let current = $state(0);
  let top = $derived(Math.min(...headings.map((h) => h.level)));

  $effect(() => {
    const list = headings;
    let frame = 0;
    const measure = () => {
      frame = 0;
      const line = scroller.getBoundingClientRect().top + READING_LINE;
      let [low, high] = [0, list.length];
      while (low < high) {
        const mid = (low + high) >> 1;
        const y = elementAt(list[mid].pos)?.getBoundingClientRect().top ?? Infinity;
        if (y <= line) low = mid + 1;
        else high = mid;
      }
      current = Math.max(0, low - 1);
    };
    const schedule = () => (frame ||= requestAnimationFrame(measure));
    schedule();
    scroller.addEventListener('scroll', schedule, { passive: true });
    return () => {
      scroller.removeEventListener('scroll', schedule);
      cancelAnimationFrame(frame);
    };
  });
</script>

<nav class="outline" aria-label="On this page">
  <ol>
    {#each headings as heading, i (i)}
      <li>
        <button
          class:current={i === current}
          aria-label={heading.text}
          aria-current={i === current ? 'true' : undefined}
          style:--depth={heading.level - top}
          onclick={() => onPick(heading.pos)}><span class="label">{heading.text}</span><span class="tick" aria-hidden="true"></span></button
        >
      </li>
    {/each}
  </ol>
</nav>

<style>
  .outline {
    position: absolute;
    top: 50%;
    right: 14px;
    z-index: 5;
    display: flex;
    max-height: min(70%, 520px);
    padding: 8px;
    border: 1px solid transparent;
    border-radius: var(--radius-lg);
    transform: translateY(-50%);
    transition:
      background var(--dur) var(--ease),
      border-color var(--dur) var(--ease);
  }

  ol {
    display: flex;
    flex-direction: column;
    width: 26px;
    margin: 0;
    padding: 0;
    overflow: hidden;
    list-style: none;
  }

  .outline:hover,
  .outline:focus-within {
    border-color: var(--line);
    background: var(--raised);
    box-shadow: var(--shadow);
  }

  .outline:hover ol,
  .outline:focus-within ol {
    width: 240px;
    overflow-y: auto;
  }

  li {
    flex: 0 1 28px;
    min-height: 6px;
  }

  .outline:hover li,
  .outline:focus-within li {
    flex-shrink: 0;
  }

  button {
    display: flex;
    align-items: center;
    gap: 8px;
    width: 100%;
    height: 100%;
    padding: 0;
    border: 0;
    border-radius: var(--radius-sm);
    background: none;
    color: var(--muted);
    font-size: var(--text-ui);
    text-align: left;
    outline-offset: -2px;
  }

  .label {
    display: none;
    flex: 1;
    min-width: 0;
    padding-left: calc(8px + var(--depth) * 12px);
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
  }

  .outline:hover .label,
  .outline:focus-within .label {
    display: block;
  }

  .outline:hover button:hover {
    background: var(--hover);
    color: var(--fg);
  }

  .tick {
    flex: none;
    width: calc(20px - var(--depth) * 6px);
    height: 2px;
    margin: 0 3px 0 auto;
    border-radius: 1px;
    background: color-mix(in srgb, var(--muted) 45%, transparent);
    transition: background var(--dur-fast) var(--ease);
  }

  .current {
    color: var(--fg);
    font-weight: 600;
  }

  .current .tick {
    background: var(--accent);
  }

  @container sheet (max-width: 860px) {
    .outline {
      display: none;
    }
  }

  @media print {
    .outline {
      display: none;
    }
  }
</style>
