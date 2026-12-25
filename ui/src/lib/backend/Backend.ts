import type { DbRow, Query as DbQuery } from '../database/query';

export interface AppInfo {
  version: string;
  protocolVersion: number;
  dataDir: string | null;
}

export type Role = 'owner' | 'editor' | 'viewer';

export type SyncState = 'connecting' | 'offline' | 'syncing' | 'synced' | 'signed-out' | 'error';

export interface SyncStatus {
  state: SyncState;
  message: string | null;
  retryInMs: number | null;
}

export interface User {
  id: string;
  username: string;
  name: string;
}

export interface WorkspaceInfo {
  id: string;
  name: string;
  kind: 'local' | 'shared';
  role: Role;
  accountId: string | null;
  server: string | null;
  user: User | null;
  status: SyncStatus | null;
}

export interface AccountInfo {
  id: string;
  server: string;
  serverName: string;
  user: User;
  admin: boolean;
  status: SyncStatus;
  remembered: boolean;
}

export interface ServerCheck {
  server: string;
  name: string;
  openSignup: boolean;
}

export type LinkKind = 'join' | 'device' | 'reset';

export interface InviteDetails {
  kind: LinkKind;
  user: User | null;
  server: string;
  serverName: string;
  workspace: { id: string; name: string } | null;
  role: Role | null;
  invitedBy: string | null;
  expiresAt: number;
  accountId: string | null;
  alreadyMember: boolean;
}

export interface NewAccount {
  username: string;
  name?: string;
  password: string;
}

export type AcceptAs = { accountId: string } | { account: NewAccount } | { password: string } | { device: true };

export interface Accepted {
  accountId: string;
  workspaceId: string | null;
}

export interface Member {
  user: User;
  role: Role;
  joinedAt: number;
}

export interface CreatedInvite {
  url: string;
  role: Role | null;
  expiresAt: number;
}

export interface CreatedLink {
  url: string;
  expiresAt: number;
}

export interface Device {
  id: string;
  name: string | null;
  createdAt: number;
  lastSeenAt: number;
  current: boolean;
}

export interface Person {
  user: User;
  admin: boolean;
  createdAt: number;
  lastSeenAt: number | null;
}

export interface TransferSelection {
  pages: string[] | null;
  withInner: boolean;
}

export interface TransferTarget {
  workspaceId: string;
  parent: string | null;
  wrapIn: string | null;
  remove: boolean;
}

export interface TransferCheck {
  pages: number;
  linksLeft: number;
}

export interface TransferResult {
  pages: number;
  linksLeft: number;
  imagesMissing: number;
  rootIds: string[];
}

export interface UpdateInfo {
  version: string;
  current: string;
  notes: string | null;
  download?: boolean;
}

export type UpdateProgress = { kind: 'downloading'; done: number; total: number | null } | { kind: 'installing' };

export interface SharedPicture {
  name: string;
  load: () => Promise<Uint8Array>;
}

export interface Shared {
  kind: 'share';
  title: string;
  text: string;
  pictures: SharedPicture[];
  skipped: number;
}

export type ShortcutId = 'new-page' | 'today' | 'search';

export type Arrival = Shared | { kind: 'shortcut'; id: ShortcutId };

export interface AttachmentInfo {
  id: string;
  mime: string;
  size: number;
}

export type Segment = { text: string } | { hit: string } | { link: string };

export interface SearchHit {
  pageId: string;
  snippet: Segment[];
}

export interface Backlink {
  pageId: string;
  contexts: Segment[][];
}

export interface TagCount {
  name: string;
  count: number;
}

export interface TaskEntry {
  pageId: string;
  position: number;
  text: Segment[];
  checked: boolean;
  due: string | null;
}

export type ExportFormat = 'markdown' | 'html';

export interface ExportResult {
  path: string;
  pages: number;
  images: number;
}

export interface ImportResult {
  pages: number;
  images: number;
  rootId: string | null;
  skipped: string[];
}

export interface MirrorStatus {
  folder: string | null;
  lastSynced: number | null;
  pages: number;
  error: string | null;
  conflicts: string[];
}

export type { DbQuery, DbRow };

export interface Backend {
  readonly kind: 'tauri' | 'mock' | 'web';

  readonly workspaceId: string;

  appInfo(): Promise<AppInfo>;

  workspace(): Promise<WorkspaceInfo>;

  loadDoc(docId: string): Promise<Uint8Array>;

  openDoc(docId: string, subscriber: string, onUpdate: (update: Uint8Array) => void): Promise<Uint8Array>;

  closeDoc(docId: string, subscriber: string): Promise<void>;

  applyUpdate(docId: string, update: Uint8Array, subscriber?: string): Promise<void>;

  deleteDoc(docId: string): Promise<void>;

  putAttachment(bytes: Uint8Array): Promise<AttachmentInfo>;

  attachmentUrl(id: string, fresh?: boolean): string;

  search(query: string, limit?: number): Promise<SearchHit[]>;

  backlinks(pageId: string): Promise<Backlink[]>;

  tags(): Promise<TagCount[]>;

  pagesWithTag(tag: string): Promise<string[]>;

