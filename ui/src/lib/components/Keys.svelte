<script lang="ts">
  import { keyParts } from '../shortcuts';
  import { device } from '../touch/device.svelte';

  interface Props {
    combo: string;
  }

  let { combo }: Props = $props();
</script>

{#if !device.touch}<span class="keys">{#each keyParts(combo) as part, i (i)}<kbd>{part.trim() || part}</kbd>{/each}</span>{/if}

<style>
  .keys {
    display: inline-flex;
    flex: none;
    gap: 2px;
  }

  kbd {
    min-width: 18px;
    text-align: center;
    white-space: pre;
  }
</style>
