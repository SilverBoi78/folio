import * as Y from 'yjs';
import { applyQuery, type DbRow, type Query } from '../database/query';
import type { PropValue } from '../database/schema';
import { extractPage, LINK_CLOSE, LINK_OPEN, type PageContent } from '../index/extract';
import { normalizeTag } from '../index/tags';
import { fold } from '../search/fuzzy';
import type { Backlink, SearchHit, Segment, TagCount, TaskEntry } from './Backend';

interface Entry {
  title: string;
  parentId: string | null;
  trashedAt: number | null;
  order: string;
  kind: string;
  createdAt: number;
}

const WORD = /[\p{L}\p{N}]+/gu;

export class MockIndex {
  #entries = new Map<string, Entry>();
  #workspaces = new Map<string, Set<string>>();
  #content = new Map<string, PageContent>();
  #props = new Map<string, Record<string, PropValue>>();

  index(docId: string, doc: Y.Doc) {
    if (doc.share.has('pages')) {
      const ids = new Set<string>();
      for (const [id, value] of doc.getMap('pages')) {
        if (!(value instanceof Y.Map)) continue;
        ids.add(id);
        const parentId = value.get('parentId');
        const trashedAt = value.get('trashedAt');
        this.#entries.set(id, {
          title: typeof value.get('title') === 'string' ? (value.get('title') as string) : '',
          parentId: typeof parentId === 'string' ? parentId : null,
          trashedAt: typeof trashedAt === 'number' ? trashedAt : null,
          order: typeof value.get('order') === 'string' ? (value.get('order') as string) : '',
          kind: typeof value.get('kind') === 'string' ? (value.get('kind') as string) : 'page',
          createdAt: typeof value.get('createdAt') === 'number' ? (value.get('createdAt') as number) : 0,
        });
      }
      for (const old of this.#workspaces.get(docId) ?? []) {
        if (!ids.has(old)) this.#entries.delete(old);
      }
      this.#workspaces.set(docId, ids);
    }
    const content = extractPage(doc);
    if (content) this.#content.set(docId, content);
    if (doc.share.has('props')) this.#props.set(docId, doc.getMap('props').toJSON() as Record<string, PropValue>);
  }

  remove(docId: string) {
    this.#content.delete(docId);
    this.#props.delete(docId);
    this.#entries.delete(docId);
    for (const id of this.#workspaces.get(docId) ?? []) this.#entries.delete(id);
    this.#workspaces.delete(docId);
  }

  search(query: string, limit: number): SearchHit[] {
    const terms = fold(query).match(WORD) ?? [];
    if (!terms.length) return [];
    const hits: { pageId: string; score: number; snippet: Segment[] }[] = [];
    for (const [id, entry] of this.#entries) {
      if (!this.#live(id)) continue;
      const body = (this.#content.get(id)?.body ?? '').replace(/\n/g, ' ');
      const titleWords = fold(entry.title).match(WORD) ?? [];
      const bodyWords = fold(body).match(WORD) ?? [];
      const inTitle = (t: string) => titleWords.some((w) => w.startsWith(t));
      const inBody = (t: string) => bodyWords.some((w) => w.startsWith(t));
      if (!terms.every((t) => inTitle(t) || inBody(t))) continue;
      hits.push({ pageId: id, score: terms.filter(inTitle).length, snippet: snippet(body, terms) });
    }
    return hits
      .sort((a, b) => b.score - a.score || (a.pageId < b.pageId ? -1 : 1))
      .slice(0, limit)
      .map(({ pageId, snippet }) => ({ pageId, snippet }));
  }

  backlinks(target: string): Backlink[] {
    const result: Backlink[] = [];
    for (const [source, content] of this.#content) {
      if (source === target || !this.#live(source)) continue;
      const contexts: Segment[][] = [];
      for (const link of content.links) {
        if (link.target !== target) continue;
        const segments = contextSegments(link.context);
        if (!contexts.some((c) => JSON.stringify(c) === JSON.stringify(segments))) contexts.push(segments);
      }
      if (contexts.length) result.push({ pageId: source, contexts });
    }
    return result.sort((a, b) => this.#title(a.pageId).localeCompare(this.#title(b.pageId)));
  }

  tags(): TagCount[] {
    const counts = new Map<string, number>();
    for (const [id, content] of this.#content) {
      if (!this.#live(id)) continue;
      for (const tag of content.tags) counts.set(tag, (counts.get(tag) ?? 0) + 1);
    }
    return [...counts]
      .sort(([a], [b]) => (a < b ? -1 : a > b ? 1 : 0))
      .map(([name, count]) => ({ name, count }));
  }

  pagesWithTag(tag: string): string[] {
    const name = normalizeTag(tag);
    return [...this.#content]
      .filter(([id, content]) => this.#live(id) && content.tags.includes(name))
      .map(([id]) => id)
      .sort((a, b) => this.#title(a).localeCompare(this.#title(b)));
  }

  tasks(): TaskEntry[] {
    const out: TaskEntry[] = [];
    for (const [id, content] of this.#content) {
      if (!this.#live(id) || this.#inTemplate(id)) continue;
      content.tasks.forEach((task, position) => {
        if (!task.text && task.due === null) return;
        out.push({ pageId: id, position, text: contextSegments(task.text), checked: task.checked, due: task.due });
      });
    }
    return out.sort((a, b) => (a.pageId < b.pageId ? -1 : a.pageId > b.pageId ? 1 : a.position - b.position));
  }

  databaseRows(databaseId: string, query: Query, edited: Map<string, number>): DbRow[] {
    const databaseTrashed = this.#entries.has(databaseId) && !this.#live(databaseId);
    const rows: DbRow[] = [];
    for (const [id, entry] of this.#entries) {
      if (entry.parentId !== databaseId || !(databaseTrashed || this.#live(id))) continue;
      rows.push({
        id,
        title: entry.title,
        order: entry.order,
        createdAt: entry.createdAt,
        editedAt: Math.max(edited.get(id) ?? 0, entry.createdAt),
        props: { ...this.#props.get(id) },
      });
    }
    return applyQuery(rows, query);
  }

  #title(id: string): string {
    return this.#entries.get(id)?.title ?? '';
  }

  #inTemplate(id: string): boolean {
    const seen = new Set<string>();
    for (let current: string | null = id; current && !seen.has(current); current = this.#entries.get(current)?.parentId ?? null) {
      if (this.#entries.get(current)?.kind === 'template') return true;
      seen.add(current);
    }
    return false;
  }

  #live(id: string): boolean {
    const seen = new Set<string>();
    let entry = this.#entries.get(id);
    if (!entry) return false;
    let current: string | null = id;
    while (entry && current && !seen.has(current)) {
      if (entry.trashedAt !== null) return false;
      seen.add(current);
      current = entry.parentId;
      entry = current ? this.#entries.get(current) : undefined;
    }
    return true;
  }
}

function snippet(body: string, terms: string[]): Segment[] {
  const folded = fold(body);
  if (folded.length !== body.length) return body ? [{ text: body.slice(0, 160) }] : [];
  const matches = [...folded.matchAll(WORD)].filter((m) => terms.some((t) => m[0].startsWith(t)));
  const first = matches[0]?.index ?? 0;
  let start = Math.max(0, first - 40);
  if (start > 0) start = body.indexOf(' ', start) + 1 || start;
  const end = Math.min(body.length, start + 160);
  const segments: Segment[] = [];
  let at = start;
  for (const m of matches) {
    if (m.index < start || m.index + m[0].length > end) continue;
    if (m.index > at) segments.push({ text: body.slice(at, m.index) });
    segments.push({ hit: body.slice(m.index, m.index + m[0].length) });
    at = m.index + m[0].length;
  }
  if (at < end) segments.push({ text: body.slice(at, end) });
  if (start > 0) segments.unshift({ text: '…' });
  if (end < body.length) segments.push({ text: '…' });
  return segments;
}

function contextSegments(context: string): Segment[] {
  const segments: Segment[] = [];
  const pattern = new RegExp(`${LINK_OPEN}([^${LINK_CLOSE}]*)${LINK_CLOSE}`, 'g');
  let at = 0;
  for (const m of context.matchAll(pattern)) {
    if (m.index > at) segments.push({ text: context.slice(at, m.index) });
    segments.push({ link: m[1] });
    at = m.index + m[0].length;
  }
  if (at < context.length) segments.push({ text: context.slice(at) });
  return segments;
}
