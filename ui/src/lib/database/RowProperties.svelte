<script lang="ts">
  import {
    Calendar,
    CircleChevronDown,
    Clock,
    Hash,
    Link,
    List,
    Plus,
    SquareCheck,
    Text,
  } from '@lucide/svelte';
  import { onMount, type Component } from 'svelte';
  import type { SyncedDoc } from '../sync/SyncedDoc';
  import { getAppUi } from '../ui.svelte';
  import { DatabaseModel } from './model.svelte';
  import PropertyCell from './PropertyCell.svelte';
  import PropertyMenu from './PropertyMenu.svelte';
  import { addOption, addProperty, rowProps, type PropType, type PropValue } from './schema';
  import './database.css';

  interface Props {
    databaseId: string;
    pageId: string;
    synced: SyncedDoc;
    readonly: boolean;
  }

  let { databaseId, pageId, synced, readonly }: Props = $props();
  const ui = getAppUi();
  const ws = ui.workspace;

  const ICONS: Record<PropType, Component> = {
    title: Text,
    text: Text,
    number: Hash,
    select: CircleChevronDown,
    multiSelect: List,
    date: Calendar,
    checkbox: SquareCheck,
    url: Link,
    created: Clock,
    edited: Clock,
  };

  let model = $state.raw<DatabaseModel | null>(null);
  let values = $state.raw<Record<string, PropValue>>({});
  let editedAt = $state(0);
  let menu = $state<{ id: string; anchor: HTMLElement } | null>(null);
  let createdAt = $derived(ws.byId.get(pageId)?.createdAt ?? 0);
  let editing = $derived(menu ? model?.property(menu.id) : undefined);

  onMount(() => {
    let cancelled = false;
    let opened: DatabaseModel | null = null;
    DatabaseModel.open(ws, databaseId)
      .then((m) => {
        opened = m;
        if (cancelled) void m.close();
        else model = m;
      })
      .catch(() => {});
    const props = rowProps(synced.doc);
    const read = () => (values = props.toJSON() as Record<string, PropValue>);
    read();
    props.observe(read);
    const refreshEdited = () =>
      ws.backend
        .pageEditedAt(pageId)
        .then((t) => (editedAt = t ?? 0))
        .catch(() => {});
    void refreshEdited();
    const stop = ws.backend.onIndexChanged(refreshEdited);
    return () => {
      cancelled = true;
      props.unobserve(read);
      stop();
      void opened?.close();
    };
  });

  function set(key: string, value: PropValue) {
    const props = rowProps(synced.doc);
    const empty = value === null || value === '' || (Array.isArray(value) && value.length === 0);
    if (empty) props.delete(key);
    else props.set(key, value);
  }

  function add(anchor: HTMLElement) {
    if (!model) return;
    const id = addProperty(model.doc, 'text');
    menu = { id, anchor };
  }
</script>

{#if model}
  <section class="row-props" aria-label="Properties">
    {#each model.properties as property (property.id)}
      {@const Icon = ICONS[property.type]}
      <div class="prop">
        <button
          class="name"
          disabled={readonly}
          aria-label="Edit property {property.name || 'Untitled'}"
          title="Edit property"
          onclick={(e) => (menu = { id: property.id, anchor: e.currentTarget })}
        >
          <Icon size={14} /><span>{property.name || 'Untitled'}</span>
        </button>
        <div class="field">
          <PropertyCell
            {property}
            value={values[property.id] ?? null}
            {createdAt}
            editedAt={Math.max(editedAt, createdAt)}
            {readonly}
            label={property.name || 'Untitled property'}
            placeholder="Empty"
            onChange={(v) => set(property.id, v)}
            onCreateOption={(name) => (model ? addOption(model.doc, property.id, name) : null)}
            onOpenUrl={(url) => ws.backend.openExternal(url)}
          />
        </div>
      </div>
    {/each}
    {#if !readonly}
      <button class="add" onclick={(e) => add(e.currentTarget)}><Plus size={14} />Add a property</button>
    {/if}
  </section>
  {#if menu && editing}
    <PropertyMenu {model} property={editing} anchor={menu.anchor} onClose={() => (menu = null)} />
  {/if}
{/if}

<style>
  .row-props {
    display: flex;
    flex-direction: column;
    gap: 1px;
    margin: 0 0 var(--space-5);
    padding-bottom: var(--space-3);
    border-bottom: 1px solid var(--line);
    font-size: var(--text-ui);
    --cell-height: 30px;
    --cell-pad: 6px;
  }

  .prop {
    display: grid;
    grid-template-columns: minmax(110px, 160px) minmax(0, 1fr);
    align-items: center;
    gap: 8px;
    min-height: 32px;
  }

  .name {
    display: flex;
    align-items: center;
    gap: 6px;
    min-width: 0;
    min-height: 30px;
    padding: 0 6px;
    border: 0;
    border-radius: var(--radius-sm);
    background: none;
    color: var(--muted);
    text-align: left;
  }

  .name span {
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
  }

  .name:hover:not(:disabled) {
    background: var(--hover);
  }

  .name:disabled {
    opacity: 1;
  }

  .field {
    display: flex;
    align-items: center;
    min-width: 0;
    min-height: 30px;
    border-radius: var(--radius-sm);
    overflow: hidden;
  }

  .field :global(.value) {
    border-radius: var(--radius-sm);
  }

  .add {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    align-self: flex-start;
    min-height: 30px;
    padding: 0 6px;
    border: 0;
    border-radius: var(--radius-sm);
    background: none;
    color: var(--faint);
  }

  .add:hover {
    background: var(--hover);
    color: var(--muted);
  }

  @media print {
    .add {
      display: none;
    }
  }
</style>
