<script lang="ts">
  import { Check, X } from '@lucide/svelte';
  import { onMount } from 'svelte';
  import type { AppearanceStore } from '../appearance.svelte';
  import type { Accent, EditorWidth, Style, TextSize, ThemePreference } from '../appearance';
  import type { AppInfo } from '../backend';

  interface Props {
    appearance: AppearanceStore;
    info: AppInfo | null;
    onClose: () => void;
  }

  let { appearance, info, onClose }: Props = $props();

  const styles: { id: Style; name: string; blurb: string }[] = [
    { id: 'graphite', name: 'Graphite', blurb: 'Sharp and focused' },
    { id: 'paper', name: 'Paper', blurb: 'Warm, like a notebook' },
    { id: 'soft', name: 'Soft', blurb: 'Rounded and friendly' },
  ];
  const themes: { id: ThemePreference; name: string }[] = [
    { id: 'dark', name: 'Dark' },
    { id: 'light', name: 'Light' },
    { id: 'system', name: 'System' },
  ];

  // Swatch colors per theme, copied from the accent blocks in tokens.css.
  const accents: { id: Accent; name: string; dark: string; light: string }[] = [
    { id: 'blue', name: 'Blue', dark: '#7b98ff', light: '#3157d5' },
    { id: 'violet', name: 'Violet', dark: '#b3a1ff', light: '#6d4fd8' },
    { id: 'green', name: 'Green', dark: '#7fd39d', light: '#1f7a45' },
    { id: 'teal', name: 'Teal', dark: '#5fc4b5', light: '#127566' },
    { id: 'orange', name: 'Orange', dark: '#f0a066', light: '#b4511a' },
    { id: 'rose', name: 'Rose', dark: '#f58fa6', light: '#c02c55' },
  ];
  const widths: { id: EditorWidth; name: string }[] = [
    { id: 'narrow', name: 'Narrow' },
    { id: 'wide', name: 'Wide' },
  ];
  const sizes: { id: TextSize; name: string }[] = [
    { id: 'small', name: 'Small' },
    { id: 'default', name: 'Default' },
    { id: 'large', name: 'Large' },
  ];

  // Preview colors (page, sidebar, accent) copied from tokens.css so each card
  // shows its own style while the rest of the app keeps the current one.
  const previews: Record<Style, Record<'dark' | 'light', [string, string, string]>> = {
    graphite: { dark: ['#121418', '#0d0f12', '#7b98ff'], light: ['#ffffff', '#f5f6f8', '#3157d5'] },
    paper: { dark: ['#1e1c19', '#191714', '#8cc0ae'], light: ['#fbf9f4', '#f3f0e8', '#2f5d50'] },
    soft: { dark: ['#1b1a22', '#211f2b', '#b3a1ff'], light: ['#ffffff', '#f6f3fb', '#6d4fd8'] },
  };

  let panel: HTMLElement;

  onMount(() => {
    panel.querySelector<HTMLElement>('[aria-checked="true"]')?.focus();
  });

  function onKeydown(e: KeyboardEvent) {
    if (e.key === 'Escape') {
      e.stopPropagation();
      onClose();
    }
  }
</script>

<svelte:window onkeydown={onKeydown} />

<button class="backdrop" aria-label="Close settings" tabindex="-1" onclick={onClose}></button>

