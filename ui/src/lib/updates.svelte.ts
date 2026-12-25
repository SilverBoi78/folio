import { getContext, setContext } from 'svelte';
import type { Folio, UpdateInfo } from './backend';
import { message } from './errors';

const AUTO_KEY = 'folio.updates.auto';
const LAST_CHECK_KEY = 'folio.updates.lastCheck';
const CHECK_EVERY_MS = 24 * 60 * 60 * 1000;
const KEY = Symbol('updates');

export type UpdatePhase = 'idle' | 'checking' | 'current' | 'available' | 'downloading' | 'installing' | 'failed';

export class Updates {
  enabled = $state(false);
  auto = $state(readAuto());
  phase = $state<UpdatePhase>('idle');
  found = $state.raw<UpdateInfo | null>(null);
  progress = $state<number | null>(null);
  error = $state<string | null>(null);
  dismissed = $state(false);
  installLabel = $derived(this.found?.download ? 'Download' : 'Restart and update');

  constructor(private readonly folio: Folio) {}

  async start(now = Date.now()) {
    try {
      this.enabled = await this.folio.updatesEnabled();
    } catch {
      this.enabled = false;
    }
    if (this.enabled && this.auto && now - readLastCheck() >= CHECK_EVERY_MS) await this.check(true);
  }

  async check(quiet = false) {
    if (!this.enabled || this.phase === 'checking' || this.phase === 'downloading' || this.phase === 'installing') return;
    this.phase = 'checking';
    this.error = null;
    try {
      this.found = await this.folio.checkForUpdate();
      this.phase = this.found ? 'available' : 'current';
      this.dismissed = false;
      writeLastCheck(Date.now());
    } catch (e) {
      this.phase = quiet ? 'idle' : 'failed';
      this.error = quiet ? null : message(e);
    }
  }

  async install() {
    if (!this.found) return;
    if (this.found.download) return this.#download();
    this.phase = 'downloading';
    this.progress = 0;
    this.error = null;
    try {
      await this.folio.installUpdate((p) => {
        if (p.kind === 'installing') {
          this.phase = 'installing';
          this.progress = null;
        } else {
          this.progress = p.total ? Math.min(1, p.done / p.total) : null;
        }
      });
      this.phase = 'installing';
    } catch (e) {
      this.phase = 'failed';
      this.error = message(e);
    }
  }

  async #download() {
    try {
      await this.folio.installUpdate(() => {});
      this.phase = 'available';
      this.dismissed = true;
    } catch (e) {
      this.phase = 'failed';
      this.error = message(e);
    }
  }

  setAuto(on: boolean) {
    this.auto = on;
    try {
      localStorage.setItem(AUTO_KEY, on ? 'on' : 'off');
    } catch {}
  }
}

export function setUpdates(updates: Updates) {
  setContext(KEY, updates);
}

export function getUpdates(): Updates | undefined {
  return getContext<Updates | undefined>(KEY);
}

function readAuto(): boolean {
  try {
    return localStorage.getItem(AUTO_KEY) !== 'off';
  } catch {
    return true;
  }
}

function readLastCheck(): number {
  try {
    return Number(localStorage.getItem(LAST_CHECK_KEY)) || 0;
  } catch {
    return 0;
  }
}

function writeLastCheck(at: number) {
  try {
    localStorage.setItem(LAST_CHECK_KEY, String(at));
  } catch {}
}
