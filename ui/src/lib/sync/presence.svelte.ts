import { applyAwarenessUpdate, Awareness, encodeAwarenessUpdate, removeAwarenessStates } from 'y-protocols/awareness';
import type * as Y from 'yjs';
import type { Backend, SyncStatus, User } from '../backend';

export interface PresenceUser {
  id: string;
  name: string;
  color: string;
}

export interface Peer {
  clientId: number;
  user: PresenceUser;
  page: string | null;
}

const COLORS = ['#e5484d', '#f76b15', '#d5a20c', '#30a46c', '#12a594', '#0090ff', '#8e4ec6', '#d6409f'];
const DARK_INK = '#16181d';
const DARK_INK_LUM = 0.0096;
const REMOTE = 'remote';
const CONNECTED: SyncStatus['state'][] = ['syncing', 'synced'];

export function colorFor(id: string): string {
  let hash = 0;
  for (const ch of id) hash = (hash * 31 + ch.charCodeAt(0)) >>> 0;
  return COLORS[hash % COLORS.length];
}

export function inkOn(color: string): string {
  const hex = /^#([0-9a-f]{6})$/i.exec(color)?.[1];
  if (!hex) return '#ffffff';
  const [r, g, b] = [0, 2, 4].map((i) => {
    const c = parseInt(hex.slice(i, i + 2), 16) / 255;
    return c <= 0.03928 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4;
  });
  const lum = 0.2126 * r + 0.7152 * g + 0.0722 * b;
  return 1.05 / (lum + 0.05) >= (lum + 0.05) / (DARK_INK_LUM + 0.05) ? '#ffffff' : DARK_INK;
}

export function presenceUser(user: User | null): PresenceUser | null {
  if (!user) return null;
  return { id: user.id, name: user.name.trim() || user.username, color: colorFor(user.id) };
}

export function initials(name: string): string {
  const parts = name.trim().split(/\s+/).filter(Boolean);
  if (!parts.length) return '?';
  return (parts.length === 1 ? parts[0].slice(0, 2) : parts[0][0] + parts[parts.length - 1][0]).toUpperCase();
}

export class Presence {
  readonly awareness: Awareness;
  peers = $state.raw<Peer[]>([]);
  #close: () => void = () => {};
  #closed = false;
  #connected: boolean;

  private constructor(
    readonly backend: Backend,
    readonly docId: string,
    doc: Y.Doc,
    readonly user: PresenceUser,
    status: SyncStatus | null,
  ) {
    this.#connected = !!status && CONNECTED.includes(status.state);
    this.awareness = new Awareness(doc);
    this.awareness.on('update', ({ added, updated, removed }: Changes, origin: unknown) => {
      if (origin === REMOTE || this.#closed || !this.#connected) return;
      const mine = [...added, ...updated, ...removed].filter((id) => id === this.awareness.clientID);
      if (mine.length) this.#send(mine);
    });
    this.awareness.on('change', () => this.#refresh());
    this.awareness.setLocalState({ user });
  }

  static async open(backend: Backend, docId: string, doc: Y.Doc, user: PresenceUser, status: SyncStatus | null): Promise<Presence> {
    const presence = new Presence(backend, docId, doc, user, status);
    presence.#close = await backend.openPresence(docId, (update) => presence.#receive(update));
    if (presence.#closed) presence.#close();
    return presence;
  }

  set(field: string, value: unknown) {
    if (!this.#closed) this.awareness.setLocalStateField(field, value);
  }

  onStatus(status: SyncStatus | null) {
    const connected = !!status && CONNECTED.includes(status.state);
    if (connected === this.#connected) return;
    this.#connected = connected;
    if (connected) {
      this.#send([this.awareness.clientID]);
    } else {
      const remote = [...this.awareness.getStates().keys()].filter((id) => id !== this.awareness.clientID);
      if (remote.length) removeAwarenessStates(this.awareness, remote, REMOTE);
    }
  }

  close() {
    if (this.#closed) return;
    removeAwarenessStates(this.awareness, [this.awareness.clientID], 'local');
    this.#closed = true;
    this.#close();
    this.awareness.destroy();
  }

  #send(clients: number[]) {
    this.backend.sendPresence(this.docId, encodeAwarenessUpdate(this.awareness, clients)).catch(() => {});
  }

  #receive(update: Uint8Array) {
    if (this.#closed) return;
    try {
      applyAwarenessUpdate(this.awareness, update, REMOTE);
    } catch (e) {
      console.warn('Folio: ignored a presence update', e);
    }
  }

  #refresh() {
    const peers: Peer[] = [];
    for (const [clientId, state] of this.awareness.getStates()) {
      if (clientId === this.awareness.clientID) continue;
      const user = (state as { user?: Partial<PresenceUser> }).user;
      if (!user || typeof user.name !== 'string' || typeof user.id !== 'string') continue;
      const page = (state as { page?: unknown }).page;
      peers.push({
        clientId,
        user: { id: user.id, name: user.name, color: typeof user.color === 'string' ? user.color : colorFor(user.id) },
        page: typeof page === 'string' ? page : null,
      });
    }
    peers.sort((a, b) => a.user.name.localeCompare(b.user.name) || a.clientId - b.clientId);
    this.peers = peers;
  }
}

interface Changes {
  added: number[];
  updated: number[];
  removed: number[];
}

export function distinctUsers(peers: Peer[]): Peer[] {
  const seen = new Set<string>();
  return peers.filter((p) => !seen.has(p.user.id) && seen.add(p.user.id));
}
