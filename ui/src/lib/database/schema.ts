import { generateKeyBetween } from 'fractional-indexing';
import * as Y from 'yjs';

export type PropType =
  | 'title'
  | 'text'
  | 'number'
  | 'select'
  | 'multiSelect'
  | 'date'
  | 'checkbox'
  | 'url'
  | 'created'
  | 'edited';

export type OptionColor = 'gray' | 'blue' | 'green' | 'amber' | 'rose';

export type PropValue = string | number | boolean | string[] | null;

export interface SelectOption {
  id: string;
  name: string;
  color: OptionColor;
}

export interface Property {
  id: string;
  name: string;
  type: PropType;
  order: string;
  options: SelectOption[];
}

export type ViewType = 'table' | 'board';

export type Op = 'is' | 'isNot' | 'contains' | 'notContains' | 'gt' | 'gte' | 'lt' | 'lte' | 'empty' | 'notEmpty';

export interface Filter {
  property: string;
  op: Op;
  value?: PropValue;
}

export interface Sort {
  property: string;
  descending: boolean;
}

export interface View {
  id: string;
  name: string;
  type: ViewType;
  filters: Filter[];
  sort: Sort | null;
  hidden: string[];
  widths: Record<string, number>;
  groupBy: string | null;
}

export const TITLE = 'title';

export const TITLE_PROPERTY: Property = { id: TITLE, name: 'Name', type: 'title', order: '', options: [] };

export const COLORS: OptionColor[] = ['gray', 'blue', 'green', 'amber', 'rose'];

export const TYPES: { type: Exclude<PropType, 'title'>; label: string }[] = [
  { type: 'text', label: 'Text' },
  { type: 'number', label: 'Number' },
  { type: 'select', label: 'Select' },
  { type: 'multiSelect', label: 'Multi-select' },
  { type: 'date', label: 'Date' },
  { type: 'checkbox', label: 'Checkbox' },
  { type: 'url', label: 'Link' },
  { type: 'created', label: 'Created time' },
  { type: 'edited', label: 'Edited time' },
];

const TYPE_NAMES = new Set<string>(['title', ...TYPES.map((t) => t.type)]);
const VIEW_FIELDS = ['name', 'type', 'filters', 'sort', 'hidden', 'widths', 'groupBy'] as const;

export function typeLabel(type: PropType): string {
  return type === 'title' ? 'Title' : (TYPES.find((t) => t.type === type)?.label ?? type);
}

export function newId(): string {
  return crypto.randomUUID().replace(/-/g, '').slice(0, 10);
}

export function schemaMap(doc: Y.Doc): Y.Map<Y.Map<unknown>> {
  return doc.getMap('schema');
}

export function viewsArray(doc: Y.Doc): Y.Array<Y.Map<unknown>> {
  return doc.getArray('views');
}

export function readProperties(doc: Y.Doc): Property[] {
  const out: Property[] = [];
  for (const [id, entry] of schemaMap(doc)) {
    if (!(entry instanceof Y.Map)) continue;
    const type = entry.get('type');
    if (typeof type !== 'string' || !TYPE_NAMES.has(type) || type === 'title') continue;
    const options = entry.get('options');
    out.push({
      id,
      name: str(entry.get('name')),
      type: type as PropType,
      order: str(entry.get('order')),
      options: options instanceof Y.Array ? readOptions(options) : [],
    });
  }
  return out.sort((a, b) => (a.order < b.order ? -1 : a.order > b.order ? 1 : a.id < b.id ? -1 : 1));
}

function readOptions(options: Y.Array<unknown>): SelectOption[] {
  const out: SelectOption[] = [];
  for (const o of options) {
    if (!(o instanceof Y.Map) || typeof o.get('id') !== 'string') continue;
    const color = o.get('color');
    out.push({
      id: o.get('id') as string,
      name: str(o.get('name')),
      color: COLORS.includes(color as OptionColor) ? (color as OptionColor) : 'gray',
    });
  }
  return out;
}

