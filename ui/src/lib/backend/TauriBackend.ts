import { Channel, convertFileSrc, invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import { getCurrentWindow } from '@tauri-apps/api/window';
import { openUrl } from '@tauri-apps/plugin-opener';
import type { AppInfo, AttachmentInfo, Backend, Backlink, SearchHit, TagCount, WorkspaceInfo } from './Backend';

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
    return convertFileSrc(id, 'attachment');
  }

  search(query: string, limit?: number): Promise<SearchHit[]> {
    return invoke<SearchHit[]>('search', { query, limit });
  }

  backlinks(pageId: string): Promise<Backlink[]> {
    return invoke<Backlink[]>('backlinks', { pageId });
  }

  tags(): Promise<TagCount[]> {
    return invoke<TagCount[]>('tags');
  }

  pagesWithTag(tag: string): Promise<string[]> {
    return invoke<string[]>('pages_with_tag', { tag });
  }

  async rebuildIndex(): Promise<void> {
    await invoke('rebuild_index');
  }

  onIndexChanged(listener: () => void): () => void {
    let stopped = false;
    let unlisten: (() => void) | null = null;
    listen('index-changed', () => listener())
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

  async openExternal(url: string): Promise<void> {
    await openUrl(url);
  }

  async setWindowTheme(theme: 'dark' | 'light'): Promise<void> {
    await getCurrentWindow().setTheme(theme);
  }
}
