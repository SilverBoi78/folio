<script lang="ts">
  import { autoUpdate, type Placement, type VirtualElement } from '@floating-ui/dom';
  import { onMount, type Snippet } from 'svelte';
  import { placeAt } from '../floating';

  interface Props {
    anchor: HTMLElement | VirtualElement;
    label: string;
    placement?: Placement;
    width?: string;
    onClose: () => void;
    children: Snippet;
  }

  let { anchor, label, placement = 'bottom-start', width, onClose, children }: Props = $props();
  let el: HTMLDivElement;

  onMount(() => {
    const place = () =>
      placeAt(anchor, el, placement);
    const stop = autoUpdate(anchor, el, place);
    const first = el.querySelector<HTMLElement>('[data-autofocus]') ?? el.querySelector<HTMLElement>('input, select, button');
    first?.focus();
    return stop;
  });

  function close() {
    const target = anchor;
    onClose();
    if (target instanceof HTMLElement && target.isConnected) target.focus();
  }

  function onKeydown(e: KeyboardEvent) {
    if (e.key === 'Escape') {
      e.preventDefault();
      e.stopPropagation();
      close();
    }
  }
</script>

<button class="menu-backdrop" tabindex="-1" aria-label="Close {label}" onclick={close}></button>
<div class="menu popover" role="dialog" tabindex="-1" aria-label={label} style:width bind:this={el} onkeydown={onKeydown}>
  {@render children()}
</div>

<style>
  .popover {
    max-height: min(460px, 70vh);
    gap: 2px;
  }
</style>
