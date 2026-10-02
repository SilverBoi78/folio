<script lang="ts">
  import { X } from '@lucide/svelte';
  import { onMount, tick, type Snippet } from 'svelte';

  interface Props {
    title: string;
    onClose: () => void;
    children: Snippet;
    wide?: boolean;
  }

  let { title, onClose, children, wide = false }: Props = $props();
  let panel: HTMLElement;
  const titleId = `modal-${Math.random().toString(36).slice(2)}`;
  let returnFocus: HTMLElement | null = null;

  onMount(() => {
    returnFocus = document.activeElement instanceof HTMLElement ? document.activeElement : null;
    void tick().then(() => {
      const first = panel.querySelector<HTMLElement>('input:not([disabled]), select, textarea, [data-autofocus]');
      (first ?? panel).focus();
    });
    return () => returnFocus?.focus?.();
  });

  function onKeydown(e: KeyboardEvent) {
    if (e.key === 'Escape') {
      e.stopPropagation();
      onClose();
      return;
    }
    if (e.key !== 'Tab') return;
    const focusable = [...panel.querySelectorAll<HTMLElement>('button:not([disabled]), input:not([disabled]), select, textarea, a[href]')];
    if (!focusable.length) return;
    const [first, last] = [focusable[0], focusable[focusable.length - 1]];
    if (e.shiftKey && document.activeElement === first) {
      e.preventDefault();
      last.focus();
    } else if (!e.shiftKey && document.activeElement === last) {
      e.preventDefault();
      first.focus();
    }
  }
</script>

<div class="scrim" role="presentation" onclick={(e) => e.target === e.currentTarget && onClose()}>
  <div
    class="modal"
    class:wide
    role="dialog"
    aria-modal="true"
    aria-labelledby={titleId}
    tabindex="-1"
    bind:this={panel}
    onkeydown={onKeydown}
  >
    <header>
      <h2 id={titleId}>{title}</h2>
      <button class="icon-btn" aria-label="Close" title="Close" onclick={onClose}><X size={16} /></button>
    </header>
    <div class="body">
      {@render children()}
    </div>
  </div>
</div>

<style>
  .scrim {
    position: fixed;
    inset: 0;
    z-index: 70;
    display: flex;
    align-items: flex-start;
    justify-content: center;
    padding: 10vh 16px 16px;
    overflow-y: auto;
    background: var(--scrim);
  }

  .modal {
    display: flex;
    flex-direction: column;
    width: min(440px, 100%);
    border: 1px solid var(--line);
    border-radius: var(--radius-lg);
    background: var(--raised);
    box-shadow: var(--shadow);
    font-size: var(--text-md);
    outline: none;
  }

  .modal.wide {
    width: min(560px, 100%);
  }

  header {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 14px 12px 6px 20px;
  }

  h2 {
    flex: 1;
    margin: 0;
    font-size: var(--text-lg);
    font-weight: 600;
  }

  .body {
    display: flex;
    flex-direction: column;
    gap: 14px;
    padding: 8px 20px 20px;
  }

  .body :global(p) {
    margin: 0;
    color: var(--muted);
    line-height: 1.5;
  }

  .body :global(label) {
    display: flex;
    flex-direction: column;
    gap: 6px;
    color: var(--muted);
    font-size: var(--text-sm);
    font-weight: 500;
  }

  .body :global(input),
  .body :global(select) {
    min-height: var(--touch-min);
    padding: 0 10px;
    border: 1px solid var(--line);
    border-radius: var(--radius-sm);
    background: var(--bg);
    color: var(--fg);
    font-size: var(--text-md);
  }

  .body :global(input:focus-visible),
  .body :global(select:focus-visible) {
    border-color: var(--accent);
    outline: 2px solid var(--accent-soft);
  }

  .body :global(.actions) {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: flex-end;
    gap: 8px;
    margin-top: 4px;
  }

  .body :global(.primary),
  .body :global(.secondary) {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 6px;
    min-height: var(--touch-min);
    padding: 0 14px;
    border-radius: var(--radius-sm);
    font-weight: 600;
  }

  .body :global(.primary) {
    border: 0;
    background: var(--accent);
    color: var(--accent-fg);
  }

  .body :global(.primary:disabled) {
    opacity: 0.6;
  }

  .body :global(.secondary) {
    border: 1px solid var(--line);
    background: none;
    color: var(--fg);
  }

  .body :global(.secondary:hover) {
    background: var(--hover);
  }

  .body :global(.link) {
    padding: 4px 0;
    border: 0;
    background: none;
    color: var(--accent);
    font-weight: 500;
  }

  .body :global(.link:hover) {
    text-decoration: underline;
  }

  .body :global(.error) {
    padding: 8px 12px;
    border-radius: var(--radius-sm);
    background: var(--tag-rose-bg);
    color: var(--tag-rose-fg);
    font-size: var(--text-sm);
  }

  .body :global(.hint) {
    color: var(--muted);
    font-size: var(--text-sm);
  }

  .body :global(.card) {
    display: flex;
    flex-direction: column;
    gap: 4px;
    padding: 12px 14px;
    border: 1px solid var(--line);
    border-radius: var(--radius);
    background: var(--bg);
  }

  .body :global(.card b) {
    color: var(--fg);
  }
</style>
