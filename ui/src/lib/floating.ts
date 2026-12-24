import { computePosition, flip, offset, shift, type Placement, type ReferenceElement } from '@floating-ui/dom';

export function placeAt(anchor: ReferenceElement, el: HTMLElement, placement: Placement = 'bottom-start', gap = 4) {
  void computePosition(anchor, el, {
    strategy: 'fixed',
    placement,
    middleware: [offset(gap), flip({ padding: 8 }), shift({ padding: 8 })],
  }).then(({ x, y }) => Object.assign(el.style, { left: `${x}px`, top: `${y}px` }));
}
