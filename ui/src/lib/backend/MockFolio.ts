import type {
  AcceptAs,
  Accepted,
  AccountInfo,
  Arrival,
  Backend,
  CreatedInvite,
  CreatedLink,
  Device,
  Folio,
  InviteDetails,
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
  UpdateProgress,
  WorkspaceInfo,
} from './Backend';
import { MockBackend, type MockPeer, type MockSeed } from './MockBackend';
import { isPinned } from '../sync/address';
import { checkTransfer, transferPages } from './mockTransfer';

const SERVER_NAME = 'Folio server';
const SYNCED: SyncStatus = { state: 'synced', message: null, retryInMs: null };
const WEEK_MS = 7 * 24 * 60 * 60 * 1000;

const TOUCH = globalThis.matchMedia?.('(pointer: coarse)').matches ?? false;

export class MockFolio implements Folio {
  readonly kind = 'mock';
  readonly can = { privateNotes: true, manyServers: true, mirror: true, backButton: true, scan: TOUCH, share: TOUCH };
  readonly local: MockBackend;
  #spaces = new Map<string, MockBackend>();
  #accounts: AccountInfo[] = [];
  #members = new Map<string, Member[]>();
  #serverWorkspaces: { name: string; role: Role }[] = [{ name: 'Team notes', role: 'owner' }];
  #workspaceListeners = new Set<() => void>();
  #accountListeners = new Set<() => void>();
  #linkListeners = new Set<() => void>();
  #openedLink: string | null = null;
  #arrivalListeners = new Set<() => void>();
  #arrival: Arrival | null = null;
  #devices: Device[] = [];
  #people: Person[] = [];

  #problem: string | null;
  #notices: string[];
  #update: UpdateInfo | null;
  readonly installed: string[] = [];

  constructor({
    blank = false,
    seed = null,
    problem = null,
    notices = [],
    update = null,
  }: { blank?: boolean; seed?: MockSeed | null; problem?: string | null; notices?: string[]; update?: string | null } = {}) {
    this.local = new MockBackend({ blank, seed });
    this.#problem = problem;
    this.#notices = notices;
    this.#update = update ? { version: update, current: '1.0.0', notes: 'Faster search and a few fixes.' } : null;
    this.#spaces.set(this.local.workspaceId, this.local);
  }

  async startupProblem(): Promise<string | null> {
    return this.#problem;
  }

  async startupNotices(): Promise<string[]> {
    const notices = this.#notices;
    this.#notices = [];
    return notices;
  }

  async updatesEnabled(): Promise<boolean> {
    return true;
  }

  async checkForUpdate(): Promise<UpdateInfo | null> {
    await new Promise((r) => setTimeout(r, 50));
    return this.#update;
  }

