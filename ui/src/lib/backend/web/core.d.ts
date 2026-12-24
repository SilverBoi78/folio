declare module 'folio-core-wasm' {
  export default function init(options?: { module_or_path: string | URL }): Promise<unknown>;
  export function request(origin: string, method: string, body: string): Promise<string | null>;
  export class Core {
    static start(
      origin: string,
      folder: string | undefined,
      me: string | undefined,
      onEvent: (event: string, bytes?: Uint8Array) => void,
    ): Promise<Core>;
    call(method: string, body: string, bytes?: Uint8Array): Answer;
    stop(): void;
  }
}

type Answer = string | Uint8Array | [string, Uint8Array] | null;

declare module 'folio-core-wasm/wasm?url' {
  const url: string;
  export default url;
}

declare const __APP_VERSION__: string;
