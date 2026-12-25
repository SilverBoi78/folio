import type { JSONContent } from '@tiptap/core';
import * as Y from 'yjs';
import type { Shared } from '../backend';
import { today } from '../dates';
import { SyncedDoc } from '../sync/SyncedDoc';
import { writeContent } from './templates';
import type { Workspace } from './workspace.svelte';

export type ArrivalPlace = { kind: 'today' } | { kind: 'new' } | { kind: 'page'; id: string };

export interface PlacedArrival {
  pageId: string;
  missed: number;
}

const URLS = /https?:\/\/[^\s<>"]+/g;
const TRAILING = /[.,;:!?'")\]}]+$/;
const TITLE_LENGTH = 80;

export function onlyLink(text: string): string | null {
  const trimmed = text.trim();
  return /^https?:\/\/\S+$/.test(trimmed) ? trimmed : null;
}

function linked(text: string, href: string): JSONContent {
  return { type: 'text', text, marks: [{ type: 'link', attrs: { href } }] };
}

function inline(line: string): JSONContent[] {
  const out: JSONContent[] = [];
  let at = 0;
  for (const match of line.matchAll(URLS)) {
    const url = match[0].replace(TRAILING, '');
    if (match.index > at) out.push({ type: 'text', text: line.slice(at, match.index) });
    out.push(linked(url, url));
    at = match.index + url.length;
  }
  if (at < line.length) out.push({ type: 'text', text: line.slice(at) });
  return out;
}

const paragraph = (content: JSONContent[]): JSONContent => ({ type: 'paragraph', content });

const lines = (text: string) =>
  text
    .split(/\r?\n/)
    .map((line) => line.trimEnd())
    .filter((line) => line.trim());

export function textBlocks({ title, text }: Pick<Shared, 'title' | 'text'>): JSONContent[] {
  const link = onlyLink(text);
  const name = title.trim();
  if (link) return [paragraph([linked(name || link, link)])];
  const blocks = lines(text).map((line) => paragraph(inline(line)));
  return name && !text.includes(name) ? [paragraph([{ type: 'text', text: name, marks: [{ type: 'bold' }] }]), ...blocks] : blocks;
}

export function newPageFrom(shared: Shared): { title: string; blocks: JSONContent[] } {
  const link = onlyLink(shared.text);
  const name = shared.title.trim();
  if (link) return { title: name || new URL(link).hostname.replace(/^www\./, ''), blocks: [paragraph([linked(link, link)])] };
  if (name) return { title: name, blocks: lines(shared.text).map((line) => paragraph(inline(line))) };
  const [first = '', ...rest] = lines(shared.text);
  if (!first) return { title: shared.pictures.length === 1 ? 'Picture' : 'Pictures', blocks: [] };
  if (first.length <= TITLE_LENGTH && !first.match(URLS)) {
    return { title: first.trim(), blocks: rest.map((line) => paragraph(inline(line))) };
  }
  const title = first.replace(URLS, '').trim().slice(0, TITLE_LENGTH).trim() || 'Shared text';
  return { title, blocks: [first, ...rest].map((line) => paragraph(inline(line))) };
}

function isBlank(node: unknown): boolean {
  return node instanceof Y.XmlElement && node.nodeName === 'paragraph' && node.toArray().every((child) => child instanceof Y.XmlText && !child.length);
}

export function appendBlocks(doc: Y.Doc, blocks: JSONContent[]) {
  if (!blocks.length) return;
  const source = new Y.Doc();
  writeContent(source, { type: 'doc', content: blocks });
  const nodes = source
    .getXmlFragment('content')
    .toArray()
    .map((node) => node.clone() as Y.XmlElement);
  const root = doc.getXmlFragment('content');
  const last = root.length ? root.get(root.length - 1) : null;
  doc.transact(() => root.insert(last && isBlank(last) ? root.length - 1 : root.length, nodes));
  source.destroy();
}

async function keepPictures(ws: Workspace, { pictures }: Shared): Promise<{ images: JSONContent[]; missed: number }> {
  const images: JSONContent[] = [];
  let missed = 0;
  for (const { name, load } of pictures) {
    try {
      const { id } = await ws.backend.putAttachment(await load());
      images.push({ type: 'image', attrs: { attachment: id, alt: name } });
    } catch (e) {
      console.warn('Folio: a shared picture could not be added', e);
      missed++;
    }
  }
  return { images, missed };
}

export async function placeArrival(ws: Workspace, shared: Shared, place: ArrivalPlace): Promise<PlacedArrival> {
  const { images, missed } = await keepPictures(ws, shared);
  if (missed && !images.length && !shared.text.trim()) throw new Error('the pictures couldn’t be read');
  if (place.kind === 'new') {
    const { title, blocks } = newPageFrom(shared);
    const content = [...images, ...blocks];
    const pageId = await ws.createWithContent({ title, content: content.length ? { type: 'doc', content } : undefined });
    await ws.meta.flush();
    return { pageId, missed: missed + shared.skipped };
  }
  const pageId = place.kind === 'page' ? place.id : await ws.createDailyNote(today());
  const synced = await SyncedDoc.open(ws.backend, pageId);
  try {
    appendBlocks(synced.doc, [...images, ...textBlocks(shared)]);
    await synced.flush();
    if (synced.saveState === 'error') throw new Error('it couldn’t be saved');
  } finally {
    await synced.close();
  }
  return { pageId, missed: missed + shared.skipped };
}
