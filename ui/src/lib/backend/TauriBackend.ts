import { Channel, convertFileSrc, invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import { getCurrentWindow } from '@tauri-apps/api/window';
import { openUrl } from '@tauri-apps/plugin-opener';
import { toBase64 } from './base64';
import type {
  AcceptAs,
  Accepted,
  AccountInfo,
  AppInfo,
  Arrival,
  AttachmentInfo,
  Backend,
  Backlink,
  CreatedInvite,
  CreatedLink,
  DbQuery,
  DbRow,
  Device,
  ExportFormat,
  ExportResult,
  Folio,
  ImportResult,
  InviteDetails,
  Member,
  MirrorStatus,
  NewAccount,
  Person,
  Role,
  SearchHit,
  ServerCheck,
  Shared,
  ShortcutId,
  SyncStatus,
  TagCount,
  TaskEntry,
  TransferCheck,
  TransferResult,
  TransferSelection,
  TransferTarget,
  UpdateInfo,
  UpdateProgress,
  User,
  WorkspaceInfo,
} from './Backend';

const EDGES = ['top', 'right', 'bottom', 'left'] as const;

const ARRIVAL_EVENT = 'folio-arrival';

type TakenArrival =
  | { kind?: undefined }
  | { kind: 'shortcut'; id: ShortcutId }
  | (Omit<Shared, 'pictures'> & { pictures: { name: string; file: string }[] });

export const onAndroid = () => /Android/.test(navigator.userAgent);

export class TauriFolio implements Folio {
  readonly kind = 'tauri';
  readonly can = {
    privateNotes: true,
    manyServers: true,
    mirror: !onAndroid(),
    backButton: onAndroid(),
    scan: onAndroid(),
    share: onAndroid(),
  };

  constructor() {
    if (onAndroid()) void showEdges().catch(() => {});
  }

  startupProblem(): Promise<string | null> {
    return invoke<string | null>('startup_problem');
  }

  startupNotices(): Promise<string[]> {
    return invoke<string[]>('startup_notices');
  }

  updatesEnabled(): Promise<boolean> {
    return invoke<boolean>('updates_enabled');
  }

  checkForUpdate(): Promise<UpdateInfo | null> {
    return invoke<UpdateInfo | null>('check_for_update');
  }

  async installUpdate(onProgress: (progress: UpdateProgress) => void): Promise<void> {
    const channel = new Channel<UpdateProgress>();
    channel.onmessage = onProgress;
    await invoke('install_update', { onProgress: channel });
  }

  localWorkspaceId(): Promise<string> {
    return invoke<string>('local_workspace_id');
  }

  workspaces(): Promise<WorkspaceInfo[]> {
    return invoke<WorkspaceInfo[]>('workspaces');
  }

  onWorkspacesChanged(listener: () => void): () => void {
    return subscribe('workspaces-changed', () => listener());
  }

  open(workspaceId: string): Backend {
    return new TauriBackend(workspaceId);
  }

  accounts(): Promise<AccountInfo[]> {
    return invoke<AccountInfo[]>('accounts');
  }

  onAccountsChanged(listener: () => void): () => void {
    return subscribe('accounts-changed', () => listener());
  }

  checkServer(address: string): Promise<ServerCheck> {
    return invoke<ServerCheck>('check_server', { address });
  }

  signIn(address: string, username: string, password: string): Promise<AccountInfo> {
    return invoke<AccountInfo>('sign_in', { address, username, password });
  }

  signUp(address: string, account: NewAccount): Promise<AccountInfo> {
    return invoke<AccountInfo>('sign_up', { address, account });
  }

  async signOut(accountId: string): Promise<void> {
    await invoke('sign_out', { accountId });
  }

  async reconnect(accountId: string): Promise<void> {
    await invoke('reconnect', { accountId });
  }

  inviteDetails(link: string): Promise<InviteDetails> {
    return invoke<InviteDetails>('invite_details', { link });
  }

  acceptInvite(link: string, as: AcceptAs): Promise<Accepted> {
    return invoke<Accepted>('accept_invite', { link, ...as });
  }

  createWorkspace(accountId: string, name: string): Promise<string> {
    return invoke<string>('create_shared_workspace', { accountId, name });
  }

  async renameWorkspace(workspaceId: string, name: string): Promise<void> {
    await invoke('rename_shared_workspace', { workspaceId, name });
  }

  async leaveWorkspace(workspaceId: string): Promise<void> {
    await invoke('leave_workspace', { workspaceId });
  }

  async members(workspaceId: string): Promise<Member[]> {
    const list = await invoke<{ user: User; role: Role; joined_at: number }[]>('members', { workspaceId });
    return list.map((m) => ({ user: m.user, role: m.role, joinedAt: m.joined_at }));
  }

  async setMemberRole(workspaceId: string, userId: string, role: Role): Promise<void> {
    await invoke('set_member_role', { workspaceId, userId, role });
  }

  async removeMember(workspaceId: string, userId: string): Promise<void> {
    await invoke('remove_member', { workspaceId, userId });
  }

  async createInvite(workspaceId: string, role: Role): Promise<CreatedInvite> {
    const invite = await invoke<{ url: string; role: Role | null; expires_at: number }>('create_invite', { workspaceId, role });
    return { url: invite.url, role: invite.role, expiresAt: invite.expires_at };
  }

  takeOpenedLink(): Promise<string | null> {
    return invoke<string | null>('take_opened_link');
  }

  onLinkOpened(listener: () => void): () => void {
    return subscribe('link-opened', () => listener());
  }

  async takeArrival(): Promise<Arrival | null> {
    if (!onAndroid()) return null;
    const found = await invoke<TakenArrival>('take_arrival');
    if (found.kind !== 'share') return found.kind ? found : null;
    const pictures = found.pictures.map(({ name, file }) => ({
      name,
      load: async () => new Uint8Array(await invoke<ArrayBuffer>('arrived_picture', { file: Number(file) })),
    }));
    return { ...found, pictures };
  }

  async showKeyboard(): Promise<void> {
    if (onAndroid()) await invoke('show_keyboard');
  }

  onArrival(listener: () => void): () => void {
    window.addEventListener(ARRIVAL_EVENT, listener);
    return () => window.removeEventListener(ARRIVAL_EVENT, listener);
  }

  checkTransfer(workspaceId: string, selection: TransferSelection): Promise<TransferCheck> {
    return invoke<TransferCheck>('check_transfer', { workspaceId, request: selection });
  }

  transferPages(workspaceId: string, selection: TransferSelection, target: TransferTarget): Promise<TransferResult> {
    return invoke<TransferResult>('transfer_pages', {
      workspaceId,
      request: selection,
      targetId: target.workspaceId,
      parent: target.parent,
      wrapIn: target.wrapIn,
      remove: target.remove,
    });
  }

  async devices(accountId: string): Promise<Device[]> {
    const list = await invoke<{ id: string; name: string | null; created_at: number; last_seen_at: number; current: boolean }[]>(
      'devices',
      { accountId },
    );
    return list.map((d) => ({ id: d.id, name: d.name, createdAt: d.created_at, lastSeenAt: d.last_seen_at, current: d.current }));
  }

  async signOutDevice(accountId: string, deviceId: string): Promise<void> {
    await invoke('sign_out_device', { accountId, deviceId });
  }

  createDeviceLink(accountId: string): Promise<CreatedLink> {
    return createLink('create_device_link', { accountId });
  }

  async changePassword(accountId: string, current: string, password: string): Promise<void> {
    await invoke('change_password', { accountId, current, password });
  }

  async deleteAccount(accountId: string, password: string): Promise<void> {
    await invoke('delete_account', { accountId, password });
  }

  async people(accountId: string): Promise<Person[]> {
    const list = await invoke<{ user: User; admin: boolean; created_at: number; last_seen_at: number | null }[]>('people', { accountId });
    return list.map((p) => ({ user: p.user, admin: p.admin, createdAt: p.created_at, lastSeenAt: p.last_seen_at }));
  }

  invitePerson(accountId: string): Promise<CreatedLink> {
    return createLink('invite_person', { accountId });
  }

  createResetLink(accountId: string, userId: string): Promise<CreatedLink> {
    return createLink('create_reset_link', { accountId, userId });
  }

  async setAdmin(accountId: string, userId: string, admin: boolean): Promise<void> {
    await invoke('set_admin', { accountId, userId, admin });
  }

  async removePerson(accountId: string, userId: string): Promise<void> {
    await invoke('remove_person', { accountId, userId });
  }

  setWindowTheme(theme: 'dark' | 'light'): Promise<void> {
    return showTheme(theme);
  }
}

export class TauriBackend implements Backend {
  readonly kind = 'tauri';

  constructor(readonly workspaceId: string) {}

  async appInfo(): Promise<AppInfo> {
    const info = await invoke<AppInfo>('app_info');
    return onAndroid() ? { ...info, dataDir: 'Inside Folio on this phone. Uninstalling Folio deletes any notes that aren’t on a server.' } : info;
  }

  workspace(): Promise<WorkspaceInfo> {
    return invoke<WorkspaceInfo>('workspace', this.#args());
  }

  async loadDoc(docId: string): Promise<Uint8Array> {
    return new Uint8Array(await invoke<ArrayBuffer>('load_doc', this.#args({ docId })));
  }

  async openDoc(docId: string, subscriber: string, onUpdate: (update: Uint8Array) => void): Promise<Uint8Array> {
    const onUpdateChannel = new Channel<ArrayBuffer>((buffer) => onUpdate(new Uint8Array(buffer)));
    const state = await invoke<ArrayBuffer>('open_doc', this.#args({ docId, subscriber, onUpdate: onUpdateChannel }));
    return new Uint8Array(state);
  }

  async closeDoc(docId: string, subscriber: string): Promise<void> {
    await invoke('close_doc', this.#args({ docId, subscriber }));
  }

  async applyUpdate(docId: string, update: Uint8Array, subscriber?: string): Promise<void> {
    const headers: Record<string, string> = { 'folio-doc-id': docId, 'folio-workspace-id': this.workspaceId };
    if (subscriber) headers['folio-subscriber'] = subscriber;
    await invoke('apply_update', rawBody(update), { headers });
  }

  async deleteDoc(docId: string): Promise<void> {
    await invoke('delete_doc', this.#args({ docId }));
  }

  putAttachment(bytes: Uint8Array): Promise<AttachmentInfo> {
    return invoke<AttachmentInfo>('put_attachment', rawBody(bytes), { headers: { 'folio-workspace-id': this.workspaceId } });
  }

  attachmentUrl(id: string, fresh = false): string {
    const url = convertFileSrc(id, 'attachment');
    return fresh ? `${url}?r=${Date.now()}` : url;
  }

  search(query: string, limit?: number): Promise<SearchHit[]> {
    return invoke<SearchHit[]>('search', this.#args({ query, limit }));
  }

  backlinks(pageId: string): Promise<Backlink[]> {
    return invoke<Backlink[]>('backlinks', this.#args({ pageId }));
  }

  tags(): Promise<TagCount[]> {
    return invoke<TagCount[]>('tags', this.#args());
  }

  pagesWithTag(tag: string): Promise<string[]> {
    return invoke<string[]>('pages_with_tag', this.#args({ tag }));
  }

  tasks(): Promise<TaskEntry[]> {
    return invoke<TaskEntry[]>('tasks', this.#args());
  }

  queryDatabase(databaseId: string, query: DbQuery): Promise<DbRow[]> {
    return invoke<DbRow[]>('database_rows', this.#args({ databaseId, query }));
  }

  pageEditedAt(pageId: string): Promise<number | null> {
    return invoke<number | null>('page_edited_at', this.#args({ pageId }));
  }

  async rebuildIndex(): Promise<void> {
    await invoke('rebuild_index', this.#args());
  }

  onIndexChanged(listener: () => void): () => void {
    return subscribe<string>('index-changed', (workspaceId) => {
      if (workspaceId === this.workspaceId) listener();
    });
  }

  exportPage(pageId: string, format: ExportFormat): Promise<ExportResult | null> {
    return invoke<ExportResult | null>('export_page', this.#args({ pageId, format }));
  }

  async sharePage(pageId: string, format: ExportFormat): Promise<void> {
    await invoke('share_page', this.#args({ pageId, format }));
  }

  exportWorkspace(format: ExportFormat): Promise<ExportResult | null> {
    return invoke<ExportResult | null>('export_workspace', this.#args({ format }));
  }

  importFolder(): Promise<ImportResult | null> {
    return invoke<ImportResult | null>('import_folder', this.#args());
  }

  mirrorStatus(): Promise<MirrorStatus> {
    return invoke<MirrorStatus>('mirror_status', this.#args());
  }

  chooseMirrorFolder(): Promise<MirrorStatus | null> {
    return invoke<MirrorStatus | null>('choose_mirror_folder', this.#args());
  }

  async stopMirror(): Promise<void> {
    await invoke('stop_mirror', this.#args());
  }

  async openMirrorFolder(): Promise<void> {
    await invoke('open_mirror_folder', this.#args());
  }

  onMirrorStatus(listener: (status: MirrorStatus) => void): () => void {
    return subscribe<{ workspaceId: string; status: MirrorStatus }>('mirror-status', (e) => {
      if (e.workspaceId === this.workspaceId) listener(e.status);
    });
  }

  async openPresence(docId: string, onUpdate: (update: Uint8Array) => void): Promise<() => void> {
    const channel = new Channel<ArrayBuffer>((buffer) => onUpdate(new Uint8Array(buffer)));
    await invoke('open_presence', this.#args({ docId, onUpdate: channel }));
    return () => {
      invoke('close_presence', this.#args({ docId })).catch(() => {});
    };
  }

  async sendPresence(docId: string, update: Uint8Array): Promise<void> {
    await invoke('send_presence', rawBody(update), { headers: { 'folio-doc-id': docId, 'folio-workspace-id': this.workspaceId } });
  }

  onSyncStatus(listener: (status: SyncStatus) => void): () => void {
    return subscribe<{ workspaceId: string; status: SyncStatus }>('sync-status', (e) => {
      if (e.workspaceId === this.workspaceId) listener(e.status);
    });
  }

  onSyncProblem(listener: (message: string) => void): () => void {
    return subscribe<{ workspaceId: string; message: string }>('sync-problem', (e) => {
      if (e.workspaceId === this.workspaceId) listener(e.message);
    });
  }

  onAttachmentReady(listener: (id: string) => void): () => void {
    return subscribe<string>('attachment-ready', listener);
  }

  async print(): Promise<void> {
    await invoke('print_page');
  }

  async openExternal(url: string): Promise<void> {
    await openUrl(url);
  }

  setWindowTheme(theme: 'dark' | 'light'): Promise<void> {
    return showTheme(theme);
  }

  #args(args: Record<string, unknown> = {}): Record<string, unknown> {
    return { workspaceId: this.workspaceId, ...args };
  }
}

function rawBody(bytes: Uint8Array): Uint8Array | { base64: string } {
  return onAndroid() ? { base64: toBase64(bytes) } : bytes;
}

async function showTheme(theme: 'dark' | 'light'): Promise<void> {
  if (!onAndroid()) return getCurrentWindow().setTheme(theme);
  const color = getComputedStyle(document.documentElement).getPropertyValue('--bg').trim();
  await invoke('set_look', { dark: theme === 'dark', color });
}

async function showEdges(): Promise<void> {
  const edges = await invoke<Record<(typeof EDGES)[number], number>>('screen_edges');
  for (const side of EDGES) document.documentElement.style.setProperty(`--edge-${side}`, `${edges[side]}px`);
}

async function createLink(command: string, args: Record<string, string>): Promise<CreatedLink> {
  const link = await invoke<{ url: string; expires_at: number }>(command, args);
  return { url: link.url, expiresAt: link.expires_at };
}

function subscribe<T>(event: string, listener: (payload: T) => void): () => void {
  let stopped = false;
  let unlisten: (() => void) | null = null;
  listen<T>(event, (e) => listener(e.payload))
    .then((off) => {
      if (stopped) off();
      else unlisten = off;
    })
    .catch(() => {});
  return () => {
    stopped = true;
    unlisten?.();
  };
}
