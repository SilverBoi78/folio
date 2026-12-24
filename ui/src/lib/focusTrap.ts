const FOCUSABLE = 'button:not([disabled]), input:not([disabled]), select:not([disabled]), textarea:not([disabled]), a[href]';

export function trapTab(panel: HTMLElement, e: KeyboardEvent) {
  if (e.key !== 'Tab') return;
  const focusable = [...panel.querySelectorAll<HTMLElement>(FOCUSABLE)];
  if (!focusable.length) return;
  const [first, last] = [focusable[0], focusable[focusable.length - 1]];
  const target = e.shiftKey ? first : last;
  if (document.activeElement !== target && !(e.shiftKey && document.activeElement === panel)) return;
  e.preventDefault();
  (e.shiftKey ? last : first).focus();
}
