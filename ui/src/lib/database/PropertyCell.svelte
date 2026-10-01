<script lang="ts">
  import { ExternalLink } from '@lucide/svelte';
  import { tick } from 'svelte';
  import type { Property, PropValue } from './schema';
  import ValuePopover from './ValuePopover.svelte';
  import { formatDate, formatNumber, formatTime, href, parseNumber, selected, textValue } from './values';

  interface Props {
    property: Property;
    value: PropValue;
    createdAt: number;
    editedAt: number;
    readonly?: boolean;
    label: string;
    onChange: (value: PropValue) => void;
    onCreateOption: (name: string) => string | null;
    onOpenUrl: (url: string) => void;
    onOpenPopover?: (anchor: HTMLElement) => void;
    placeholder?: string;
  }

  let {
    property,
    value,
    createdAt,
    editedAt,
    readonly = false,
    label,
    onChange,
    onCreateOption,
    onOpenUrl,
    onOpenPopover,
    placeholder = '',
  }: Props = $props();

  let editing = $state(false);
  let draft = $state('');
  let button = $state<HTMLButtonElement>();
  let input = $state<HTMLInputElement>();
  let popover = $state<HTMLElement | null>(null);

  let kind = $derived(property.type);
  let chips = $derived(kind === 'select' || kind === 'multiSelect' ? selected(property, value) : []);

  async function start() {
    if (readonly) return;
    if (kind === 'select' || kind === 'multiSelect' || kind === 'date') {
      if (!button) return;
      if (onOpenPopover) onOpenPopover(button);
      else popover = button;
    } else if (kind === 'text' || kind === 'url' || kind === 'number') {
      draft = kind === 'number' ? formatNumber(value) : textValue(value);
      editing = true;
      await tick();
      input?.focus();
      input?.select();
    }
  }

  function commit() {
    if (!editing) return;
    editing = false;
    if (kind === 'number') {
      const n = parseNumber(draft);
      if (n !== value) onChange(n);
    } else if (draft !== textValue(value)) {
      onChange(draft.trim() ? draft : null);
    }
  }

  function onInputKeydown(e: KeyboardEvent) {
    if (e.key === 'Enter') {
      e.preventDefault();
      commit();
      button?.focus();
    } else if (e.key === 'Escape') {
      e.preventDefault();
      e.stopPropagation();
      editing = false;
      tick().then(() => button?.focus());
    }
  }

  function onButtonKeydown(e: KeyboardEvent) {
    if (e.key === 'Delete' || e.key === 'Backspace') {
      if (!readonly && kind !== 'checkbox' && kind !== 'created' && kind !== 'edited' && value !== null) {
        e.preventDefault();
        onChange(null);
      }
    }
  }
</script>

{#if kind === 'checkbox'}
  <span class="value check">
    <input
      type="checkbox"
      aria-label={label}
      checked={value === true}
      disabled={readonly}
      onchange={(e) => onChange(e.currentTarget.checked)}
    />
  </span>
{:else if kind === 'created' || kind === 'edited'}
  <span class="value auto" aria-label={label}>{formatTime(kind === 'created' ? createdAt : Math.max(editedAt, createdAt))}</span>
{:else if editing}
  <input
    class="value-input"
    aria-label={label}
    inputmode={kind === 'number' ? 'decimal' : kind === 'url' ? 'url' : undefined}
    bind:this={input}
    bind:value={draft}
    onkeydown={onInputKeydown}
    onblur={commit}
  />
{:else}
  <span class="value-wrap">
    <button
      class="value"
      class:number={kind === 'number'}
      aria-label={label}
      aria-haspopup={kind === 'select' || kind === 'multiSelect' || kind === 'date' ? 'dialog' : undefined}
      disabled={readonly}
      bind:this={button}
      onclick={start}
      onkeydown={onButtonKeydown}
    >
      {#if chips.length}
        <span class="opts">
          {#each chips as option (option.id)}
            <span class="opt" data-color={option.color}><span>{option.name}</span></span>
          {/each}
        </span>
      {:else if kind === 'date' && formatDate(value)}
        {formatDate(value)}
      {:else if kind === 'number' && formatNumber(value)}
        {formatNumber(value)}
      {:else if kind === 'url' && textValue(value)}
        <span class="link">{textValue(value)}</span>
      {:else if textValue(value)}
        {textValue(value)}
      {:else if placeholder && !readonly}
        <span class="placeholder">{placeholder}</span>
      {/if}
    </button>
    {#if kind === 'url' && textValue(value)}
      <button class="open-url" aria-label="Open link" title="Open link" onclick={() => onOpenUrl(href(textValue(value)))}
        ><ExternalLink size={13} /></button
      >
    {/if}
  </span>
{/if}

{#if popover}
  <ValuePopover
    anchor={popover}
    {property}
    {value}
    {label}
    {onChange}
    {onCreateOption}
    onClose={() => (popover = null)}
  />
{/if}

<style>
  .value-wrap {
    display: flex;
    align-items: center;
    width: 100%;
    min-width: 0;
    height: 100%;
  }

  .value {
    display: flex;
    flex: 1;
    align-items: center;
    width: 100%;
    min-width: 0;
    min-height: var(--cell-height, 32px);
    height: 100%;
    padding: 0 var(--cell-pad, 8px);
    overflow: hidden;
    border: 0;
    border-radius: 0;
    background: none;
    color: inherit;
    text-align: left;
    white-space: nowrap;
    text-overflow: ellipsis;
  }

  button.value:hover:not(:disabled) {
    background: var(--hover);
  }

  button.value:disabled {
    opacity: 1;
  }

  .value.number {
    justify-content: flex-end;
    font-variant-numeric: tabular-nums;
  }

  .value .opts {
    flex-wrap: nowrap;
    overflow: hidden;
  }

  .auto {
    color: var(--muted);
  }

  .placeholder {
    color: var(--faint);
  }

  .check input {
    width: 16px;
    height: 16px;
    margin: 0;
    accent-color: var(--accent);
  }

  .link {
    overflow: hidden;
    color: var(--accent);
    text-decoration: underline;
    text-decoration-color: color-mix(in srgb, currentColor 40%, transparent);
    text-overflow: ellipsis;
  }

  .open-url {
    display: grid;
    flex: none;
    place-items: center;
    width: 24px;
    height: 24px;
    margin-right: 4px;
    padding: 0;
    border: 0;
    border-radius: var(--radius-sm);
    background: none;
    color: var(--muted);
  }

  .open-url:hover {
    background: var(--hover);
    color: var(--fg);
  }

  .value-input {
    width: 100%;
    height: 100%;
    min-height: var(--cell-height, 32px);
    padding: 0 var(--cell-pad, 8px);
    border: 0;
    outline: 2px solid var(--accent);
    outline-offset: -2px;
    background: var(--bg);
  }
</style>
