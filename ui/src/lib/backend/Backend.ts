// The ONLY way the UI talks to the backend (PLAN.md, future-proofing rule 2).
// Desktop uses TauriBackend; tests and plain-browser dev use MockBackend; a
// future web build adds a WebBackend (WebSocket + IndexedDB) behind this interface.

export interface AppInfo {
  version: string;
  protocolVersion: number;
  /** Where the app keeps its data, when there is a local folder. */
  dataDir: string | null;
}

export interface WorkspaceInfo {
  /** Also the id of the workspace's meta doc (the page tree). */
  id: string;
  name: string;
}

export interface AttachmentInfo {
  /** Content hash of the file; pages refer to attachments by it. */
  id: string;
  mime: string;
  size: number;
}

export interface Backend {
  readonly kind: 'tauri' | 'mock';

  appInfo(): Promise<AppInfo>;

  /** This device's private workspace, created on first use. */
  localWorkspace(): Promise<WorkspaceInfo>;

  /** The full state of a document as a Yjs v1 update. Unknown documents load empty. */
  loadDoc(docId: string): Promise<Uint8Array>;

  /**
   * Subscribes to a document and returns its full state as a Yjs v1 update.
   * Updates made by other peers are passed to `onUpdate` until `closeDoc`.
   * `subscriber` is a unique id for this peer, so its own updates aren't echoed back.
   */
  openDoc(docId: string, subscriber: string, onUpdate: (update: Uint8Array) => void): Promise<Uint8Array>;

  closeDoc(docId: string, subscriber: string): Promise<void>;

  /** Persists a Yjs v1 update and forwards it to the document's other subscribers. */
  applyUpdate(docId: string, update: Uint8Array, subscriber?: string): Promise<void>;

  /** Permanently deletes a document. */
  deleteDoc(docId: string): Promise<void>;

  /** Stores an image (PNG, JPEG, GIF, WebP or AVIF) and returns its id. */
  putAttachment(bytes: Uint8Array): Promise<AttachmentInfo>;

  /** A URL an <img> can load the attachment from. */
  attachmentUrl(id: string): string;

  /** Opens an http(s) or mailto link in the system's browser or mail app. */
  openExternal(url: string): Promise<void>;

  /** Matches the native title bar to the app's theme where the platform allows it. */
  setWindowTheme(theme: 'dark' | 'light'): Promise<void>;
}
