import type {
  AcceptAs,
  Accepted,
  AccountInfo,
  Backend,
  CreatedInvite,
  Folio,
  InviteDetails,
  Member,
  NewAccount,
  Role,
  ServerCheck,
  SyncStatus,
  UpdateInfo,
  UpdateProgress,
  WorkspaceInfo,
} from './Backend';
import { MockBackend, type MockPeer, type MockSeed } from './MockBackend';
import { isPinned } from '../sync/address';

const SERVER_NAME = 'Folio server';
const SYNCED: SyncStatus = { state: 'synced', message: null, retryInMs: null };
const WEEK_MS = 7 * 24 * 60 * 60 * 1000;

export class MockFolio implements Folio {
  readonly kind = 'mock';
  readonly local: MockBackend;
  #spaces = new Map<string, MockBackend>();
  #accounts: AccountInfo[] = [];
  #members = new Map<string, Member[]>();
  #serverWorkspaces: { name: string; role: Role }[] = [{ name: 'Team notes', role: 'owner' }];
  #workspaceListeners = new Set<() => void>();
  #accountListeners = new Set<() => void>();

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
    if (!match) throw new Error("That doesn't look like a Folio invite link. It ends with /invite/ and a code.");
    const server = normalize(pin ? `${match[1]}#${pin}` : match[1]);
    const code = match[2];
    const workspaceId = `invite-${code}`;
    return {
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
    const account =
      'accountId' in as
        ? this.#accounts.find((a) => a.id === as.accountId)
        : this.#addAccount(details.server, as.account.username, as.account.name);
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
      status: { ...SYNCED },
      remembered: true,
    };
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
