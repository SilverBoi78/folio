import { execFileSync, spawn } from 'node:child_process';
import { mkdtempSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = fileURLToPath(new URL('../..', import.meta.url));
execFileSync('cargo', ['build', '--locked', '-p', 'folio-server'], { cwd: root, stdio: 'inherit' });

const env = {
  ...process.env,
  FOLIO_DATA: mkdtempSync(join(tmpdir(), 'folio-web-test-')),
  FOLIO_LISTEN: 'localhost:4180',
  FOLIO_PUBLIC_URL: 'http://localhost:4180',
  FOLIO_OPEN_SIGNUP: 'true',
};
const server = spawn(join(root, 'target/debug/folio-server'), ['serve'], { env, stdio: 'inherit' });
for (const signal of ['SIGINT', 'SIGTERM']) process.on(signal, () => server.kill(signal));
server.on('exit', (code) => process.exit(code ?? 0));
