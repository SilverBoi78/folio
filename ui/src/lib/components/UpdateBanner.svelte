<script lang="ts">
  import { Download, X } from '@lucide/svelte';
  import type { Updates } from '../updates.svelte';

  interface Props {
    updates: Updates;
  }

  let { updates }: Props = $props();
  let busy = $derived(updates.phase === 'downloading' || updates.phase === 'installing');
  let shown = $derived(!!updates.found && !updates.dismissed && ['available', 'downloading', 'installing', 'failed'].includes(updates.phase));
</script>

{#if shown && updates.found}
  <aside class="update" aria-label="Update" aria-live="polite">
    <Download size={16} />
    <p>
      {#if updates.phase === 'downloading'}
        Downloading Folio {updates.found.version}…{#if updates.progress !== null}
          {Math.round(updates.progress * 100)}%{/if}
      {:else if updates.phase === 'installing'}
        Installing Folio {updates.found.version}. Folio will restart on its own.
      {:else if updates.phase === 'failed'}
        Couldn't update: {updates.error}
      {:else}
        Folio {updates.found.version} is {updates.found.download ? 'out' : 'ready'}.{#if updates.found.notes}
          <span class="notes">{updates.found.notes}</span>{/if}
      {/if}
    </p>
    {#if !busy}
      <button class="primary" onclick={() => updates.install()}>{updates.phase === 'failed' ? 'Try again' : updates.installLabel}</button>
      <button class="icon-btn" aria-label="Not now" title="Not now" onclick={() => (updates.dismissed = true)}><X size={16} /></button>
    {/if}
    {#if updates.phase === 'downloading' && updates.progress !== null}
      <progress max="1" value={updates.progress} aria-label="Download progress"></progress>
    {/if}
  </aside>
{/if}

<style>
  .update {
    position: fixed;
    right: 16px;
    bottom: 16px;
    z-index: 60;
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 10px;
    max-width: min(460px, calc(100vw - 32px));
    padding: 10px 10px 10px 14px;
    border: 1px solid var(--line);
    border-radius: var(--radius-lg);
    background: var(--raised);
    box-shadow: var(--shadow);
    font-size: var(--text-ui);
  }

  .update > :global(svg) {
    flex: none;
    color: var(--accent);
  }

  p {
    flex: 1;
    min-width: 180px;
    margin: 0;
  }

  .notes {
    display: block;
    color: var(--muted);
    font-size: var(--text-sm);
  }

  .primary {
    min-height: var(--touch-min);
    padding: 0 12px;
    border: 0;
    border-radius: var(--radius-sm);
    background: var(--accent);
    color: var(--accent-fg);
    font-weight: 600;
  }

  progress {
    flex-basis: 100%;
    height: 4px;
    accent-color: var(--accent);
  }
</style>
