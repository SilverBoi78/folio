import init, { Core, request } from 'folio-core-wasm';
import wasmUrl from 'folio-core-wasm/wasm?url';
import type { Answer, Ask, FromWorker, ToWorker } from './messages';

const scope = self as unknown as {
  postMessage: (message: FromWorker) => void;
  onmessage: ((e: MessageEvent<ToWorker>) => void) | null;
};
const ready = init({ module_or_path: wasmUrl });
let core: Core | null = null;

async function answer(origin: string, ask: Ask): Promise<Answer> {
  await ready;
  if (ask.kind === 'request') return request(origin, ask.method, ask.body);
  if (ask.kind === 'start') {
    core?.stop();
    core = await Core.start(origin, ask.folder, ask.me, (event, bytes) => scope.postMessage({ event, bytes }));
    return null;
  }
  if (!core) throw new Error('Folio is still starting. Try again in a moment.');
  return core.call(ask.method, ask.body, ask.bytes);
}

scope.onmessage = ({ data: { id, origin, ask } }) => {
  answer(origin, ask).then(
    (result) => scope.postMessage({ id, answer: result }),
    (e: unknown) => scope.postMessage({ id, error: e instanceof Error ? e.message : String(e) }),
  );
};
