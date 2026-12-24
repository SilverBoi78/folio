import type { Answer, Ask, FromWorker, ToWorker } from './messages';

export type OnEvent = (event: string, bytes?: Uint8Array) => void;

type Waiting = { resolve: (answer: Answer) => void; reject: (error: Error) => void };

const CRASHED = 'Folio stopped working in this tab. Reload the page to go on.';

export class Engine {
  #worker: Worker | null = null;
  #waiting = new Map<number, Waiting>();
  #next = 1;
  onEvent: OnEvent = () => {};

  constructor(readonly origin: string) {}

  ask(ask: Ask): Promise<Answer> {
    const worker = (this.#worker ??= this.#open());
    const id = this.#next++;
    return new Promise((resolve, reject) => {
      this.#waiting.set(id, { resolve, reject });
      worker.postMessage({ id, origin: this.origin, ask } satisfies ToWorker);
    });
  }

  async request<T>(method: string, body: Record<string, unknown> = {}): Promise<T> {
    const answer = await this.ask({ kind: 'request', method, body: JSON.stringify(body) });
    return (typeof answer === 'string' ? JSON.parse(answer) : null) as T;
  }

  close() {
    this.#worker?.terminate();
    this.#worker = null;
    this.#fail('Folio was closed.');
  }

  #open(): Worker {
    const worker = new Worker(new URL('./worker.ts', import.meta.url), { type: 'module', name: 'folio' });
    worker.onmessage = ({ data }: MessageEvent<FromWorker>) => {
      if ('event' in data) {
        this.onEvent(data.event, data.bytes);
        return;
      }
      const waiting = this.#waiting.get(data.id);
      this.#waiting.delete(data.id);
      if ('error' in data) waiting?.reject(new Error(data.error));
      else waiting?.resolve(data.answer);
    };
    worker.onerror = (e) => {
      console.error('folio: the background worker failed', e.message);
      this.#fail(CRASHED);
    };
    return worker;
  }

  #fail(message: string) {
    for (const waiting of this.#waiting.values()) waiting.reject(new Error(message));
    this.#waiting.clear();
  }
}
