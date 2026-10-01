import type { Filter, Op, Property, PropType, PropValue, Sort, View } from './schema';
import { TITLE } from './schema';

export interface DbRow {
  id: string;
  title: string;
  order: string;
  createdAt: number;
  editedAt: number;
  props: Record<string, PropValue>;
}

export interface PropSpec {
  type: PropType;
  options?: string[];
}

export interface Query {
  properties: Record<string, PropSpec>;
  filters: Filter[];
  sort: Sort | null;
  utcOffset: number;
}

export interface OpChoice {
  op: Op;
  label: string;
  needsValue: boolean;
}

const EMPTY: OpChoice[] = [
  { op: 'empty', label: 'is empty', needsValue: false },
  { op: 'notEmpty', label: 'is not empty', needsValue: false },
];
const TEXT: OpChoice[] = [
  { op: 'contains', label: 'contains', needsValue: true },
  { op: 'notContains', label: 'does not contain', needsValue: true },
  { op: 'is', label: 'is', needsValue: true },
  { op: 'isNot', label: 'is not', needsValue: true },
  ...EMPTY,
];
const NUMBER: OpChoice[] = [
  { op: 'is', label: '=', needsValue: true },
  { op: 'isNot', label: '≠', needsValue: true },
  { op: 'gt', label: '>', needsValue: true },
  { op: 'lt', label: '<', needsValue: true },
  { op: 'gte', label: '≥', needsValue: true },
  { op: 'lte', label: '≤', needsValue: true },
  ...EMPTY,
];
const DATE: OpChoice[] = [
  { op: 'is', label: 'is', needsValue: true },
  { op: 'lt', label: 'is before', needsValue: true },
  { op: 'gt', label: 'is after', needsValue: true },
  { op: 'lte', label: 'is on or before', needsValue: true },
  { op: 'gte', label: 'is on or after', needsValue: true },
];

export const OPS: Record<PropType, OpChoice[]> = {
  title: TEXT,
  text: TEXT,
  url: TEXT,
  number: NUMBER,
  select: [{ op: 'is', label: 'is', needsValue: true }, { op: 'isNot', label: 'is not', needsValue: true }, ...EMPTY],
  multiSelect: [
    { op: 'contains', label: 'has', needsValue: true },
    { op: 'notContains', label: 'does not have', needsValue: true },
    ...EMPTY,
  ],
  date: [...DATE, ...EMPTY],
  created: DATE,
  edited: DATE,
  checkbox: [{ op: 'is', label: 'is', needsValue: true }],
};

export function buildQuery(properties: Property[], view: View, utcOffset = -new Date().getTimezoneOffset()): Query {
  const specs: Record<string, PropSpec> = { [TITLE]: { type: 'title' } };
  for (const p of properties) specs[p.id] = { type: p.type, options: p.options.map((o) => o.id) };
  return {
    properties: specs,
    filters: view.filters.filter((f) => f.property in specs),
    sort: view.sort && view.sort.property in specs ? view.sort : null,
    utcOffset,
  };
}

type Cell =
  | { kind: 'empty' }
  | { kind: 'text'; v: string }
  | { kind: 'number'; v: number }
  | { kind: 'options'; v: number[] }
  | { kind: 'date'; v: string }
  | { kind: 'bool'; v: boolean }
  | { kind: 'time'; v: number; date: string };

const EMPTY_CELL: Cell = { kind: 'empty' };

export function datePrefix(value: unknown): string | null {
  if (typeof value !== 'string') return null;
  const date = value.slice(0, 10);
  return /^\d{4}-\d{2}-\d{2}$/.test(date) ? date : null;
}

export function localDate(ms: number, utcOffset: number): string {
  return new Date(ms + utcOffset * 60_000).toISOString().slice(0, 10);
}

function textCell(s: string): Cell {
  return s.trim() ? { kind: 'text', v: s.toLowerCase() } : EMPTY_CELL;
}

function cellOf(row: DbRow, key: string, spec: PropSpec, utcOffset: number): Cell {
  const raw = row.props[key] ?? null;
  const position = (id: unknown) => (typeof id === 'string' ? (spec.options ?? []).indexOf(id) : -1);
  switch (spec.type) {
    case 'title':
      return textCell(row.title);
    case 'text':
    case 'url':
      return typeof raw === 'string' ? textCell(raw) : EMPTY_CELL;
    case 'number':
      return typeof raw === 'number' && Number.isFinite(raw) ? { kind: 'number', v: raw } : EMPTY_CELL;
    case 'select': {
      const at = position(raw);
      return at >= 0 ? { kind: 'options', v: [at] } : EMPTY_CELL;
    }
    case 'multiSelect': {
      const list = Array.isArray(raw) ? raw.map(position).filter((p) => p >= 0) : [];
      return list.length ? { kind: 'options', v: list } : EMPTY_CELL;
    }
    case 'date': {
      const date = datePrefix(raw);
      return date ? { kind: 'date', v: date } : EMPTY_CELL;
    }
    case 'checkbox':
      return { kind: 'bool', v: raw === true };
    case 'created':
      return { kind: 'time', v: row.createdAt, date: localDate(row.createdAt, utcOffset) };
    case 'edited': {
      const ms = Math.max(row.editedAt, row.createdAt);
      return { kind: 'time', v: ms, date: localDate(ms, utcOffset) };
    }
  }
}