  async installUpdate(onProgress: (progress: UpdateProgress) => void): Promise<void> {
    if (!this.#update) throw new Error('check for updates first');
    for (const done of [0, 40, 80, 100]) {
      onProgress({ kind: 'downloading', done, total: 100 });
      await new Promise((r) => setTimeout(r, 30));
    }
    onProgress({ kind: 'installing' });
    this.installed.push(this.#update.version);
  }

  async localWorkspaceId(): Promise<string> {
    return this.local.workspaceId;
  }

  async workspaces(): Promise<WorkspaceInfo[]> {
    return [...this.#spaces.values()].map((b) => b.info);
  }

  onWorkspacesChanged(listener: () => void): () => void {
    this.#workspaceListeners.add(listener);
    return () => this.#workspaceListeners.delete(listener);
  }

  open(workspaceId: string): Backend {
    const backend = this.#spaces.get(workspaceId);
    if (!backend) throw new Error(`that workspace isn't on this device (${workspaceId})`);
    return backend;
  }

  backend(workspaceId: string): MockBackend | undefined {
    return this.#spaces.get(workspaceId);
  }

  async accounts(): Promise<AccountInfo[]> {
    return this.#accounts.map((a) => ({ ...a }));
  }

  onAccountsChanged(listener: () => void): () => void {
    this.#accountListeners.add(listener);
    return () => this.#accountListeners.delete(listener);
  }

  async checkServer(address: string): Promise<ServerCheck> {
    if (!address.trim()) throw new Error('Type the address of your Folio server.');
    if (/nowhere/i.test(address)) throw new Error("Couldn't reach the server. Check the address and your connection.");
    if (/^(https?:\/\/)?(192\.168|10)\./.test(address.trim()) && !isPinned(normalize(address))) throw new Error(OWN_CERTIFICATE);
    return { server: normalize(address), name: SERVER_NAME, openSignup: true };
  }

  async signIn(address: string, username: string, password: string): Promise<AccountInfo> {
    const { server } = await this.checkServer(address);
    if (password === 'wrong') throw new Error('Wrong username or password.');
    const account = this.#addAccount(server, username);
    for (const ws of this.#serverWorkspaces) this.#addShared(account, ws.name, ws.role);
    this.#changed();
    return { ...account };
  }

  async signUp(address: string, account: NewAccount): Promise<AccountInfo> {
    const { server } = await this.checkServer(address);
    const added = this.#addAccount(server, account.username, account.name);
    this.#changed();
    return { ...added };
  }

  async signOut(accountId: string): Promise<void> {
    this.#accounts = this.#accounts.filter((a) => a.id !== accountId);
    for (const [id, backend] of this.#spaces) {
      if (backend.info.accountId === accountId) this.#spaces.delete(id);
    }
    this.#changed();
  }

  async reconnect(): Promise<void> {}

  async inviteDetails(link: string): Promise<InviteDetails> {
    const [withoutPin, pin] = link.trim().split('#');
    const match = /^(.*)\/invite\/([A-Za-z0-9]+)\s*$/.exec(withoutPin);
    if (!match) throw new Error("That doesn't look like a Folio link. It ends with /invite/ and a code.");
    const server = normalize(pin ? `${match[1]}#${pin}` : match[1]);
    const code = match[2];
    if (code.startsWith('device') || code.startsWith('reset')) {
      return {
        kind: code.startsWith('device') ? 'device' : 'reset',
        user: { id: 'u-ann', username: 'ann', name: 'Ann' },
        server,
        serverName: SERVER_NAME,
        workspace: null,
        role: null,
        invitedBy: null,
        expiresAt: Date.now() + WEEK_MS,
        accountId: null,
        alreadyMember: false,
      };
    }
    const workspaceId = `invite-${code}`;
    return {
      kind: 'join',
      user: null,
      server,
      serverName: SERVER_NAME,
      workspace: { id: workspaceId, name: 'Book club' },
      role: code.startsWith('view') ? 'viewer' : 'editor',
      invitedBy: 'Bea',
      expiresAt: Date.now() + WEEK_MS,
      accountId: this.#accounts.find((a) => a.server === server)?.id ?? null,
      alreadyMember: this.#spaces.has(workspaceId),
    };
  }

  async acceptInvite(link: string, as: AcceptAs): Promise<Accepted> {
    const details = await this.inviteDetails(link);
    if (details.user) {
      if ('password' in as && as.password.length < 8) throw new Error('Passwords need at least 8 characters.');
      return { accountId: (await this.signIn(details.server, details.user.username, 'by link')).id, workspaceId: null };
    }
    const account =
      'accountId' in as
        ? this.#accounts.find((a) => a.id === as.accountId)
        : 'account' in as
          ? this.#addAccount(details.server, as.account.username, as.account.name)
          : undefined;
    if (!account) throw new Error('that account is no longer signed in');
    const id = details.workspace!.id;
    if (!this.#spaces.has(id)) {
      this.#addShared(account, details.workspace!.name, details.role ?? 'editor', id);
      await this.#spaces.get(id)!.seedPage('Reading list', 'Dune, then Piranesi.');
    }
    this.#changed();
    return { accountId: account.id, workspaceId: id };
  }

  async createWorkspace(accountId: string, name: string): Promise<string> {
    const account = this.#accounts.find((a) => a.id === accountId);
    if (!account) throw new Error('that account is no longer signed in');
    const id = this.#addShared(account, name.trim() || 'Untitled workspace', 'owner');
    this.#changed();
    return id;
  }

  async renameWorkspace(workspaceId: string, name: string): Promise<void> {
    this.#spaces.get(workspaceId)?.update({ name: name.trim() });
    this.#changed();
  }

  async leaveWorkspace(workspaceId: string): Promise<void> {
    this.#spaces.delete(workspaceId);
    this.#changed();
  }

  async members(workspaceId: string): Promise<Member[]> {
    return (this.#members.get(workspaceId) ?? []).map((m) => ({ ...m }));
  }

  async setMemberRole(workspaceId: string, userId: string, role: Role): Promise<void> {
    const list = this.#members.get(workspaceId) ?? [];
    if (role !== 'owner' && list.filter((m) => m.role === 'owner' && m.user.id !== userId).length === 0) {
      throw new Error('A workspace needs at least one owner.');
    }
    this.#members.set(
      workspaceId,
      list.map((m) => (m.user.id === userId ? { ...m, role } : m)),
    );
  }

  async removeMember(workspaceId: string, userId: string): Promise<void> {
    this.#members.set(
      workspaceId,
      (this.#members.get(workspaceId) ?? []).filter((m) => m.user.id !== userId),
    );
  }

  async createInvite(workspaceId: string, role: Role): Promise<CreatedInvite> {
    const server = this.#spaces.get(workspaceId)?.info.server ?? 'https://notes.example.com';
    const code = `${role === 'viewer' ? 'view' : 'edit'}${Math.random().toString(16).slice(2, 10)}`;
    return { url: `${server}/invite/${code}`, role, expiresAt: Date.now() + WEEK_MS };
  }

  async takeArrival(): Promise<Arrival | null> {
    const arrival = this.#arrival;
    this.#arrival = null;
    return arrival;
  }

  async showKeyboard(): Promise<void> {}

  onArrival(listener: () => void): () => void {
    this.#arrivalListeners.add(listener);
    return () => this.#arrivalListeners.delete(listener);
  }

  arrive(arrival: Arrival) {
    this.#arrival = arrival;
    for (const listener of this.#arrivalListeners) listener();
  }

  async takeOpenedLink(): Promise<string | null> {
    const link = this.#openedLink;
    this.#openedLink = null;
    return link;
  }

  onLinkOpened(listener: () => void): () => void {
    this.#linkListeners.add(listener);
    return () => this.#linkListeners.delete(listener);
  }

  openLink(link: string) {
    this.#openedLink = link;
    for (const listener of this.#linkListeners) listener();
  }

  checkTransfer(workspaceId: string, selection: TransferSelection): Promise<TransferCheck> {
    return checkTransfer(this.#space(workspaceId), selection);
  }

  async transferPages(workspaceId: string, selection: TransferSelection, target: TransferTarget): Promise<TransferResult> {
    return transferPages(this.#space(workspaceId), this.#space(target.workspaceId), selection, target);
  }

  async devices(): Promise<Device[]> {
    return this.#devices.map((d) => ({ ...d }));
  }

  async signOutDevice(_accountId: string, deviceId: string): Promise<void> {
    this.#devices = this.#devices.filter((d) => d.id !== deviceId);
  }

  async createDeviceLink(accountId: string): Promise<CreatedLink> {
    return this.#link(accountId, 'device', 10 * 60_000);
  }

  async changePassword(_accountId: string, current: string, password: string): Promise<void> {
    if (current === 'wrong') throw new Error("That isn't your current password.");
    if (password.length < 8) throw new Error('Passwords need at least 8 characters.');
    this.#devices = this.#devices.filter((d) => d.current);
  }

  async deleteAccount(accountId: string, password: string): Promise<void> {
    if (password === 'wrong') throw new Error("That isn't your current password.");
    await this.signOut(accountId);
  }

  async people(): Promise<Person[]> {
    return this.#people.map((p) => ({ ...p }));
  }

  async invitePerson(accountId: string): Promise<CreatedLink> {
    return this.#link(accountId, 'join', WEEK_MS);
  }

  async createResetLink(accountId: string): Promise<CreatedLink> {
    return this.#link(accountId, 'reset', WEEK_MS / 7);
  }

  async setAdmin(_accountId: string, userId: string, admin: boolean): Promise<void> {
    if (!admin && !this.#people.some((p) => p.admin && p.user.id !== userId)) {
      throw new Error('Someone has to be able to run this server. Let another person manage it first.');
    }
    this.#people = this.#people.map((p) => (p.user.id === userId ? { ...p, admin } : p));
  }

  async removePerson(_accountId: string, userId: string): Promise<void> {
    this.#people = this.#people.filter((p) => p.user.id !== userId);
  }

  #link(accountId: string, kind: string, lifetime: number): CreatedLink {
    const server = this.#accounts.find((a) => a.id === accountId)?.server ?? 'https://notes.example.com';
    return { url: `${server}/invite/${kind}${Math.random().toString(16).slice(2, 10)}`, expiresAt: Date.now() + lifetime };
  }

  #space(id: string): MockBackend {
    const backend = this.#spaces.get(id);
    if (!backend) throw new Error("that workspace isn't on this device anymore");
    return backend;
  }

  async setWindowTheme(): Promise<void> {}

  async peer(workspaceId: string, peer: MockPeer): Promise<number> {
    const backend = this.#spaces.get(workspaceId);
    if (!backend) throw new Error('no such workspace');
    return backend.addPeer(peer);
  }

  changeRole(workspaceId: string, role: Role) {
    this.#spaces.get(workspaceId)?.update({ role });
    this.#changed();
  }

  setStatus(workspaceId: string, status: Partial<SyncStatus> & Pick<SyncStatus, 'state'>) {
    this.#spaces.get(workspaceId)?.setStatus({ message: null, retryInMs: null, ...status });
  }

  seedDatabase(title: string, count: number): Promise<string> {
    return this.local.seedDatabase(title, count);
  }

  #addAccount(server: string, username: string, name?: string): AccountInfo {
    const handle = username.trim().toLowerCase();
    const existing = this.#accounts.find((a) => a.server === server && a.user.username === handle);
    if (existing) return existing;
    const account: AccountInfo = {
      id: crypto.randomUUID(),
      server,
      serverName: SERVER_NAME,
      user: { id: `u-${handle}`, username: handle, name: name?.trim() || handle.charAt(0).toUpperCase() + handle.slice(1) },
      admin: handle === 'ann',
      status: { ...SYNCED },
      remembered: true,
    };
    const now = Date.now();
    const bea = { id: 'u-bea', username: 'bea', name: 'Bea' };
    this.#devices = [
      { id: 'd-here', name: 'Folio on laptop', createdAt: now, lastSeenAt: now, current: true },
      { id: 'd-old', name: 'Folio on old-pc', createdAt: now - WEEK_MS, lastSeenAt: now - WEEK_MS / 7, current: false },
    ];
    this.#people = [
      { user: account.user, admin: account.admin, createdAt: now, lastSeenAt: now },
      { user: bea, admin: false, createdAt: now - WEEK_MS, lastSeenAt: null },
    ];
    this.#accounts.push(account);
    return account;
  }

  #addShared(account: AccountInfo, name: string, role: Role, id: string = crypto.randomUUID()): string {
    const backend = new MockBackend({
      info: {
        id,
        name,
        kind: 'shared',
        role,
        accountId: account.id,
        server: account.server,
        user: { ...account.user },
        status: { ...SYNCED },
      },
    });
    this.#spaces.set(id, backend);
    this.#members.set(id, [
      { user: { ...account.user }, role, joinedAt: Date.now() },
      { user: { id: 'u-bea', username: 'bea', name: 'Bea' }, role: role === 'owner' ? 'editor' : 'owner', joinedAt: Date.now() },
    ]);
    return id;
  }

  #changed() {
    for (const listener of this.#accountListeners) listener();
    for (const listener of this.#workspaceListeners) listener();
  }
}

const OWN_CERTIFICATE =
  'This server uses its own security certificate, so Folio needs its fingerprint. Paste the whole address the server shows (it ends in #pin=…), or an invite link from it.';

function normalize(address: string): string {
  const [base, fragment = ''] = address.trim().split('#');
  let a = base.replace(/\/+$/, '');
  if (!/^https?:\/\//.test(a)) a = `${/^(localhost|127\.)/.test(a) ? 'http' : 'https'}://${a}`;
  a = a.replace(/\/api(\/v1)?$/, '');
  const pin = /^pin=([0-9a-f]{64})$/i.exec(fragment);
  return pin ? `${a}#pin=${pin[1].toLowerCase()}` : a;
}
