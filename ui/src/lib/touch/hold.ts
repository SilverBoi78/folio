const HOLD_MS = 380;
const SLOP = 10;
const EDGE = 64;
const EDGE_SPEED = 14;

export interface HoldDrag {
  start: (el: HTMLElement) => boolean;
  move: (x: number, y: number) => void;
  drop: () => void;
  cancel: () => void;
  scroller?: () => HTMLElement | null | undefined;
}

export interface HoldOptions {
  pick: (target: HTMLElement) => HTMLElement | null;
  hold: (el: HTMLElement) => void;
  drag?: HoldDrag;
}

export function hold(node: HTMLElement, options: HoldOptions) {
  let current = options;
  let press: Press | null = null;

  function onStart(e: TouchEvent) {
    press?.cancel();
    press = null;
    if (e.touches.length !== 1) return;
    const target = e.target as HTMLElement;
    if (target.isContentEditable || target.closest('input:not([type="checkbox"]), textarea, select')) return;
    const el = current.pick(target);
    if (el) press = new Press(target, el, e.touches[0], current, () => (press = null));
  }

  function onContextMenu(e: Event) {
    if (!press) return;
    e.preventDefault();
    e.stopPropagation();
    press.lift();
  }

  node.addEventListener('touchstart', onStart, { passive: true });
  node.addEventListener('contextmenu', onContextMenu, true);
  return {
    update: (next: HoldOptions) => {
      current = next;
    },
    destroy: () => {
      node.removeEventListener('touchstart', onStart);
      node.removeEventListener('contextmenu', onContextMenu, true);
    },
  };
}

class Press {
  readonly #from: { x: number; y: number };
  readonly #timer: ReturnType<typeof setTimeout>;
  #lifted = false;
  #ghost: HTMLElement | null = null;
  #x: number;
  #y: number;
  #frame = 0;

  constructor(
    readonly target: HTMLElement,
    readonly el: HTMLElement,
    touch: Touch,
    readonly options: HoldOptions,
    readonly done: () => void,
  ) {
    this.#from = { x: touch.clientX, y: touch.clientY };
    this.#x = touch.clientX;
    this.#y = touch.clientY;
    this.#timer = setTimeout(() => this.lift(), HOLD_MS);
    target.addEventListener('touchmove', this.#onMove, { passive: false });
    target.addEventListener('touchend', this.#onEnd);
    target.addEventListener('touchcancel', this.#onCancel);
  }

  lift() {
    if (this.#lifted) return;
    this.#lifted = true;
    clearTimeout(this.#timer);
    navigator.vibrate?.(8);
    if (this.options.drag) this.el.classList.add('held');
    else this.options.hold(this.el);
  }

  cancel() {
    if (this.#ghost) this.options.drag?.cancel();
    this.#finish();
  }

  #onMove = (e: TouchEvent) => {
    const touch = e.touches[0];
    this.#x = touch.clientX;
    this.#y = touch.clientY;
    const far = Math.hypot(this.#x - this.#from.x, this.#y - this.#from.y) > SLOP;
    if (!this.#lifted) {
      if (far) this.#finish();
      return;
    }
    e.preventDefault();
    if (!this.#ghost) {
      const drag = this.options.drag;
      if (!far || !drag) return;
      if (!drag.start(this.el)) {
        this.#finish();
        return;
      }
      this.#ghost = ghostOf(this.el);
      this.#frame = requestAnimationFrame(this.#scroll);
    }
    this.#follow();
  };

  #onEnd = (e: TouchEvent) => {
    if (this.#lifted) e.preventDefault();
    const { drag, hold } = this.options;
    const [lifted, dragged] = [this.#lifted, !!this.#ghost];
    this.#finish();
    if (dragged) drag?.drop();
    else if (lifted && drag) hold(this.el);
  };

  #onCancel = () => this.cancel();

  #follow() {
    if (this.#ghost) this.#ghost.style.transform = `translate(${this.#x - this.#from.x}px, ${this.#y - this.#from.y}px)`;
    this.options.drag?.move(this.#x, this.#y);
  }

  #scroll = () => {
    const box = this.options.drag?.scroller?.();
    if (box) {
      const rect = box.getBoundingClientRect();
      const before = [box.scrollLeft, box.scrollTop];
      box.scrollBy(pull(this.#x, rect.left, rect.right), pull(this.#y, rect.top, rect.bottom));
      if (box.scrollLeft !== before[0] || box.scrollTop !== before[1]) this.options.drag?.move(this.#x, this.#y);
    }
    this.#frame = requestAnimationFrame(this.#scroll);
  };

  #finish() {
    clearTimeout(this.#timer);
    cancelAnimationFrame(this.#frame);
    this.#ghost?.remove();
    this.#ghost = null;
    this.el.classList.remove('held');
    this.target.removeEventListener('touchmove', this.#onMove);
    this.target.removeEventListener('touchend', this.#onEnd);
    this.target.removeEventListener('touchcancel', this.#onCancel);
    this.done();
  }
}

export function pull(at: number, start: number, end: number): number {
  const edge = Math.min(EDGE, (end - start) / 4);
  if (at < start + edge) return -Math.ceil(EDGE_SPEED * Math.min(1, (start + edge - at) / edge));
  if (at > end - edge) return Math.ceil(EDGE_SPEED * Math.min(1, (at - end + edge) / edge));
  return 0;
}

function ghostOf(el: HTMLElement): HTMLElement {
  const rect = el.getBoundingClientRect();
  const ghost = el.cloneNode(true) as HTMLElement;
  for (const node of [ghost, ...ghost.querySelectorAll('[id]')]) node.removeAttribute('id');
  ghost.classList.remove('held');
  ghost.classList.add('drag-ghost');
  ghost.setAttribute('aria-hidden', 'true');
  ghost.inert = true;
  Object.assign(ghost.style, {
    left: `${rect.left}px`,
    top: `${rect.top}px`,
    width: `${rect.width}px`,
    height: `${rect.height}px`,
  });
  document.body.append(ghost);
  return ghost;
}
