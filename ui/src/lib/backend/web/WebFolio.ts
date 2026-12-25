import type {
  AcceptAs,
  Accepted,
  AccountInfo,
  AppInfo,
  Arrival,
  Backend,
  CreatedInvite,
  CreatedLink,
  Device,
  Folio,
  InviteDetails,
  LinkKind,
  Member,
  NewAccount,
  Person,
  Role,
  ServerCheck,
  SyncStatus,
  TransferCheck,
  TransferResult,
  TransferSelection,
  TransferTarget,
  UpdateInfo,
  User,
  WebSession,
  WorkspaceInfo,
} from '../Backend';
import { useBrowserShortcuts } from '../../shortcuts';
import { Engine } from './engine';
import type { Answer } from './messages';
import { OwnCore, SharedCore, type CoreCalls } from './shared';
import { WebBackend } from './WebBackend';

interface Me {
  user: User;
  admin: boolean;
  workspaces: { id: string; name: string; role: Role }[];
}

interface Remembered {
  keep: boolean;
  me: Me | null;
}

interface Session {
  token: string;
  user: User;
}

type CoreEvent = {
  type: string;
  workspace?: string;
  doc?: string;
  subscriber?: string;
  status?: SyncStatus;
  message?: string;
  me?: Me;
  id?: string;
};

const REMEMBERED = 'folio.web';
const KEPT_KEYS = ['folio.appearance'];
const LINK = /\/invite\/([A-Za-z0-9]+)/;
const CANNOT_KEEP = 'This browser can’t keep your notes here, so Folio needs a connection. Everything is saved on the server.';
const CONNECTING: SyncStatus = { state: 'connecting', message: null, retryInMs: null };

export class WebFolio implements Folio {
  readonly kind = 'web';
  readonly can = { privateNotes: false, manyServers: false, mirror: false, backButton: true, scan: false, share: false };
  readonly origin = location.origin;
  readonly images = new Map<string, string>();
  readonly session: WebSession;
  #engine = new Engine(this.origin);
  #core: CoreCalls | null = null;
  #shared: SharedCore | null = null;
  #me: Me | null = null;
  #keep = false;
  #status: SyncStatus = CONNECTING;
  #statuses = new Map<string, SyncStatus>();
  #spaces = new Map<string, WebBackend>();
  #edited = new Set<string>();
  #made: string | null = null;
  #couldNotKeep = false;
  #workspaceListeners = new Set<() => void>();
  #accountListeners = new Set<() => void>();
  #endedListeners = new Set<() => void>();
  #link: string | null = LINK.exec(location.pathname)?.[0] ?? null;

