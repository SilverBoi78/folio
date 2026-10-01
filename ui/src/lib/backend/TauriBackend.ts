import { Channel, convertFileSrc, invoke } from '@tauri-apps/api/core';
import { getCurrentWindow } from '@tauri-apps/api/window';
import { openUrl } from '@tauri-apps/plugin-opener';
import type { AppInfo, AttachmentInfo, Backend, WorkspaceInfo } from './Backend';

/** Talks to the Rust core over Tauri IPC. Command names match apps/desktop/src-tauri/src/commands.rs. */
export class TauriBackend implements Backend {
  readonly kind = 'tauri';

  appInfo(): Promise<AppInfo> {
    return invoke<AppInfo>('app_info');
  }

  localWorkspace(): Promise<WorkspaceInfo> {
    return invoke<WorkspaceInfo>('local_workspace');
  }

  async loadDoc(docId: string): Promise<Uint8Array> {
    return new Uint8Array(await invoke<ArrayBuffer>('load_doc', { docId }));
  }

  async openDoc(docId: string, subscriber: string, onUpdate: (update: Uint8Array) => void): Promise<Uint8Array> {
    // Raw bytes sent from Rust arrive as ArrayBuffers, in order.
    const onUpdateChannel = new Channel<ArrayBuffer>((buffer) => onUpdate(new Uint8Array(buffer)));
    const state = await invoke<ArrayBuffer>('open_doc', { docId, subscriber, onUpdate: onUpdateChannel });
    return new Uint8Array(state);
  }

  async closeDoc(docId: string, subscriber: string): Promise<void> {
    await invoke('close_doc', { docId, subscriber });
  }

  async applyUpdate(docId: string, update: Uint8Array, subscriber?: string): Promise<void> {
    const headers: Record<string, string> = { 'folio-doc-id': docId };
    if (subscriber) headers['folio-subscriber'] = subscriber;
    await invoke('apply_update', update, { headers });
  }

  async deleteDoc(docId: string): Promise<void> {
    await invoke('delete_doc', { docId });
  }

  putAttachment(bytes: Uint8Array): Promise<AttachmentInfo> {
    return invoke<AttachmentInfo>('put_attachment', bytes);
  }

  attachmentUrl(id: string): string {
    // attachment://localhost/<id>, or http://attachment.localhost/<id> on Windows.
    return convertFileSrc(id, 'attachment');
  }

  async openExternal(url: string): Promise<void> {
    await openUrl(url);
  }

  async setWindowTheme(theme: 'dark' | 'light'): Promise<void> {
    await getCurrentWindow().setTheme(theme);
  }
}
