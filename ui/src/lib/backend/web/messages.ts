export type Answer = string | Uint8Array | [string, Uint8Array] | null;

export type Ask =
  | { kind: 'request'; method: string; body: string }
  | { kind: 'start'; folder?: string; me?: string }
  | { kind: 'call'; method: string; body: string; bytes?: Uint8Array };

export type ToWorker = { id: number; origin: string; ask: Ask };

export type FromWorker =
  | { id: number; answer: Answer }
  | { id: number; error: string }
  | { event: string; bytes?: Uint8Array };
