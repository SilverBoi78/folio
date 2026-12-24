import * as Y from 'yjs';
import { createPage, readPages, readSettings, settingsMap, subtreeIds, trashPage, isTrashed, type PageMeta } from '../workspace/pages';
import type { TransferCheck, TransferResult, TransferSelection, TransferTarget } from './Backend';
import type { MockBackend } from './MockBackend';

async function select(from: MockBackend, { pages: wanted, withInner }: TransferSelection) {
  const meta = await load(from, from.workspaceId);
  const pages = readPages(meta);
  const byId = new Map(pages.map((p) => [p.id, p]));
  const databases = (wanted ?? []).filter((id) => byId.get(id)?.kind === 'database');
  const ids = new Set(
    wanted === null ? pages.map((p) => p.id) : withInner ? subtreeIds(pages, ...wanted) : [...wanted, ...subtreeIds(pages, ...databases)],
  );
  const chosen = pages.filter((p) => ids.has(p.id) && !isTrashed(byId, p.id)).sort((a, b) => (a.order < b.order ? -1 : 1));
  return { meta, byId, chosen, ids: new Set(chosen.map((p) => p.id)) };
}

export async function checkTransfer(from: MockBackend, selection: TransferSelection): Promise<TransferCheck> {
  const { chosen, ids } = await select(from, selection);
  let linksLeft = 0;
  for (const page of chosen) {
    for (const link of links(await load(from, page.id))) if (!ids.has(link.getAttribute('pageId') ?? '')) linksLeft++;
  }
  return { pages: chosen.length, linksLeft };
}

export async function transferPages(
  from: MockBackend,
  to: MockBackend,
  selection: TransferSelection,
  target: Omit<TransferTarget, 'workspaceId'>,
): Promise<TransferResult> {
  const { meta: source, byId, chosen, ids } = await select(from, selection);
  if (!chosen.length) throw new Error('there are no pages to copy');
  const newIds = new Map(chosen.map((p) => [p.id, crypto.randomUUID()]));
  let linksLeft = 0;
  for (const page of chosen) {
    const doc = await load(from, page.id);
    doc.transact(() => {
      for (const link of links(doc)) {
        const id = link.getAttribute('pageId') ?? '';
        const copy = newIds.get(id);
        if (copy) link.setAttribute('pageId', copy);
        else if (from !== to) {
          linksLeft++;
          const parent = link.parent as Y.XmlElement;
          const at = parent.toArray().indexOf(link);
          parent.delete(at);
          parent.insert(at, [new Y.XmlText(byId.get(id)?.title || 'Untitled')]);
        }
      }
    });
    await to.applyUpdate(newIds.get(page.id)!, Y.encodeStateAsUpdate(doc));
  }

  const meta = await load(to, to.workspaceId);
  const fresh = readPages(meta).length === 0;
  const before = Y.encodeStateVector(meta);
  const rootIds: string[] = [];
  let top = target.parent;
  if (target.wrapIn !== null) {
    const id = crypto.randomUUID();
    createPage(meta, { id, parentId: top, title: target.wrapIn });
    rootIds.push(id);
    top = id;
  }
  const add = (page: PageMeta, parentId: string | null) => {
    const id = newIds.get(page.id)!;
    createPage(meta, { id, parentId, title: page.title, icon: page.icon, kind: page.kind, now: page.createdAt });
    for (const child of chosen) if (home(child) === page.id) add(child, id);
    return id;
  };
  const home = (page: PageMeta) => {
    let parent = page.parentId;
    while (parent && !ids.has(parent)) parent = byId.get(parent)?.parentId ?? null;
    return parent;
  };
  for (const page of chosen.filter((p) => home(p) === null)) {
    const id = add(page, top);
    if (target.wrapIn === null) rootIds.push(id);
  }
  const { journalId } = readSettings(source);
  if (fresh && selection.pages === null && journalId && newIds.has(journalId)) settingsMap(meta).set('journalId', newIds.get(journalId));
  await to.applyUpdate(to.workspaceId, Y.encodeStateAsUpdate(meta, before));

  if (target.remove) {
    const sent = Y.encodeStateVector(source);
    for (const page of chosen) if (!page.parentId || !ids.has(page.parentId)) trashPage(source, page.id);
    await from.applyUpdate(from.workspaceId, Y.encodeStateAsUpdate(source, sent));
  }
  return { pages: chosen.length, linksLeft, imagesMissing: 0, rootIds };
}

async function load(backend: MockBackend, id: string): Promise<Y.Doc> {
  const doc = new Y.Doc();
  Y.applyUpdate(doc, await backend.loadDoc(id));
  return doc;
}

function links(doc: Y.Doc): Y.XmlElement[] {
  const found: Y.XmlElement[] = [];
  const visit = (node: Y.XmlFragment | Y.XmlElement) => {
    for (const child of node.toArray()) {
      if (!(child instanceof Y.XmlElement)) continue;
      if (child.nodeName === 'pageLink') found.push(child);
      else visit(child);
    }
  };
  visit(doc.getXmlFragment('content'));
  return found;
}
