<script lang="ts">
  import { keyParts } from '../shortcuts';

  interface Props {
    combo: string;
  }

  let { combo }: Props = $props();
</script>

<span class="keys">{#each keyParts(combo) as part, i (i)}<kbd>{part.trim() || part}</kbd>{/each}</span>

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