  constructor() {
    useBrowserShortcuts();
    this.session = {
      resume: () => this.#resume(),
      signIn: (username, password, keep, invite) =>
        this.#begin(keep, async () => {
          const session = await this.#request<Session>('login', { username, password, device: deviceName() });
          if (invite) await this.#accept(invite, { accountId: session.user.id });
          return session;
        }),
      signUp: (account, keep) => this.#begin(keep, () => this.#request<Session>('signup', { ...account, device: deviceName() })),
      openLink: (link) => this.inviteDetails(link),
      useLink: (link, as, keep) =>
        this.#begin(keep, async () => {
          const accepted = await this.#accept(link, as);
          return accepted.session;
        }),
      link: () => this.#link,
      server: () => this.checkServer(),
      isNew: (id) => id === this.#made,
      notice: () => (this.#couldNotKeep ? CANNOT_KEEP : null),
      onEnded: (listener) => {
        this.#endedListeners.add(listener);
        return () => this.#endedListeners.delete(listener);
      },
    };
    window.addEventListener('beforeunload', (e) => {
      if (!this.#keep && this.#edited.size) e.preventDefault();
    });
    window.addEventListener('pagehide', () => {
      if (this.#shared) for (const space of this.#spaces.values()) space.leave();
    });
    window.addEventListener('online', () => void this.reconnect());
  }

  call(method: string, body: Record<string, unknown>, bytes?: Uint8Array): Promise<Answer> {
    if (!this.#core) return Promise.reject(new Error('Sign in first.'));
    return this.#core.call(method, body, bytes);
  }

  edited(workspaceId: string) {
    this.#edited.add(workspaceId);
  }

  async appInfo(): Promise<AppInfo> {
    return { version: __APP_VERSION__, protocolVersion: 1, dataDir: this.#keep ? 'In this browser' : 'Only on the server' };
  }

  async startupProblem(): Promise<string | null> {
    return null;
  }

  async startupNotices(): Promise<string[]> {
    return [];
  }

  async updatesEnabled(): Promise<boolean> {
    return false;
  }

  async checkForUpdate(): Promise<UpdateInfo | null> {
    return null;
  }

  async installUpdate(): Promise<void> {}

  async localWorkspaceId(): Promise<string> {
    if (!this.#me?.workspaces.length) await this.#firstWorkspace();
    return this.#me!.workspaces[0].id;
  }

  async workspaces(): Promise<WorkspaceInfo[]> {
    const me = this.#me;
    if (!me) return [];
    return me.workspaces.map((w) => ({
      ...w,
      kind: 'shared',
      accountId: me.user.id,
      server: this.origin,
      user: me.user,
      status: this.#statuses.get(w.id) ?? this.#status,
    }));
  }

  onWorkspacesChanged(listener: () => void): () => void {
    this.#workspaceListeners.add(listener);
    return () => this.#workspaceListeners.delete(listener);
  }

  open(workspaceId: string): Backend {
    let space = this.#spaces.get(workspaceId);
    if (!space) this.#spaces.set(workspaceId, (space = new WebBackend(workspaceId, this)));
    return space;
  }

  async accounts(): Promise<AccountInfo[]> {
    if (!this.#me) return [];
    const { user, admin } = this.#me;
    return [{ id: user.id, server: this.origin, serverName: location.host, user, admin, status: this.#status, remembered: true }];
  }

  onAccountsChanged(listener: () => void): () => void {
    this.#accountListeners.add(listener);
    return () => this.#accountListeners.delete(listener);
  }

  async checkServer(): Promise<ServerCheck> {
    const info = await this.#request<{ name: string; open_signup: boolean }>('server');
    return { server: this.origin, name: location.host, openSignup: info.open_signup };
  }

  signIn(): Promise<AccountInfo> {
    return Promise.reject(new Error('You are already signed in here.'));
  }

  signUp(): Promise<AccountInfo> {
    return this.signIn();
  }

  async signOut(): Promise<void> {
    await this.#request('logout').catch(() => {});
    await this.#forget();
    location.assign('/');
  }

  async reconnect(): Promise<void> {
    if (this.#core) await this.call('reconnect', {});
  }

  async inviteDetails(link: string): Promise<InviteDetails> {
    const code = this.#codeIn(link);
    const info = await this.#request<{
      kind: LinkKind;
      user: User | null;
      workspace: { id: string; name: string } | null;
      role: Role | null;
      invited_by: string | null;
      expires_at: number;
    }>('inviteInfo', { code });
    return {
      kind: info.kind,
      user: info.user,
      server: this.origin,
      serverName: location.host,
      workspace: info.workspace,
      role: info.role,
      invitedBy: info.invited_by,
      expiresAt: info.expires_at,
      accountId: this.#me?.user.id ?? null,
      alreadyMember: !!this.#me?.workspaces.some((w) => w.id === info.workspace?.id),
    };
  }

  async acceptInvite(link: string, as: AcceptAs): Promise<Accepted> {
    const accepted = await this.#accept(link, as);
    if (accepted.session) {
      location.assign('/');
      return { accountId: accepted.session.user.id, workspaceId: null };
    }
    await this.#refresh();
    return { accountId: this.#me!.user.id, workspaceId: accepted.workspace?.id ?? null };
  }

  async createWorkspace(_accountId: string, name: string): Promise<string> {
    const { id } = await this.#request<{ id: string }>('createWorkspace', { name });
    await this.#refresh(id);
    return id;
  }

  async renameWorkspace(workspaceId: string, name: string): Promise<void> {
    await this.#request('renameWorkspace', { workspaceId, name });
    await this.#refresh();
  }

  async leaveWorkspace(workspaceId: string): Promise<void> {
    await this.#request('removeMember', { workspaceId, userId: this.#me!.user.id });
    await this.#refresh();
  }

  async members(workspaceId: string): Promise<Member[]> {
    const list = await this.#request<{ user: User; role: Role; joined_at: number }[]>('members', { workspaceId });
    return list.map((m) => ({ user: m.user, role: m.role, joinedAt: m.joined_at }));
  }

  setMemberRole(workspaceId: string, userId: string, role: Role): Promise<void> {
    return this.#request('setMemberRole', { workspaceId, userId, role });
  }

  removeMember(workspaceId: string, userId: string): Promise<void> {
    return this.#request('removeMember', { workspaceId, userId });
  }

  async createInvite(workspaceId: string, role: Role): Promise<CreatedInvite> {
    const invite = await this.#request<{ url: string; role: Role | null; expires_at: number }>('createInvite', { workspaceId, role });
    return { url: invite.url, role: invite.role, expiresAt: invite.expires_at };
  }

  async takeOpenedLink(): Promise<string | null> {
    const link = this.#link;
    this.#link = null;
    if (link) history.replaceState(null, '', '/');
    return link ? this.origin + link : null;
  }

  onLinkOpened(): () => void {
    return () => {};
  }

  async takeArrival(): Promise<Arrival | null> {
    return null;
  }

  async showKeyboard(): Promise<void> {}

  onArrival(): () => void {
    return () => {};
  }

  async checkTransfer(workspaceId: string, selection: TransferSelection): Promise<TransferCheck> {
    return this.#json('checkTransfer', { workspace: workspaceId, ...selection });
  }

  async transferPages(workspaceId: string, selection: TransferSelection, target: TransferTarget): Promise<TransferResult> {
    this.edited(target.workspaceId);
    const { workspaceId: to, parent, wrapIn, remove } = target;
    return this.#json('transferPages', { workspace: workspaceId, ...selection, target: to, parent, wrapIn, remove });
  }

  async devices(): Promise<Device[]> {
    const list =
      await this.#request<{ id: string; name: string | null; created_at: number; last_seen_at: number; current: boolean }[]>('devices');
    return list.map((d) => ({ id: d.id, name: d.name, createdAt: d.created_at, lastSeenAt: d.last_seen_at, current: d.current }));
  }

  signOutDevice(_accountId: string, deviceId: string): Promise<void> {
    return this.#request('signOutDevice', { deviceId });
  }

  createDeviceLink(): Promise<CreatedLink> {
    return this.#newLink('createDeviceLink');
  }

  changePassword(_accountId: string, current: string, password: string): Promise<void> {
    return this.#request('changePassword', { current, password });
  }

  async deleteAccount(_accountId: string, password: string): Promise<void> {
    await this.#request('deleteAccount', { password });
    await this.#forget();
    location.assign('/');
  }

  async people(): Promise<Person[]> {
    const list = await this.#request<{ user: User; admin: boolean; created_at: number; last_seen_at: number | null }[]>('people');
    return list.map((p) => ({ user: p.user, admin: p.admin, createdAt: p.created_at, lastSeenAt: p.last_seen_at }));
  }

  invitePerson(): Promise<CreatedLink> {
    return this.#newLink('invitePerson');
  }

  createResetLink(_accountId: string, userId: string): Promise<CreatedLink> {
    return this.#newLink('createResetLink', { userId });
  }

  setAdmin(_accountId: string, userId: string, admin: boolean): Promise<void> {
    return this.#request('setAdmin', { userId, admin });
  }

  removePerson(_accountId: string, userId: string): Promise<void> {
    return this.#request('removePerson', { userId });
  }

  async setWindowTheme(): Promise<void> {}

  async #resume(): Promise<boolean> {
    const remembered = readRemembered();
    let me: Me | null;
    try {
      me = await this.#request<Me | null>('me');
    } catch (e) {
      if (!remembered?.keep || !remembered.me) throw e;
      me = remembered.me;
    }
    if (!me) {
      if (remembered) await this.#forget();
      return false;
    }
    const sameUser = !remembered?.me || remembered.me.user.id === me.user.id;
    if (!sameUser) await this.#forget();
    await this.#start(me, sameUser && !!remembered?.keep);
    return true;
  }

  async #begin(keep: boolean, signIn: () => Promise<Session | null>): Promise<void> {
    const previous = readRemembered();
    const session = await signIn();
    if (previous?.me && previous.me.user.id !== session?.user.id) await this.#forget();
    const me = await this.#request<Me | null>('me');
    if (!me) throw new Error('The browser didn’t keep the sign-in. Allow cookies for this site and try again.');
    this.#link = null;
    if (location.pathname !== '/') history.replaceState(null, '', '/');
    await this.#start(me, keep);
  }

  async #start(me: Me, wantsToKeep: boolean) {
    this.#me = me;
    this.#keep = wantsToKeep && (await canKeep());
    this.#couldNotKeep = wantsToKeep && !this.#keep;
    writeRemembered({ keep: this.#keep, me: this.#keep ? me : null });
    const known = JSON.stringify(me);
    if (this.#keep) {
      const folder = folderOf(me.user.id);
      const shared = new SharedCore(this.#engine, folder, async () => {
        await this.#engine.ask({ kind: 'start', folder, me: JSON.stringify(this.#me) });
      });
      shared.onEvent = (event, bytes) => this.#receive(event, bytes);
      shared.onNewLeader = () => void this.#afterNewLeader();
      this.#shared = shared;
      this.#core = shared;
      await shared.open();
      void navigator.storage?.persist?.().catch(() => false);
      void navigator.serviceWorker?.register('/sw.js').catch((e) => console.warn('folio: no offline start', e));
      await this.#readStatuses();
    } else {
      this.#engine.onEvent = (event, bytes) => this.#receive(event, bytes);
      this.#core = new OwnCore(this.#engine);
      await this.#engine.ask({ kind: 'start', me: known });
    }
  }

  async #afterNewLeader() {
    await Promise.all([...this.#spaces.values()].map((space) => space.reopen()));
    await this.#readStatuses();
  }

  async #readStatuses() {
    const list = await this.#json<{ id: string; status: SyncStatus | null }[]>('workspaces', {});
    for (const { id, status } of list) if (status) this.#setStatus(id, status);
  }

  #setStatus(id: string, status: SyncStatus) {
    this.#statuses.set(id, status);
    if (status.state === 'synced') this.#edited.delete(id);
    this.#spaces.get(id)?.receive({ type: 'status', status });
  }

  #receive(text: string, bytes?: Uint8Array) {
    const event = JSON.parse(text) as CoreEvent;
    switch (event.type) {
      case 'account':
        this.#status = event.status ?? CONNECTING;
        this.#accountListeners.forEach((f) => f());
        if (this.#status.state === 'signed-out') this.#endedListeners.forEach((f) => f());
        break;
      case 'me':
        if (event.me) this.#learn(event.me);
        break;
      case 'status':
        if (event.workspace && event.status) this.#setStatus(event.workspace, event.status);
        break;
      case 'image':
        if (event.id) for (const space of this.#spaces.values()) space.imageReady(event.id);
        break;
      default:
        if (event.workspace) this.#spaces.get(event.workspace)?.receive(event, bytes);
    }
  }

  #learn(me: Me) {
    const changed = JSON.stringify(me) !== JSON.stringify(this.#me);
    this.#me = me;
    if (!changed) return;
    if (this.#keep) writeRemembered({ keep: true, me });
    this.#workspaceListeners.forEach((f) => f());
    this.#accountListeners.forEach((f) => f());
  }

  async #refresh(waitFor?: string) {
    const me = await this.#request<Me | null>('me');
    if (!me) return;
    await this.call('refresh', {});
    for (let tries = 0; waitFor && tries < 100; tries++) {
      const list = await this.#json<{ id: string }[]>('workspaces', {});
      if (list.some((w) => w.id === waitFor)) break;
      await new Promise((r) => setTimeout(r, 50));
    }
    this.#learn(me);
  }

  async #firstWorkspace() {
    const { id, name } = this.#me!.user;
    this.#made = await this.createWorkspace(id, `${name}’s notes`);
  }

  async #accept(link: string, as: AcceptAs) {
    const account = 'account' in as ? { ...as.account, device: deviceName() } : undefined;
    return this.#request<{ session: Session | null; workspace: { id: string } | null }>('acceptInvite', {
      code: this.#codeIn(link),
      account,
      newPassword: 'password' in as ? as.password : undefined,
      device: deviceName(),
    });
  }

  #codeIn(link: string): string {
    const code = LINK.exec(link)?.[1];
    if (!code) throw new Error("That doesn't look like a Folio link. It ends with /invite/ and a code.");
    if (/^https?:/.test(link.trim()) && new URL(link.trim()).origin !== this.origin) {
      throw new Error(`That link is for ${new URL(link.trim()).host}. Open it there, or use the Folio app for several servers.`);
    }
    return code;
  }

  async #newLink(method: string, body: Record<string, unknown> = {}): Promise<CreatedLink> {
    const link = await this.#request<{ url: string; expires_at: number }>(method, body);
    return { url: link.url, expiresAt: link.expires_at };
  }

  async #request<T>(method: string, body: Record<string, unknown> = {}): Promise<T> {
    return this.#engine.request<T>(method, body);
  }

  async #json<T>(method: string, body: Record<string, unknown>): Promise<T> {
    return JSON.parse((await this.call(method, body)) as string) as T;
  }

  async #forget() {
    const remembered = readRemembered();
    this.#edited.clear();
    this.#shared?.close();
    this.#shared = null;
    this.#core = null;
    this.#engine.close();
    for (const url of this.images.values()) URL.revokeObjectURL(url);
    this.images.clear();
    for (const store of [localStorage, sessionStorage]) {
      for (const key of Object.keys(store)) if (key.startsWith('folio.') && !KEPT_KEYS.includes(key)) store.removeItem(key);
    }
    const user = remembered?.me?.user.id ?? this.#me?.user.id;
    this.#me = null;
    if (user) await removeFolder(folderOf(user));
    for (const worker of (await navigator.serviceWorker?.getRegistrations().catch(() => [])) ?? []) await worker.unregister();
    if ('caches' in window) for (const name of await caches.keys()) await caches.delete(name);
  }
}

