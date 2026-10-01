import { getSchema, type JSONContent } from '@tiptap/core';
import type { Schema } from '@tiptap/pm/model';
import { prosemirrorJSONToYXmlFragment, yXmlFragmentToProsemirrorJSON } from '@tiptap/y-tiptap';
import * as Y from 'yjs';
import { today } from '../dates';
import { schemaExtensions } from '../editor/extensions';

export interface TemplateVars {
  date: string;
  time: string;
  title: string;
}

export const VARIABLES = ['date', 'time', 'title'] as const;
const VARIABLE = /\{\{\s*(date|time|title)\s*\}\}/gi;

let schema: Schema | null = null;

export function editorSchema(): Schema {
  schema ??= getSchema(schemaExtensions());
  return schema;
}

export function templateVars(now: Date, title: string, date = today(now)): TemplateVars {
  const pad = (n: number) => String(n).padStart(2, '0');
  return { date, time: `${pad(now.getHours())}:${pad(now.getMinutes())}`, title };
}

export function fillVariables(text: string, vars: TemplateVars): string {
  return text.replace(VARIABLE, (_, name: string) => vars[name.toLowerCase() as keyof TemplateVars]);
}

export function variableRanges(text: string): { from: number; to: number }[] {
  return [...text.matchAll(VARIABLE)].map((m) => ({ from: m.index, to: m.index + m[0].length }));
}

export function transformContent(node: JSONContent, vars: TemplateVars, ids: Map<string, string>): JSONContent {
  const out: JSONContent = { ...node };
  if (out.type === 'text' && typeof out.text === 'string') out.text = fillVariables(out.text, vars);
  if (out.attrs) {
    const attrs = { ...out.attrs };
    for (const key of ['pageId', 'databaseId']) {
      const id = attrs[key];
      if (typeof id === 'string' && ids.has(id)) attrs[key] = ids.get(id);
    }
    out.attrs = attrs;
  }
  if (out.content) {
    out.content = out.content
      .map((child) => transformContent(child, vars, ids))
      .filter((child) => child.type !== 'text' || !!child.text);
  }
  return out;
}

export function readContent(doc: Y.Doc): JSONContent | null {
  if (!doc.share.has('content')) return null;
  return yXmlFragmentToProsemirrorJSON(doc.getXmlFragment('content')) as JSONContent;
}

export function writeContent(doc: Y.Doc, content: JSONContent) {
  prosemirrorJSONToYXmlFragment(editorSchema(), content, doc.getXmlFragment('content'));
}

export function copyPageDoc(src: Y.Doc, vars: TemplateVars, ids: Map<string, string>): Y.Doc {
  const doc = new Y.Doc();
  const content = readContent(src);
  if (content) writeContent(doc, transformContent(content, vars, ids));
  doc.transact(() => {
    if (src.share.has('props')) {
      const props = doc.getMap('props');
      for (const [key, value] of src.getMap('props')) props.set(key, value instanceof Y.AbstractType ? value.clone() : value);
    }
    if (src.share.has('schema')) {
      const schemaMap = doc.getMap('schema');
      for (const [key, value] of src.getMap('schema')) {
        schemaMap.set(key, value instanceof Y.AbstractType ? value.clone() : value);
      }
    }
    if (src.share.has('views')) {
      doc.getArray('views').push(src.getArray('views').toArray().map((v) => (v instanceof Y.AbstractType ? v.clone() : v)));
    }
  });
  return doc;
}