function compare(diff: number, op: Op): boolean {
  switch (op) {
    case 'is':
      return diff === 0;
    case 'isNot':
      return diff !== 0;
    case 'gt':
      return diff > 0;
    case 'gte':
      return diff >= 0;
    case 'lt':
      return diff < 0;
    case 'lte':
      return diff <= 0;
    default:
      return true;
  }
}

function matches(cell: Cell, filter: Filter, spec: PropSpec): boolean {
  const { op, value } = filter;
  if (op === 'empty') return cell.kind === 'empty';
  if (op === 'notEmpty') return cell.kind !== 'empty';
  switch (spec.type) {
    case 'title':
    case 'text':
    case 'url': {
      if (typeof value !== 'string' || !value) return true;
      const wanted = value.toLowerCase();
      const text = cell.kind === 'text' ? cell.v : '';
      if (op === 'is') return text === wanted;
      if (op === 'isNot') return text !== wanted;
      if (op === 'contains') return text.includes(wanted);
      if (op === 'notContains') return !text.includes(wanted);
      return true;
    }
    case 'number': {
      if (typeof value !== 'number' || !Number.isFinite(value)) return true;
      if (cell.kind !== 'number') return op === 'isNot';
      return compare(cell.v - value, op);
    }
    case 'select':
    case 'multiSelect': {
      const wanted = typeof value === 'string' ? (spec.options ?? []).indexOf(value) : -1;
      if (wanted < 0) return true;
      const has = cell.kind === 'options' && cell.v.includes(wanted);
      if (op === 'is' || op === 'contains') return has;
      if (op === 'isNot' || op === 'notContains') return !has;
      return true;
    }
    case 'date':
    case 'created':
    case 'edited': {
      const wanted = datePrefix(value);
      if (!wanted) return true;
      const date = cell.kind === 'date' ? cell.v : cell.kind === 'time' ? cell.date : null;
      if (date === null) return op === 'isNot';
      return compare(cmpStr(date, wanted), op);
    }
    case 'checkbox': {
      if (typeof value !== 'boolean') return true;
      const checked = cell.kind === 'bool' && cell.v;
      if (op === 'is') return checked === value;
      if (op === 'isNot') return checked !== value;
      return true;
    }
  }
}

export function cmpStr(a: string, b: string): number {
  if (a === b) return 0;
  const n = Math.min(a.length, b.length);
  for (let i = 0; i < n; ) {
    const ca = a.codePointAt(i) ?? 0;
    const cb = b.codePointAt(i) ?? 0;
    if (ca !== cb) return ca < cb ? -1 : 1;
    i += ca > 0xffff ? 2 : 1;
  }
  return a.length < b.length ? -1 : 1;
}

function cmpCells(a: Cell, b: Cell): number {
  if (a.kind === 'text' && b.kind === 'text') return cmpStr(a.v, b.v);
  if (a.kind === 'date' && b.kind === 'date') return cmpStr(a.v, b.v);
  if (a.kind === 'number' && b.kind === 'number') return a.v - b.v;
  if (a.kind === 'time' && b.kind === 'time') return a.v - b.v;
  if (a.kind === 'bool' && b.kind === 'bool') return Number(a.v) - Number(b.v);
  if (a.kind === 'options' && b.kind === 'options') {
    for (let i = 0; i < Math.min(a.v.length, b.v.length); i++) if (a.v[i] !== b.v[i]) return a.v[i] - b.v[i];
    return a.v.length - b.v.length;
  }
  return 0;
}

export function treeOrder(a: DbRow, b: DbRow): number {
  return cmpStr(a.order, b.order) || cmpStr(a.id, b.id);
}

export function applyQuery(rows: DbRow[], query: Query): DbRow[] {
  const offset = query.utcOffset;
  const kept = rows.filter((row) =>
    query.filters.every((f) => {
      const spec = query.properties[f.property];
      return !spec || matches(cellOf(row, f.property, spec, offset), f, spec);
    }),
  );
  const sort = query.sort;
  const spec = sort ? query.properties[sort.property] : undefined;
  if (!sort || !spec) return kept.sort(treeOrder);
  return kept
    .map((row) => ({ row, cell: cellOf(row, sort.property, spec, offset) }))
    .sort((x, y) => {
      const ex = x.cell.kind === 'empty';
      const ey = y.cell.kind === 'empty';
      const byValue = ex && ey ? 0 : ex ? 1 : ey ? -1 : sort.descending ? cmpCells(y.cell, x.cell) : cmpCells(x.cell, y.cell);
      return byValue || treeOrder(x.row, y.row);
    })
    .map(({ row }) => row);
}
