import { device } from './device.svelte';
import { openLayer } from './layers';

const START = 8;
const FAR = 90;
const FAST = 0.5;

export function sheet(node: HTMLElement, close: () => void) {
  let current = close;
  const release = openLayer(() => current());
  let from: { x: number; y: number; at: number } | null = null;
  let pulled = 0;

  function scrolledDown(target: EventTarget | null): boolean {
    for (let el = target as HTMLElement | null; el; el = el.parentElement) {
      if (el.scrollTop > 0) return true;
      if (el === node) return false;
    }
    return false;
  }

  function onStart(e: TouchEvent) {
    from = null;
    if (!device.phone || e.touches.length !== 1 || scrolledDown(e.target)) return;
    if ((e.target as HTMLElement).closest('input, select, textarea')) return;
    const { clientX, clientY } = e.touches[0];
    from = { x: clientX, y: clientY, at: e.timeStamp };
    pulled = 0;
  }

  function onMove(e: TouchEvent) {
    if (!from) return;
    const { clientX, clientY } = e.touches[0];
    const down = clientY - from.y;
    if (!pulled) {
      if (Math.max(Math.abs(down), Math.abs(clientX - from.x)) < START) return;
      if (down <= 0 || down < Math.abs(clientX - from.x)) {
        from = null;
        return;
      }
    }
    e.preventDefault();
    pulled = Math.max(1, down);
    node.style.transition = 'none';
    node.style.transform = `translateY(${pulled}px)`;
  }

  function onEnd(e: TouchEvent) {
    if (!from || !pulled) {
      from = null;
      return;
    }
    const speed = pulled / Math.max(1, e.timeStamp - from.at);
    from = null;
    node.style.transition = 'transform var(--dur) var(--ease-out)';
    if (e.type === 'touchend' && (pulled > FAR || (speed > FAST && pulled > START * 3))) current();
    else node.style.transform = '';
    pulled = 0;
  }

  node.addEventListener('touchstart', onStart, { passive: true });
  node.addEventListener('touchmove', onMove, { passive: false });
  node.addEventListener('touchend', onEnd);
  node.addEventListener('touchcancel', onEnd);
  return {
    update: (next: () => void) => {
      current = next;
    },
    destroy: () => {
      node.removeEventListener('touchstart', onStart);
      node.removeEventListener('touchmove', onMove);
      node.removeEventListener('touchend', onEnd);
      node.removeEventListener('touchcancel', onEnd);
      release();
    },
  };
}
