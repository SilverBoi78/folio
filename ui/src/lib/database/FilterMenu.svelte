<script lang="ts">
  import { Plus, X } from '@lucide/svelte';
  import type { DatabaseModel } from './model.svelte';
  import Popover from './Popover.svelte';
  import { OPS } from './query';
  import { TITLE, TITLE_PROPERTY, updateView, type Filter, type Op, type Property, type PropValue, type View } from './schema';
  import { parseNumber } from './values';

  interface Props {
    model: DatabaseModel;
    view: View;
    anchor: HTMLElement;
    onClose: () => void;
  }

  let { model, view, anchor, onClose }: Props = $props();
  let choices = $derived<Property[]>([TITLE_PROPERTY, ...model.properties]);

  function propertyOf(id: string): Property | undefined {
    return id === TITLE ? TITLE_PROPERTY : model.property(id);
  }

  function save(filters: Filter[]) {
    updateView(model.doc, view.id, { filters });
  }

  function patch(i: number, change: Partial<Filter>) {
    save(view.filters.map((f, j) => (j === i ? { ...f, ...change } : f)));
  }

  function fresh(property: Property): Filter {
    const op = OPS[property.type][0].op;
    const value: PropValue = property.type === 'checkbox' ? true : null;
    return { property: property.id, op, value };
  }

  function setProperty(i: number, id: string) {
    const property = propertyOf(id);
    if (property) save(view.filters.map((f, j) => (j === i ? fresh(property) : f)));
  }
</script>

<Popover {anchor} label="Filters" width="min(460px, calc(100vw - 16px))" {onClose}>
  {#each view.filters as filter, i (i)}
    {@const property = propertyOf(filter.property)}
    {#if property}
      {@const op = OPS[property.type].find((o) => o.op === filter.op) ?? OPS[property.type][0]}
      <div class="row filter">
        <select aria-label="Filter property" value={property.id} onchange={(e) => setProperty(i, e.currentTarget.value)}>
          {#each choices as choice (choice.id)}
            <option value={choice.id}>{choice.name || 'Untitled property'}</option>
          {/each}
        </select>
        <select aria-label="Filter condition" value={op.op} onchange={(e) => patch(i, { op: e.currentTarget.value as Op })}>
          {#each OPS[property.type] as o (o.op)}
            <option value={o.op}>{o.label}</option>
          {/each}
        </select>
        {#if op.needsValue}
          {#if property.type === 'select' || property.type === 'multiSelect'}
            <select
              aria-label="Filter value"
              value={typeof filter.value === 'string' ? filter.value : ''}
              onchange={(e) => patch(i, { value: e.currentTarget.value || null })}
            >
              <option value="">Choose…</option>
              {#each property.options as option (option.id)}
                <option value={option.id}>{option.name || 'Unnamed'}</option>
              {/each}
            </select>
          {:else if property.type === 'checkbox'}
            <select
              aria-label="Filter value"
              value={filter.value === false ? 'false' : 'true'}
              onchange={(e) => patch(i, { value: e.currentTarget.value === 'true' })}
            >
              <option value="true">checked</option>
              <option value="false">not checked</option>
            </select>
          {:else if property.type === 'date' || property.type === 'created' || property.type === 'edited'}
            <input
              class="db-input"
              type="date"
              aria-label="Filter value"
              value={typeof filter.value === 'string' ? filter.value : ''}
              onchange={(e) => patch(i, { value: e.currentTarget.value || null })}
            />
          {:else if property.type === 'number'}
            <input
              class="db-input"
              inputmode="decimal"
              aria-label="Filter value"
              value={typeof filter.value === 'number' ? String(filter.value) : ''}
              oninput={(e) => patch(i, { value: parseNumber(e.currentTarget.value) })}
            />
          {:else}
            <input
              class="db-input"
              aria-label="Filter value"
              placeholder="Value"
              value={typeof filter.value === 'string' ? filter.value : ''}
              oninput={(e) => patch(i, { value: e.currentTarget.value })}
            />
          {/if}
        {/if}
        <button
          class="remove"
          aria-label="Remove this filter"
          title="Remove filter"
          onclick={() => save(view.filters.filter((_, j) => j !== i))}><X size={14} /></button
        >
      </div>
    {/if}
  {:else}
    <p class="hint">Show only the rows you want. Every filter has to match.</p>
  {/each}
  <button onclick={() => save([...view.filters, fresh(TITLE_PROPERTY)])}><Plus size={15} />Add a filter</button>
</Popover>

<style>
  .filter {
    flex-wrap: wrap;
    padding: 2px 4px;
  }

  .filter select {
    max-width: 150px;
  }

  .filter .db-input {
    flex: 1;
    width: auto;
    min-width: 110px;
  }

  .remove {
    justify-content: center;
    width: 30px;
    margin-left: auto;
    padding: 0 !important;
  }
</style>
