const TOUCH_QUERY = '(pointer: coarse)';
const NARROW_QUERY = '(max-width: 760px)';
const PHONE_SIDE = 500;
const KEYBOARD_MIN = 140;
const COVERED_SHARE = 0.65;

export function phoneSized(touch: boolean, narrow: boolean, screenWidth: number, screenHeight: number): boolean {
  return touch && (narrow || Math.min(screenWidth, screenHeight) <= PHONE_SIDE);
}

function screenHeight(width: number): number | undefined {
  const { width: w = 0, height: h = 0 } = window.screen ?? {};
  return (width > Math.min(w, h) ? Math.min(w, h) : Math.max(w, h)) || undefined;
}

export class KeyboardWatch {
  #width = 0;
  #tallest = 0;
  #open = false;

  open(width: number, height: number, full = height): boolean {
    if (width !== this.#width) {
      const turnedWhileOpen = this.#open && height < full * COVERED_SHARE;
      this.#width = width;
      this.#tallest = turnedWhileOpen ? height + KEYBOARD_MIN + 1 : height;
    }
    this.#tallest = Math.max(this.#tallest, height);
    this.#open = this.#tallest - height > KEYBOARD_MIN;
    return this.#open;
  }
}

class Device {
  touch = $state(false);
  narrow = $state(false);
  small = $state(false);
  keyboard = $state(false);
  height = $state(0);
  phone = $derived(this.touch && (this.narrow || this.small));
  compact = $derived(this.narrow || this.phone);

  start(): () => void {
    const root = document.documentElement;
    const touch = window.matchMedia?.(TOUCH_QUERY);
    const narrow = window.matchMedia?.(NARROW_QUERY);
    const view = window.visualViewport;
    const watch = new KeyboardWatch();

    const measure = () => {
      this.touch = touch?.matches ?? false;
      this.narrow = narrow?.matches ?? false;
      this.small = phoneSized(this.touch, false, window.screen?.width ?? 0, window.screen?.height ?? 0);
      root.toggleAttribute('data-touch', this.touch);
      root.toggleAttribute('data-phone', this.phone);
      if (!view || view.scale > 1.01) return;
      const open = this.touch && watch.open(window.innerWidth, view.height, screenHeight(window.innerWidth));
      const covered = open && root.clientHeight - view.height > 1;
      root.toggleAttribute('data-covered', covered);
      if (covered) {
        root.style.setProperty('--view-height', `${view.height}px`);
        root.style.setProperty('--view-top', `${view.offsetTop}px`);
      }
      this.keyboard = open;
      this.height = view.height;
    };

    measure();
    touch?.addEventListener('change', measure);
    narrow?.addEventListener('change', measure);
    window.addEventListener('resize', measure);
    view?.addEventListener('resize', measure);
    view?.addEventListener('scroll', measure);
    return () => {
      touch?.removeEventListener('change', measure);
      narrow?.removeEventListener('change', measure);
      window.removeEventListener('resize', measure);
      view?.removeEventListener('resize', measure);
      view?.removeEventListener('scroll', measure);
    };
  }
}

export const device = new Device();