function folderOf(user: string): string {
  return `folio-${user}`;
}

async function canKeep(): Promise<boolean> {
  if (!window.isSecureContext || !navigator.locks || !navigator.storage?.getDirectory) return false;
  return navigator.storage.getDirectory().then(
    () => true,
    () => false,
  );
}

async function removeFolder(name: string) {
  const root = await navigator.storage?.getDirectory?.().catch(() => null);
  for (let tries = 0; root && tries < 20; tries++) {
    try {
      await root.removeEntry(name, { recursive: true });
      return;
    } catch (e) {
      if (e instanceof DOMException && e.name === 'NotFoundError') return;
      await new Promise((r) => setTimeout(r, 100));
    }
  }
}

function readRemembered(): Remembered | null {
  try {
    return JSON.parse(localStorage.getItem(REMEMBERED) ?? 'null') as Remembered | null;
  } catch {
    return null;
  }
}

function writeRemembered(value: Remembered) {
  try {
    localStorage.setItem(REMEMBERED, JSON.stringify(value));
  } catch {}
}

function deviceName(): string {
  const agent = navigator.userAgent;
  const browser = /Edg\//.test(agent)
    ? 'Edge'
    : /Firefox\//.test(agent)
      ? 'Firefox'
      : /Chrome\//.test(agent)
        ? 'Chrome'
        : /Safari\//.test(agent)
          ? 'Safari'
          : 'A browser';
  const system = [
    ['Android', /Android/],
    ['iPhone', /iPhone/],
    ['iPad', /iPad/],
    ['Windows', /Windows/],
    ['Mac', /Mac OS X/],
    ['Linux', /Linux/],
  ].find(([, pattern]) => (pattern as RegExp).test(agent));
  return system ? `${browser} on ${system[0] as string}` : browser;
}
