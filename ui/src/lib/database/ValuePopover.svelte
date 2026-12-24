<script lang="ts">
  import OptionPicker from './OptionPicker.svelte';
  import Popover from './Popover.svelte';
  import type { Property, PropValue } from './schema';
  import { today } from '../dates';

  interface Props {
    anchor: HTMLElement;
    property: Property;
    value: PropValue;
    label: string;
    onChange: (value: PropValue) => void;
    onCreateOption: (name: string) => string | null;
    onClose: () => void;
  }

  let { anchor, property, value, label, onChange, onCreateOption, onClose }: Props = $props();
</script>

{#if property.type === 'select' || property.type === 'multiSelect'}
  <OptionPicker {anchor} {property} {value} {onChange} onCreate={onCreateOption} {onClose} />
{:else if property.type === 'date'}
  <Popover {anchor} label="Choose a date" width="240px" {onClose}>
    <input
      class="db-input"
      type="date"
      aria-label={label}
      data-autofocus
      value={typeof value === 'string' ? value.slice(0, 10) : ''}
      onchange={(e) => onChange(e.currentTarget.value || null)}
      onkeydown={(e) => {
        if (e.key === 'Enter') onClose();
      }}
    />
    <button onclick={() => onChange(today())}>Today</button>
    <button
      onclick={() => {
        onChange(null);
        onClose();
      }}>Clear</button
    >
  </Popover>
{/if}
