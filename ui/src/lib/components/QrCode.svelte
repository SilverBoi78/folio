<script lang="ts">
  import { encodeQR } from 'qr';

  interface Props {
    text: string;
    label: string;
  }

  let { text, label }: Props = $props();
  let rows = $derived(encodeQR(text, 'raw', { border: 2, ecc: 'medium' }));
  let path = $derived(
    rows.flatMap((row, y) => row.flatMap((dark, x) => (dark ? [`M${x} ${y}h1v1h-1z`] : []))).join(''),
  );
</script>

<svg viewBox="0 0 {rows.length} {rows.length}" role="img" aria-label={label} shape-rendering="crispEdges">
  <rect width={rows.length} height={rows.length} fill="#fff" />
  <path d={path} fill="#000" />
</svg>

<style>
  svg {
    align-self: center;
    width: min(220px, 100%);
    border-radius: var(--radius-sm);
  }
</style>
