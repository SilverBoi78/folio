<script lang="ts">
  import { X } from '@lucide/svelte';
  import type { DatabaseModel } from './model.svelte';
  import Popover from './Popover.svelte';
  import { TITLE, TITLE_PROPERTY, updateView, type Property, type View } from './schema';

  interface Props {
    model: DatabaseModel;
    view: View;
    anchor: HTMLElement;
    onClose: () => void;
  }

  let { model, view, anchor, onClose }: Props = $props();
  let choices = $derived<Property[]>([TITLE_PROPERTY, ...model.properties]);
  let current = $derived(
    view.sort && (view.sort.property === TITLE || model.property(view.sort.property)) ? view.sort : null,
  );
</script>

<Popover {anchor} label="Sort" width="320px" {onClose}>
  <div class="row sort">
    <select
      aria-label="Sort by"
      value={current?.property ?? ''}
      onchange={(e) =>
        updateView(model.doc, view.id, {
          sort: e.currentTarget.value ? { property: e.currentTarget.value, descending: current?.descending ?? false } : null,
        })}
    >
      <option value="">Page order</option>
      {#each choices as choice (choice.id)}
        <option value={choice.id}>{choice.name || 'Untitled property'}</option>
      {/each}
    </select>
    {#if current}
      <select
        aria-label="Sort direction"
        value={current.descending ? 'desc' : 'asc'}
        onchange={(e) =>
          updateView(model.doc, view.id, {
            sort: { property: current.property, descending: e.currentTarget.value === 'desc' },
          })}
      >
        <option value="asc">Ascending</option>
        <option value="desc">Descending</option>
      </select>
      <button class="remove" aria-label="Remove sort" title="Remove sort" onclick={() => updateView(model.doc, view.id, { sort: null })}
        ><X size={14} /></button
      >
    {/if}
  </div>
  <p class="hint">
    {current ? 'Empty values always go last.' : 'Rows keep the order you dragged them into.'}
  </p>
</Popover>

<style>
  .sort {
    padding: 4px;
  }

  .sort select:first-child {
    flex: 1;
  }

  .remove {
    justify-content: center;
    width: 30px;
    padding: 0 !important;
  }
</style>
