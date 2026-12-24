import type { Engine, OnEvent } from './engine';
import type { Answer } from './messages';

type Call = { method: string; body: string; bytes?: Uint8Array };

type Message =
  | { t: 'hello' }
  | { t: 'leader'; tab: string }
  | { t: 'call'; from: string; id: number; call: Call }
  | { t: 'reply'; to: string; id: number; answer?: Answer; error?: string }
  | { t: 'event'; event: string; bytes?: Uint8Array };

type Waiting = { call: Call; resolve: (answer: Answer) => void; reject: (error: Error) => void };

export interface CoreCalls {
  call(method: string, body: Record<string, unknown>, bytes?: Uint8Array): Promise<Answer>;
}

const OPEN_TRIES = 40;
const OPEN_WAIT_MS = 150;
const ONCE_ONLY = new Set(['transferPages', 'importFiles']);
const MOVED = 'The tab doing this was closed before it finished. Check the pages, then try again if needed.';

export class SharedCore implements CoreCalls {
  readonly #tab = crypto.randomUUID();
  readonly #channel: BroadcastChannel;
  #waiting = new Map<number, Waiting>();
  #next = 1;
  #leader: string | null = null;
  #release: () => void = () => {};
  #closed = false;
  onEvent: OnEvent = () => {};
  onNewLeader: () => void = () => {};

  constructor(
    readonly engine: Engine,
    readonly name: string,
    readonly start: () => Promise<void>,
  ) {
    this.#channel = new BroadcastChannel(name);
    this.#channel.onmessage = ({ data }: MessageEvent<Message>) => this.#receive(data);
  }

  open(): Promise<void> {
    return new Promise((resolve, reject) => {
      const first = this.onNewLeader;
      this.onNewLeader = () => {
        this.onNewLeader = first;
        resolve();
      };
      navigator.locks
        .request(this.name, async () => {
          if (this.#closed) return;
          const held = new Promise<void>((done) => (this.#release = done));
          this.engine.onEvent = (event, bytes) => {
            this.onEvent(event, bytes);
            this.#post({ t: 'event', event, bytes });
          };
          await this.#startWhenFree();
          if (this.#closed) return;
          this.#lead(this.#tab);
          this.#post({ t: 'leader', tab: this.#tab });
          await held;
        })
        .catch((e: unknown) => {
          console.error('folio: this tab could not take over', e);
          reject(e instanceof Error ? e : new Error(String(e)));
        });
      this.#post({ t: 'hello' });
    });
  }

  call(method: string, body: Record<string, unknown>, bytes?: Uint8Array): Promise<Answer> {
    const call = { method, body: JSON.stringify(body), bytes };
    if (this.#leader === this.#tab) return this.engine.ask({ kind: 'call', ...call });
    const id = this.#next++;
    return new Promise((resolve, reject) => {
      this.#waiting.set(id, { call, resolve, reject });
      if (this.#leader) this.#post({ t: 'call', from: this.#tab, id, call });
    });
  }

  close() {
    this.#closed = true;
    this.#release();
    this.#channel.close();
  }

  async #startWhenFree() {
    for (let tries = 1; ; tries++) {
      try {
        await this.start();
        return;
      } catch (e) {
        const busy = e instanceof Error && /NoModificationAllowed|Access Handle/i.test(e.message);
        if (!busy || tries >= OPEN_TRIES) throw e;
        await new Promise((r) => setTimeout(r, OPEN_WAIT_MS));
      }
    }
  }

  #lead(tab: string) {
    if (this.#leader === tab) return;
    this.#leader = tab;
    const waiting = [...this.#waiting];
    this.#waiting.clear();
    for (const [id, item] of waiting) {
      const { call, resolve, reject } = item;
      if (ONCE_ONLY.has(call.method)) reject(new Error(MOVED));
      else if (tab === this.#tab) this.engine.ask({ kind: 'call', ...call }).then(resolve, reject);
      else {
        this.#waiting.set(id, item);
        this.#post({ t: 'call', from: this.#tab, id, call });
      }
    }
    this.onNewLeader();
  }

  #receive(message: Message) {
    switch (message.t) {
      case 'hello':
        if (this.#leader === this.#tab) this.#post({ t: 'leader', tab: this.#tab });
        break;
      case 'leader':
        this.#lead(message.tab);
        break;
      case 'event':
        this.onEvent(message.event, message.bytes);
        break;
      case 'call': {
        if (this.#leader !== this.#tab) return;
        const { from: to, id, call } = message;
        this.engine.ask({ kind: 'call', ...call }).then(
          (answer) => this.#post({ t: 'reply', to, id, answer }),
          (e: Error) => this.#post({ t: 'reply', to, id, error: e.message }),
        );
        break;
      }
      case 'reply': {
        if (message.to !== this.#tab) return;
        const waiting = this.#waiting.get(message.id);
        this.#waiting.delete(message.id);
        if (message.error !== undefined) waiting?.reject(new Error(message.error));
        else waiting?.resolve(message.answer ?? null);
        break;
      }
    }
  }

  #post(message: Message) {
    if (!this.#closed) this.#channel.postMessage(message);
  }
}

export class OwnCore implements CoreCalls {
  constructor(readonly engine: Engine) {}

  call(method: string, body: Record<string, unknown>, bytes?: Uint8Array): Promise<Answer> {
    return this.engine.ask({ kind: 'call', method, body: JSON.stringify(body), bytes });
  }
}