export function readViews(doc: Y.Doc): View[] {
  const out: View[] = [];
  for (const v of viewsArray(doc)) {
    if (!(v instanceof Y.Map) || typeof v.get('id') !== 'string') continue;
    const sort = v.get('sort') as Sort | null | undefined;
    out.push({
      id: v.get('id') as string,
      name: str(v.get('name')),
      type: v.get('type') === 'board' ? 'board' : 'table',
      filters: Array.isArray(v.get('filters')) ? (v.get('filters') as Filter[]) : [],
      sort: sort && typeof sort.property === 'string' ? { property: sort.property, descending: !!sort.descending } : null,
      hidden: Array.isArray(v.get('hidden')) ? (v.get('hidden') as string[]) : [],
      widths: isRecord(v.get('widths')) ? (v.get('widths') as Record<string, number>) : {},
      groupBy: typeof v.get('groupBy') === 'string' ? (v.get('groupBy') as string) : null,
    });
  }
  return out;
}

export function initDatabase(doc: Y.Doc) {
  doc.transact(() => {
    if (schemaMap(doc).size === 0) {
      addProperty(doc, 'select', 'Status', ['Not started', 'In progress', 'Done']);
      addProperty(doc, 'multiSelect', 'Tags');
    }
    if (viewsArray(doc).length === 0) addView(doc, 'table');
  });
}

export function addProperty(doc: Y.Doc, type: Exclude<PropType, 'title'>, name?: string, options: string[] = []): string {
  const id = newId();
  doc.transact(() => {
    const props = readProperties(doc);
    const entry = new Y.Map<unknown>();
    schemaMap(doc).set(id, entry);
    entry.set('name', name ?? uniqueName(props, typeLabel(type)));
    entry.set('type', type);
    entry.set('order', generateKeyBetween(props.at(-1)?.order || null, null));
    const list = new Y.Array<Y.Map<unknown>>();
    entry.set('options', list);
    options.forEach((o, i) => list.push([optionMap(o, COLORS[i % COLORS.length])]));
  });
  return id;
}

function uniqueName(props: Property[], base: string): string {
  const taken = new Set(props.map((p) => p.name.trim().toLowerCase()));
  if (!taken.has(base.toLowerCase())) return base;
  let n = 2;
  while (taken.has(`${base} ${n}`.toLowerCase())) n++;
  return `${base} ${n}`;
}

function optionMap(name: string, color: OptionColor, id = newId()): Y.Map<unknown> {
  const m = new Y.Map<unknown>();
  m.set('id', id);
  m.set('name', name);
  m.set('color', color);
  return m;
}

function entryOf(doc: Y.Doc, id: string): Y.Map<unknown> | undefined {
  const entry = schemaMap(doc).get(id);
  return entry instanceof Y.Map ? entry : undefined;
}

export function renameProperty(doc: Y.Doc, id: string, name: string) {
  const entry = entryOf(doc, id);
  if (entry && entry.get('name') !== name) entry.set('name', name);
}

export function setPropertyType(doc: Y.Doc, id: string, type: Exclude<PropType, 'title'>) {
  entryOf(doc, id)?.set('type', type);
}

export function deleteProperty(doc: Y.Doc, id: string) {
  doc.transact(() => {
    schemaMap(doc).delete(id);
    for (const view of readViews(doc)) {
      const patch: Partial<View> = {};
      if (view.filters.some((f) => f.property === id)) patch.filters = view.filters.filter((f) => f.property !== id);
      if (view.sort?.property === id) patch.sort = null;
      if (view.hidden.includes(id)) patch.hidden = view.hidden.filter((h) => h !== id);
      if (view.groupBy === id) patch.groupBy = null;
      if (Object.keys(patch).length) updateView(doc, view.id, patch);
    }
  });
}

