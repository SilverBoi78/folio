<script lang="ts">
  import { Eye, EyeOff, Plus } from '@lucide/svelte';
  import type { DatabaseModel } from './model.svelte';
  import Popover from './Popover.svelte';
  import { addProperty, TYPES, typeLabel, updateView, type PropType, type View } from './schema';

  interface Props {
    model: DatabaseModel;
    view: View;
    anchor: HTMLElement;
    onEdit: (propertyId: string) => void;
    onClose: () => void;
  }

  let { model, view, anchor, onEdit, onClose }: Props = $props();
  let adding = $state(false);

  function toggle(id: string) {
    const hidden = view.hidden.includes(id) ? view.hidden.filter((h) => h !== id) : [...view.hidden, id];
    updateView(model.doc, view.id, { hidden });
  }

  function add(type: Exclude<PropType, 'title'>) {
    const id = addProperty(model.doc, type);
    adding = false;
    onEdit(id);
  }
</script>

<Popover {anchor} label="Properties" width="280px" {onClose}>
  {#if adding}
    <p class="section-label">Choose a type</p>
    {#each TYPES as t (t.type)}
      <button onclick={() => add(t.type)}>{t.label}</button>
    {/each}
  {:else}
    {#each model.properties as property (property.id)}
      {@const shown = !view.hidden.includes(property.id)}
      <div class="row prop">
        <button class="name" onclick={() => onEdit(property.id)} title="Edit property">
          <span class="label">{property.name || 'Untitled property'}</span>
          <small>{typeLabel(property.type)}</small>
        </button>
        <button
          class="eye"
          aria-pressed={shown}
          aria-label="{shown ? 'Hide' : 'Show'} {property.name || 'property'}"
          title={shown ? 'Hide in this view' : 'Show in this view'}
          onclick={() => toggle(property.id)}
        >
          {#if shown}<Eye size={15} />{:else}<EyeOff size={15} />{/if}
        </button>
      </div>
    {:else}
      <p class="hint">Rows only have a name so far.</p>
    {/each}
    <button onclick={() => (adding = true)}><Plus size={15} />New property</button>
  {/if}
</Popover>

<style>
  .prop .name {
    flex: 1;
    min-width: 0;
  }

  .label {
    flex: 1;
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
  }

  small {
    color: var(--muted);
  }

  .eye {
    justify-content: center;
    width: 32px;
    padding: 0 !important;
  }

  .eye[aria-pressed='false'] {
    color: var(--faint);
  }
</style>
