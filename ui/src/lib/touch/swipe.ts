import { device } from './device.svelte';

const START = 12;
const FAR = 56;
const SLOPE = 1.7;

export interface SwipeOptions {
  towards: 'left' | 'right';
  run: () => void;
}

export function swipe(node: HTMLElement, options: SwipeOptions) {
  let current = options;
  let from: { x: number; y: number } | null = null;
  let sure = false;

  function onStart(e: TouchEvent) {
    from = null;
    sure = false;
    if (!device.compact || e.touches.length !== 1) return;
    if ((e.target as HTMLElement).closest('input, select, [role="toolbar"]')) return;
    if (!(getSelection()?.isCollapsed ?? true)) return;
    from = { x: e.touches[0].clientX, y: e.touches[0].clientY };
  }

  function onMove(e: TouchEvent) {
    if (!from) return;
    if (e.defaultPrevented || e.touches.length !== 1) {
      from = null;
      return;
    }
    const sign = current.towards === 'right' ? 1 : -1;
    const along = (e.touches[0].clientX - from.x) * sign;
    const across = Math.abs(e.touches[0].clientY - from.y);
    if (!sure) {
      if (Math.max(Math.abs(along), across) < START) return;
      if (along < across * SLOPE || scrollsAlong(e.target as HTMLElement, node, sign)) {
        from = null;
        return;
      }
      sure = true;
    }
    if (e.cancelable) e.preventDefault();
    if (along > FAR) {
      from = null;
      current.run();
    }
  }

  node.addEventListener('touchstart', onStart, { passive: true });
  node.addEventListener('touchmove', onMove, { passive: false });
  return {
    update: (next: SwipeOptions) => {
      current = next;
    },
    destroy: () => {
      node.removeEventListener('touchstart', onStart);
      node.removeEventListener('touchmove', onMove);
    },
  };
}

function scrollsAlong(target: HTMLElement, until: HTMLElement, sign: number): boolean {
  for (let el: HTMLElement | null = target; el && el !== until; el = el.parentElement) {
    if (el.scrollWidth <= el.clientWidth + 1) continue;
    const { overflowX } = getComputedStyle(el);
    if (overflowX !== 'auto' && overflowX !== 'scroll') continue;
    if (sign > 0 ? el.scrollLeft > 0 : el.scrollLeft < el.scrollWidth - el.clientWidth - 1) return true;
  }
  return false;
}
