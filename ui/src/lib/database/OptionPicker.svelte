<script lang="ts">
  import { Check, Plus, X } from '@lucide/svelte';
  import Popover from './Popover.svelte';
  import type { Property, PropValue } from './schema';
  import { selected } from './values';

  interface Props {
    anchor: HTMLElement;
    property: Property;
    value: PropValue;
    onChange: (value: PropValue) => void;
    onCreate: (name: string) => string | null;
    onClose: () => void;
  }

  let { anchor, property, value, onChange, onCreate, onClose }: Props = $props();
  let query = $state('');
  let active = $state(0);

  let multi = $derived(property.type === 'multiSelect');
  let chosen = $derived(selected(property, value));
  let matching = $derived(
    property.options.filter((o) => o.name.toLowerCase().includes(query.trim().toLowerCase())),
  );
  let canCreate = $derived(
    query.trim() !== '' && !property.options.some((o) => o.name.trim().toLowerCase() === query.trim().toLowerCase()),
  );
  let count = $derived(matching.length + (canCreate ? 1 : 0));

  function toggle(id: string) {
    if (!multi) {
      onChange(chosen[0]?.id === id ? null : id);
      onClose();
      return;
    }
    const ids = chosen.map((o) => o.id);
    onChange(ids.includes(id) ? ids.filter((i) => i !== id) : [...ids, id]);
    query = '';
  }

  function remove(id: string) {
    onChange(multi ? chosen.map((o) => o.id).filter((i) => i !== id) : null);
  }

  function create() {
    const name = query.trim();
    if (!name) return;
    const id = onCreate(name);
    if (id) toggle(id);
    query = '';
  }

  function onKeydown(e: KeyboardEvent) {
    if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
      e.preventDefault();
      if (count) active = (active + (e.key === 'ArrowDown' ? 1 : count - 1)) % count;
    } else if (e.key === 'Enter') {
      e.preventDefault();
      const option = matching[active];
      if (option) toggle(option.id);
      else if (canCreate) create();
    } else if (e.key === 'Backspace' && !query && chosen.length) {
      remove(chosen[chosen.length - 1].id);
    }
  }
</script>

<Popover {anchor} label="Choose {property.name || 'an option'}" width="260px" {onClose}>
  {#if chosen.length}
    <div class="opts chosen">
      {#each chosen as option (option.id)}
        <span class="opt" data-color={option.color}>
          <span>{option.name}</span>
          <button class="unpick" aria-label="Remove {option.name}" onclick={() => remove(option.id)}><X size={12} /></button>
        </span>
      {/each}
    </div>
  {/if}
  <input
    class="db-input"
    data-autofocus
    placeholder={property.options.length ? 'Search or add an option' : 'Type to add an option'}
    aria-label="Search or add an option"
    bind:value={query}
    oninput={() => (active = 0)}
    onkeydown={onKeydown}
  />
  <div role="listbox" aria-label="Options" aria-multiselectable={multi}>
    {#each matching as option, i (option.id)}
      {@const isChosen = chosen.includes(option)}
      <button
        role="option"
        aria-selected={i === active}
        aria-checked={isChosen}
        onmouseenter={() => (active = i)}
        onclick={() => toggle(option.id)}
      >
        <span class="opt" data-color={option.color}><span>{option.name || 'Unnamed'}</span></span>
        {#if isChosen}<span class="tick"><Check size={14} /></span>{/if}
      </button>
    {/each}
    {#if canCreate}
      <button
        role="option"
        aria-selected={active === matching.length}
        onmouseenter={() => (active = matching.length)}
        onclick={create}
      >
        <Plus size={14} />Add “{query.trim()}”
      </button>
    {:else if !matching.length}
      <p class="hint">No options yet.</p>
    {/if}
  </div>
</Popover>

<style>
  .chosen {
    padding: 4px 4px 6px;
  }

  .unpick {
    display: grid;
    place-items: center;
    width: 16px;
    min-height: 16px !important;
    height: 16px;
    margin-right: -4px;
    padding: 0 !important;
    border: 0;
    border-radius: 50%;
    background: none !important;
    color: inherit;
    opacity: 0.7;
  }

  .unpick:hover {
    opacity: 1;
  }

  [role='listbox'] {
    display: flex;
    flex-direction: column;
    gap: 1px;
    margin-top: 4px;
  }

  .tick {
    display: grid;
    margin-left: auto;
    color: var(--accent);
  }
</style>
