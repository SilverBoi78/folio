import { datePrefix } from './query';
import type { Property, PropValue, SelectOption } from './schema';

const DATE = new Intl.DateTimeFormat(undefined, { year: 'numeric', month: 'short', day: 'numeric', timeZone: 'UTC' });
const TIME = new Intl.DateTimeFormat(undefined, { dateStyle: 'medium', timeStyle: 'short' });

export function formatDate(value: PropValue): string {
  const date = datePrefix(value);
  return date ? DATE.format(new Date(`${date}T00:00:00Z`)) : '';
}

export function formatTime(ms: number): string {
  return TIME.format(new Date(ms));
}

export function formatNumber(value: PropValue): string {
  return typeof value === 'number' && Number.isFinite(value) ? String(value) : '';
}

export function selected(property: Property, value: PropValue): SelectOption[] {
  const ids = property.type === 'select' ? [value] : Array.isArray(value) ? value : [];
  const out: SelectOption[] = [];
  for (const id of ids) {
    const option = property.options.find((o) => o.id === id);
    if (option && !out.includes(option)) out.push(option);
  }
  return out;
}

export function textValue(value: PropValue): string {
  return typeof value === 'string' ? value : '';
}

export function href(url: string): string {
  const trimmed = url.trim();
  return /^[a-z][a-z0-9+.-]*:/i.test(trimmed) ? trimmed : `https://${trimmed}`;
}

export function parseNumber(text: string): number | null {
  const cleaned = text.trim().replace(/,/g, '');
  if (!cleaned) return null;
  const n = Number(cleaned);
  return Number.isFinite(n) ? n : null;
}

export function today(): string {
  const now = new Date();
  return new Date(now.getTime() - now.getTimezoneOffset() * 60_000).toISOString().slice(0, 10);
}