  tasks(): Promise<TaskEntry[]>;

  queryDatabase(databaseId: string, query: DbQuery): Promise<DbRow[]>;

  pageEditedAt(pageId: string): Promise<number | null>;

  rebuildIndex(): Promise<void>;

  onIndexChanged(listener: () => void): () => void;

  exportPage(pageId: string, format: ExportFormat): Promise<ExportResult | null>;

  sharePage(pageId: string, format: ExportFormat): Promise<void>;

  exportWorkspace(format: ExportFormat): Promise<ExportResult | null>;

  importFolder(): Promise<ImportResult | null>;

  mirrorStatus(): Promise<MirrorStatus>;

  chooseMirrorFolder(): Promise<MirrorStatus | null>;

  stopMirror(): Promise<void>;

  openMirrorFolder(): Promise<void>;

  onMirrorStatus(listener: (status: MirrorStatus) => void): () => void;

  openPresence(docId: string, onUpdate: (update: Uint8Array) => void): Promise<() => void>;

  sendPresence(docId: string, update: Uint8Array): Promise<void>;

  onSyncStatus(listener: (status: SyncStatus) => void): () => void;

  onSyncProblem(listener: (message: string) => void): () => void;

  onAttachmentReady(listener: (id: string) => void): () => void;

  print(): Promise<void>;

  openExternal(url: string): Promise<void>;

  setWindowTheme(theme: 'dark' | 'light'): Promise<void>;
}

export interface Abilities {
  privateNotes: boolean;
  manyServers: boolean;
  mirror: boolean;
  backButton: boolean;
  scan: boolean;
  share: boolean;
}

export interface WebSession {
  resume(): Promise<boolean>;

  signIn(username: string, password: string, keep: boolean, invite?: string | null): Promise<void>;

  signUp(account: NewAccount, keep: boolean): Promise<void>;

  link(): string | null;

  openLink(link: string): Promise<InviteDetails>;

  useLink(link: string, as: AcceptAs, keep: boolean): Promise<void>;

  server(): Promise<ServerCheck>;

  isNew(workspaceId: string): boolean;

  notice(): string | null;

  onEnded(listener: () => void): () => void;
}

export interface Folio {
  readonly can: Abilities;

  readonly session?: WebSession;

  readonly kind: 'tauri' | 'mock' | 'web';

  startupProblem(): Promise<string | null>;

  startupNotices(): Promise<string[]>;

  updatesEnabled(): Promise<boolean>;

  checkForUpdate(): Promise<UpdateInfo | null>;

  installUpdate(onProgress: (progress: UpdateProgress) => void): Promise<void>;

  localWorkspaceId(): Promise<string>;

  workspaces(): Promise<WorkspaceInfo[]>;

  onWorkspacesChanged(listener: () => void): () => void;

  open(workspaceId: string): Backend;

  accounts(): Promise<AccountInfo[]>;

  onAccountsChanged(listener: () => void): () => void;

  checkServer(address: string): Promise<ServerCheck>;

  signIn(address: string, username: string, password: string): Promise<AccountInfo>;

  signUp(address: string, account: NewAccount): Promise<AccountInfo>;

  signOut(accountId: string): Promise<void>;

  reconnect(accountId: string): Promise<void>;

  inviteDetails(link: string): Promise<InviteDetails>;

  acceptInvite(link: string, as: AcceptAs): Promise<Accepted>;

  createWorkspace(accountId: string, name: string): Promise<string>;

  renameWorkspace(workspaceId: string, name: string): Promise<void>;

  leaveWorkspace(workspaceId: string): Promise<void>;

  members(workspaceId: string): Promise<Member[]>;

  setMemberRole(workspaceId: string, userId: string, role: Role): Promise<void>;

  removeMember(workspaceId: string, userId: string): Promise<void>;

  createInvite(workspaceId: string, role: Role): Promise<CreatedInvite>;

  takeOpenedLink(): Promise<string | null>;

  onLinkOpened(listener: () => void): () => void;

  takeArrival(): Promise<Arrival | null>;

  showKeyboard(): Promise<void>;

  onArrival(listener: () => void): () => void;

  checkTransfer(workspaceId: string, selection: TransferSelection): Promise<TransferCheck>;

  transferPages(workspaceId: string, selection: TransferSelection, target: TransferTarget): Promise<TransferResult>;

  devices(accountId: string): Promise<Device[]>;

  signOutDevice(accountId: string, deviceId: string): Promise<void>;

  createDeviceLink(accountId: string): Promise<CreatedLink>;

  changePassword(accountId: string, current: string, password: string): Promise<void>;

  deleteAccount(accountId: string, password: string): Promise<void>;

  people(accountId: string): Promise<Person[]>;

  invitePerson(accountId: string): Promise<CreatedLink>;

  createResetLink(accountId: string, userId: string): Promise<CreatedLink>;

  setAdmin(accountId: string, userId: string, admin: boolean): Promise<void>;

  removePerson(accountId: string, userId: string): Promise<void>;

  setWindowTheme(theme: 'dark' | 'light'): Promise<void>;
}
