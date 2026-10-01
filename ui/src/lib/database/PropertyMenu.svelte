<script lang="ts">
  import { ArrowDownWideNarrow, ArrowLeft, ArrowRight, ArrowUpNarrowWide, EyeOff, Plus, Trash, X } from '@lucide/svelte';
  import type { DatabaseModel } from './model.svelte';
  import Popover from './Popover.svelte';
  import {
    addOption,
    COLORS,
    deleteOption,
    deleteProperty,
    moveProperty,
    renameProperty,
    setPropertyType,
    TYPES,
    updateOption,
    updateView,
    type Property,
    type PropType,
    type View,
  } from './schema';

  interface Props {
    model: DatabaseModel;
    property: Property;
    view?: View;
    anchor: HTMLElement;
    onClose: () => void;
  }

  let { model, property, view, anchor, onClose }: Props = $props();
  let confirmDelete = $state(false);
  let index = $derived(model.properties.findIndex((p) => p.id === property.id));
  let live = $derived(model.properties.find((p) => p.id === property.id) ?? property);
  let hasOptions = $derived(live.type === 'select' || live.type === 'multiSelect');

  function run(action: () => void, close = true) {
    action();
    if (close) onClose();
  }

  function nextColor(color: string) {
    return COLORS[(COLORS.indexOf(color as (typeof COLORS)[number]) + 1) % COLORS.length];
  }
</script>

<Popover {anchor} label="Edit property {live.name}" width="270px" {onClose}>
  <input
    class="db-input"
    aria-label="Property name"
    value={live.name}
    oninput={(e) => renameProperty(model.doc, live.id, e.currentTarget.value)}
    onkeydown={(e) => e.key === 'Enter' && onClose()}
  />
  <label class="row field">
    <span>Type</span>
    <select
      value={live.type}
      onchange={(e) => setPropertyType(model.doc, live.id, e.currentTarget.value as Exclude<PropType, 'title'>)}
    >
      {#each TYPES as t (t.type)}
        <option value={t.type}>{t.label}</option>
      {/each}
    </select>
  </label>

  {#if hasOptions}
    <p class="section-label">Options</p>
    {#each live.options as option (option.id)}
      <div class="row option">
        <button
          class="swatch opt"
          data-color={option.color}
          aria-label="Change the color of {option.name || 'this option'}"
          title="Change color"
          onclick={() => updateOption(model.doc, live.id, option.id, { color: nextColor(option.color) })}
        ></button>
        <input
          class="db-input"
          aria-label="Option name"
          value={option.name}
          oninput={(e) => updateOption(model.doc, live.id, option.id, { name: e.currentTarget.value })}
        />
        <button
          class="small"
          aria-label="Delete option {option.name}"
          title="Delete option"
          onclick={() => deleteOption(model.doc, live.id, option.id)}><X size={14} /></button
        >
      </div>
    {/each}
    <button onclick={() => addOption(model.doc, live.id, `Option ${live.options.length + 1}`)}
      ><Plus size={15} />Add an option</button
    >
  {/if}

  {#if view}
    {@const current = view}
    <p class="section-label">In this view</p>
    <button onclick={() => run(() => updateView(model.doc, current.id, { sort: { property: live.id, descending: false } }))}
      ><ArrowUpNarrowWide size={15} />Sort ascending</button
    >
    <button onclick={() => run(() => updateView(model.doc, current.id, { sort: { property: live.id, descending: true } }))}
      ><ArrowDownWideNarrow size={15} />Sort descending</button
    >
    <button onclick={() => run(() => updateView(model.doc, current.id, { hidden: [...current.hidden, live.id] }))}
      ><EyeOff size={15} />Hide in this view</button
    >
  {/if}
  <p class="section-label">{view ? 'Everywhere' : 'Property'}</p>
  {#if index > 0}
    <button onclick={() => run(() => moveProperty(model.doc, live.id, -1), false)}><ArrowLeft size={15} />{view ? 'Move left' : 'Move up'}</button>
  {/if}
  {#if index < model.properties.length - 1}
    <button onclick={() => run(() => moveProperty(model.doc, live.id, 1), false)}><ArrowRight size={15} />{view ? 'Move right' : 'Move down'}</button>
  {/if}
  <button
    class="danger"
    onclick={() => {
      if (confirmDelete) run(() => deleteProperty(model.doc, live.id));
      else confirmDelete = true;
    }}><Trash size={15} />{confirmDelete ? 'Click again to delete it from every row' : 'Delete property'}</button
  >
</Popover>

<style>
  .field {
    justify-content: space-between;
    padding: 6px 8px 2px;
    color: var(--muted);
  }

  .option {
    padding: 0 4px;
  }

  .option .db-input {
    min-height: 28px;
  }

  .swatch {
    flex: none;
    width: 22px;
    min-height: 22px !important;
    height: 22px;
    padding: 0 !important;
    border: 1px solid var(--line) !important;
  }

  .small {
    flex: none;
    justify-content: center;
    width: 28px;
    padding: 0 !important;
  }
</style>
