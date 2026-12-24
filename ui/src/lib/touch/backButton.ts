export interface BackSteps {
  back: () => boolean;
  forward: () => void;
}

export class BackButton {
  #depth = 0;
  #spare = 0;

  constructor(readonly steps: BackSteps) {
    this.#depth = depthOf(history.state);
  }

  start(): () => void {
    const onPop = (e: PopStateEvent) => this.#moved(depthOf(e.state));
    window.addEventListener('popstate', onPop);
    return () => window.removeEventListener('popstate', onPop);
  }

  opened() {
    if (this.#spare > 0) {
      this.#spare--;
      return;
    }
    history.pushState({ folio: ++this.#depth }, '');
  }

  closed() {
    if (this.#spare < this.#depth) this.#spare++;
  }

  #moved(depth: number) {
    const back = depth < this.#depth;
    this.#depth = depth;
    this.#spare = Math.min(this.#spare, depth);
    if (!back) this.steps.forward();
    else if (!this.steps.back()) history.back();
  }
}

function depthOf(state: unknown): number {
  const depth = (state as { folio?: unknown } | null)?.folio;
  return typeof depth === 'number' ? depth : 0;
}