<div class="panel" role="dialog" aria-labelledby="settings-title" bind:this={panel}>
  <header>
    <h2 id="settings-title">Settings</h2>
    <button class="icon-btn" aria-label="Close" onclick={onClose}><X size={16} /></button>
  </header>
  <p class="group">Appearance</p>

  <h3 id="style-label">Style</h3>
  <div class="styles" role="radiogroup" aria-labelledby="style-label">
    {#each styles as s (s.id)}
      {@const [bg, side, accent] = previews[s.id][appearance.resolved]}
      <button
        class="style"
        role="radio"
        aria-checked={appearance.style === s.id}
        onclick={() => appearance.setStyle(s.id)}
      >
        <span class="preview" style:background={bg} aria-hidden="true">
          <span class="preview-side" style:background={side}></span>
          <span class="preview-line" style:background={accent}></span>
        </span>
        <span class="style-text">
          <b>{s.name}</b>
          <small>{s.blurb}</small>
        </span>
        {#if appearance.style === s.id}<Check size={16} />{/if}
      </button>
    {/each}
  </div>

  <h3 id="theme-label">Theme</h3>
  <div class="segmented" role="radiogroup" aria-labelledby="theme-label">
    {#each themes as t (t.id)}
      <button role="radio" aria-checked={appearance.theme === t.id} onclick={() => appearance.setTheme(t.id)}>
        {t.name}
      </button>
    {/each}
  </div>

  <h3 id="accent-label">Accent color</h3>
  <div class="swatches" role="radiogroup" aria-labelledby="accent-label">
    <button
      class="swatch default"
      role="radio"
      aria-checked={appearance.accent === 'default'}
      aria-label="Style default"
      title="Style default"
      style:--swatch={previews[appearance.style][appearance.resolved][2]}
      onclick={() => appearance.setAccent('default')}
    ></button>
    {#each accents as a (a.id)}
      <button
        class="swatch"
        role="radio"
        aria-checked={appearance.accent === a.id}
        aria-label={a.name}
        title={a.name}
        style:--swatch={a[appearance.resolved]}
        onclick={() => appearance.setAccent(a.id)}
      ></button>
    {/each}
  </div>

  <h3 id="width-label">Page width</h3>
  <div class="segmented" role="radiogroup" aria-labelledby="width-label">
    {#each widths as w (w.id)}
      <button role="radio" aria-checked={appearance.width === w.id} onclick={() => appearance.setWidth(w.id)}>
        {w.name}
      </button>
    {/each}
  </div>

  <h3 id="size-label">Text size</h3>
  <div class="segmented" role="radiogroup" aria-labelledby="size-label">
    {#each sizes as z (z.id)}
      <button role="radio" aria-checked={appearance.textSize === z.id} onclick={() => appearance.setTextSize(z.id)}>
        {z.name}
      </button>
    {/each}
  </div>

  <p class="note">Saved on this computer only, so everyone you share notes with can pick their own look.</p>

  {#if info}
    <dl class="about">
      <dt>Version</dt>
      <dd>{info.version}</dd>
      <dt>Data folder</dt>
      <dd class="path">{info.dataDir ?? 'In memory (browser preview, nothing is saved)'}</dd>
    </dl>
  {/if}
</div>

<style>
  .backdrop {
    position: fixed;
    inset: 0;
    z-index: 30;
    border: 0;
    padding: 0;
    background: transparent;
  }

  .panel {
    max-height: calc(100vh - var(--topbar-height) - 16px);
    overflow-y: auto;
    position: fixed;
    top: calc(var(--topbar-height) + 4px);
    right: 12px;
    z-index: 31;
    width: min(340px, calc(100vw - 24px));
    padding: var(--space-4);
    border: 1px solid var(--line);
    border-radius: var(--radius-lg);
    background: var(--raised);
    box-shadow: var(--shadow);
    font-size: var(--text-ui);
    animation: pop var(--dur-fast) var(--ease);
  }

  @keyframes pop {
    from {
      opacity: 0;
      transform: translateY(-4px);
    }
  }

  header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    margin: -4px -4px var(--space-2) 0;
  }

  h2 {
    margin: 0;
    font-size: var(--text-lg);
    font-weight: 600;
  }

  .group {
    margin: 0;
    color: var(--fg);
    font-weight: 600;
  }

  .swatches {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }

  .swatch {
    width: 30px;
    height: 30px;
    padding: 0;
    border: 2px solid transparent;
    border-radius: 50%;
    background: var(--swatch);
    box-shadow: inset 0 0 0 3px var(--raised);
  }

  .swatch.default {
    background: conic-gradient(var(--swatch) 0 50%, var(--line) 0);
  }

  .swatch[aria-checked='true'] {
    border-color: var(--swatch);
  }

  .about {
    display: grid;
    grid-template-columns: max-content minmax(0, 1fr);
    gap: 2px var(--space-3);
    margin: var(--space-3) 0 0;
    padding-top: var(--space-3);
    border-top: 1px solid var(--line);
    color: var(--faint);
    font-size: var(--text-sm);
  }

  .about dd {
    margin: 0;
  }

  .path {
    font-family: var(--font-mono);
    font-size: var(--text-xs);
    overflow-wrap: anywhere;
  }

  h3 {
    margin: var(--space-4) 0 var(--space-2);
    color: var(--muted);
    font-size: var(--text-sm);
    font-weight: 600;
  }

  .styles {
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
  }

  .style {
    display: flex;
    align-items: center;
    gap: var(--space-3);
    padding: var(--space-2);
    border: 1px solid transparent;
    border-radius: var(--radius);
    background: none;
    text-align: left;
  }

  .style:hover {
    background: var(--hover);
  }

  .style[aria-checked='true'] {
    border-color: var(--accent);
    background: var(--accent-soft);
  }

  .style :global(svg) {
    margin-left: auto;
    color: var(--accent);
  }

  .preview {
    position: relative;
    flex: none;
    width: 52px;
    height: 36px;
    overflow: hidden;
    border: 1px solid var(--line);
    border-radius: var(--radius-sm);
  }

  .preview-side {
    position: absolute;
    inset: 0 auto 0 0;
    width: 16px;
  }

  .preview-line {
    position: absolute;
    top: 12px;
    left: 22px;
    width: 22px;
    height: 4px;
    border-radius: 2px;
  }

  .style-text {
    display: flex;
    flex-direction: column;
    line-height: 1.3;
  }

  .style-text b {
    font-weight: 600;
  }

  .style-text small {
    color: var(--muted);
    font-size: var(--text-sm);
  }

  .segmented {
    display: flex;
    gap: 2px;
    padding: 3px;
    border: 1px solid var(--line);
    border-radius: var(--radius);
    background: var(--bg);
  }

  .segmented button {
    flex: 1;
    min-height: 30px;
    border: 0;
    border-radius: var(--radius-sm);
    background: none;
    color: var(--muted);
  }

  .segmented button:hover {
    color: var(--fg);
  }

  .segmented button[aria-checked='true'] {
    background: var(--active-bg);
    color: var(--active-fg);
    font-weight: 600;
  }

  .note {
    margin: var(--space-4) 0 0;
    color: var(--faint);
    font-size: var(--text-sm);
  }
</style>
