<script lang="ts">
  import { X } from '@lucide/svelte';
  import { onMount, tick, type Snippet } from 'svelte';
  import { trapTab } from '../focusTrap';
  import { device } from '../touch/device.svelte';
  import { layer } from '../touch/layers';

  interface Props {
    title: string;
    onClose: () => void;
    children: Snippet;
    size?: 'small' | 'medium' | 'large';
    step?: string;
  }

  let { title, onClose, children, size = 'small', step = '' }: Props = $props();
  let panel: HTMLElement;
  const titleId = `modal-${Math.random().toString(36).slice(2)}`;
  let returnFocus: HTMLElement | null = null;

  onMount(() => {
    returnFocus = document.activeElement instanceof HTMLElement ? document.activeElement : null;
    return () => returnFocus?.focus?.();
  });

  $effect(() => {
    void step;
    void tick().then(() => {
      const first = device.phone ? null : panel?.querySelector<HTMLElement>('input:not([disabled]), select, textarea, [data-autofocus]');
      (first ?? panel)?.focus();
    });
  });

  function onKeydown(e: KeyboardEvent) {
    if (e.key === 'Escape') {
      e.stopPropagation();
      onClose();
      return;
    }
    trapTab(panel, e);
  }

  function onWindowKeydown(e: KeyboardEvent) {
    if (panel.contains(document.activeElement)) return;
    if (e.key === 'Escape') {
      e.stopPropagation();
      onClose();
    } else if (e.key === 'Tab') {
      e.preventDefault();
      panel.focus();
    }
  }
</script>

<svelte:window onkeydown={onWindowKeydown} />

<div class="scrim" role="presentation" use:layer={onClose} onclick={(e) => e.target === e.currentTarget && onClose()}>
  <div
    class="modal {size}"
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
    <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
    <div class="body" tabindex={size === 'large' ? 0 : undefined} role={size === 'large' ? 'group' : undefined} aria-labelledby={size === 'large' ? titleId : undefined}>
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
    padding: 9vh 16px 16px;
    background: var(--scrim);
    animation: scrim-in var(--dur-fast) var(--ease-out);
  }

  .modal {
    display: flex;
    flex-direction: column;
    width: min(440px, 100%);
    max-height: 100%;
    border: 1px solid var(--line);
    border-radius: var(--radius-lg);
    background: var(--raised);
    box-shadow: var(--shadow);
    font-size: var(--text-md);
    outline: none;
    animation: dialog-in var(--dur) var(--ease-out);
  }

  .modal.medium {
    width: min(560px, 100%);
  }

  .modal.large {
    width: min(980px, 100%);
  }

  header {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 16px 14px 6px 22px;
  }

  h2 {
    flex: 1;
    margin: 0;
    font-family: var(--font-title);
    font-size: 18px;
    font-stretch: var(--title-stretch);
    font-weight: var(--h2-weight);
  }

  .body {
    display: flex;
    flex-direction: column;
    gap: 14px;
    min-height: 0;
    padding: 8px 22px 22px;
    overflow-y: auto;
    outline-offset: -3px;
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

  :global([data-phone]) .scrim {
    align-items: flex-end;
    padding: calc(24px + env(safe-area-inset-top)) 0 0;
  }

  :global([data-phone]) .modal {
    width: 100%;
    padding-bottom: env(safe-area-inset-bottom);
    border-width: 1px 0 0;
    border-radius: 18px 18px 0 0;
    animation-name: sheet-in;
  }

  :global([data-phone]) header {
    padding: 12px 8px 4px 20px;
  }

  :global([data-phone]) .body {
    padding: 8px 20px 20px;
  }
</style>