export function moveProperty(doc: Y.Doc, id: string, step: -1 | 1) {
  const props = readProperties(doc);
  const at = props.findIndex((p) => p.id === id);
  const target = at + step;
  if (at < 0 || target < 0 || target >= props.length) return;
  const rest = props.filter((p) => p.id !== id);
  const before = rest[target - 1]?.order || null;
  const after = rest[target]?.order || null;
  const order = before !== null && after !== null && before >= after ? null : generateKeyBetween(before, after);
  doc.transact(() => {
    if (order) {
      entryOf(doc, id)?.set('order', order);
      return;
    }
    const keys: string[] = [];
    let last: string | null = null;
    for (let i = 0; i <= rest.length; i++) keys.push((last = generateKeyBetween(last, null)));
    const ordered = [...rest.slice(0, target), props[at], ...rest.slice(target)];
    ordered.forEach((p, i) => entryOf(doc, p.id)?.set('order', keys[i]));
  });
}

function optionsOf(doc: Y.Doc, propId: string): Y.Array<Y.Map<unknown>> | undefined {
  const options = entryOf(doc, propId)?.get('options');
  return options instanceof Y.Array ? (options as Y.Array<Y.Map<unknown>>) : undefined;
}

export function addOption(doc: Y.Doc, propId: string, name: string): string | null {
  const entry = entryOf(doc, propId);
  if (!entry) return null;
  const id = newId();
  doc.transact(() => {
    let options = optionsOf(doc, propId);
    if (!options) {
      options = new Y.Array<Y.Map<unknown>>();
      entry.set('options', options);
    }
    options.push([optionMap(name, COLORS[(options.length + 1) % COLORS.length], id)]);
  });
  return id;
}

export function updateOption(doc: Y.Doc, propId: string, optionId: string, patch: { name?: string; color?: OptionColor }) {
  const option = optionsOf(doc, propId)
    ?.toArray()
    .find((o) => o.get('id') === optionId);
  if (!option) return;
  doc.transact(() => {
    if (patch.name !== undefined) option.set('name', patch.name);
    if (patch.color !== undefined) option.set('color', patch.color);
  });
}

export function deleteOption(doc: Y.Doc, propId: string, optionId: string) {
  const options = optionsOf(doc, propId);
  const at = options?.toArray().findIndex((o) => o.get('id') === optionId) ?? -1;
  if (options && at >= 0) options.delete(at, 1);
}

export function addView(doc: Y.Doc, type: ViewType, name?: string): string {
  const id = newId();
  doc.transact(() => {
    const views = readViews(doc);
    const props = readProperties(doc);
    const base = type === 'board' ? 'Board' : 'Table';
    const taken = new Set(views.map((v) => v.name));
    let label = name ?? base;
    for (let n = 2; !name && taken.has(label); n++) label = `${base} ${n}`;
    const view = new Y.Map<unknown>();
    viewsArray(doc).push([view]);
    view.set('id', id);
    view.set('name', label);
    view.set('type', type);
    view.set('filters', []);
    view.set('sort', null);
    view.set('hidden', []);
    view.set('widths', {});
    view.set('groupBy', type === 'board' ? (props.find((p) => p.type === 'select')?.id ?? null) : null);
  });
  return id;
}

export function updateView(doc: Y.Doc, id: string, patch: Partial<Omit<View, 'id'>>) {
  const view = viewsArray(doc)
    .toArray()
    .find((v) => v.get('id') === id);
  if (!view) return;
  doc.transact(() => {
    for (const key of VIEW_FIELDS) {
      if (key in patch) view.set(key, patch[key] as unknown);
    }
  });
}

export function deleteView(doc: Y.Doc, id: string) {
  const views = viewsArray(doc);
  const at = views.toArray().findIndex((v) => v.get('id') === id);
  if (at >= 0 && views.length > 1) views.delete(at, 1);
}

export function rowProps(doc: Y.Doc): Y.Map<unknown> {
  return doc.getMap('props');
}

function str(v: unknown): string {
  return typeof v === 'string' ? v : '';
}

function isRecord(v: unknown): v is Record<string, unknown> {
  return typeof v === 'object' && v !== null && !Array.isArray(v);
}
