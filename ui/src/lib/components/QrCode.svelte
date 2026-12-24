<script lang="ts">
  import { encode } from 'uqr';

  interface Props {
    text: string;
    label: string;
  }

  let { text, label }: Props = $props();
  let code = $derived(encode(text, { border: 2 }));
  let path = $derived(
    code.data.flatMap((row, y) => row.flatMap((dark, x) => (dark ? [`M${x} ${y}h1v1h-1z`] : []))).join(''),
  );
</script>

<svg viewBox="0 0 {code.size} {code.size}" role="img" aria-label={label} shape-rendering="crispEdges">
  <rect width={code.size} height={code.size} fill="#fff" />
  <path d={path} fill="#000" />
</svg>

<style>
  svg {
    align-self: center;
    width: min(220px, 100%);
    border-radius: var(--radius-sm);
  }
</style>
