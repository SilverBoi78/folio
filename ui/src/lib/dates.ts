const MONTHS = ['January', 'February', 'March', 'April', 'May', 'June', 'July', 'August', 'September', 'October', 'November', 'December'];
const WEEKDAYS = ['Sunday', 'Monday', 'Tuesday', 'Wednesday', 'Thursday', 'Friday', 'Saturday'];
const ISO = /^(\d{4})-(\d{2})-(\d{2})$/;

export interface DateChoice {
  date: string;
  label: string;
  hint: string;
}

export type DueState = 'overdue' | 'today' | 'soon' | 'later';

export function isoDate(d: Date): string {
  const pad = (n: number) => String(n).padStart(2, '0');
  return `${String(d.getFullYear()).padStart(4, '0')}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}`;
}

export function today(now = new Date()): string {
  return isoDate(now);
}

export function parseDate(iso: string): Date | null {
  const m = ISO.exec(iso);
  if (!m) return null;
  const [y, mo, d] = [Number(m[1]), Number(m[2]) - 1, Number(m[3])];
  const date = new Date(y, mo, d);
  date.setFullYear(y);
  return date.getFullYear() === y && date.getMonth() === mo && date.getDate() === d ? date : null;
}

export function isDate(s: string): boolean {
  return parseDate(s) !== null;
}

export function addDays(iso: string, days: number): string {
  const d = parseDate(iso);
  if (!d) return iso;
  d.setDate(d.getDate() + days);
  return isoDate(d);
}

export function daysBetween(from: string, to: string): number {
  const a = parseDate(from);
  const b = parseDate(to);
  if (!a || !b) return 0;
  return Math.round((Date.UTC(b.getFullYear(), b.getMonth(), b.getDate()) - Date.UTC(a.getFullYear(), a.getMonth(), a.getDate())) / 86_400_000);
}

export function weekday(iso: string): number {
  return parseDate(iso)?.getDay() ?? 0;
}

export function monthName(month: number): string {
  return MONTHS[month];
}

export function weekdayName(day: number): string {
  return WEEKDAYS[day];
}

export function shortDate(iso: string, reference: string): string {
  const d = parseDate(iso);
  if (!d) return iso;
  const label = `${MONTHS[d.getMonth()].slice(0, 3)} ${d.getDate()}`;
  return iso.slice(0, 4) === reference.slice(0, 4) ? label : `${label}, ${d.getFullYear()}`;
}

export function longDate(iso: string): string {
  const d = parseDate(iso);
  if (!d) return iso;
  return `${WEEKDAYS[d.getDay()]}, ${MONTHS[d.getMonth()]} ${d.getDate()}, ${d.getFullYear()}`;
}

export function dueLabel(iso: string, now: string): string {
  const diff = daysBetween(now, iso);
  if (diff === 0) return 'Today';
  if (diff === 1) return 'Tomorrow';
  if (diff === -1) return 'Yesterday';
  if (diff > 1 && diff < 7) return WEEKDAYS[weekday(iso)];
  return shortDate(iso, now);
}

export function dueState(iso: string, now: string): DueState {
  const diff = daysBetween(now, iso);
  if (diff < 0) return 'overdue';
  if (diff === 0) return 'today';
  return diff < 7 ? 'soon' : 'later';
}

function nextWeekday(now: string, day: number): string {
  return addDays(now, (day - weekday(now) + 7) % 7 || 7);
}

function choice(date: string, label: string, now: string): DateChoice {
  return { date, label, hint: shortDate(date, now) };
}

function monthIndex(word: string): number {
  if (word.length < 3) return -1;
  return MONTHS.findIndex((m) => m.toLowerCase().startsWith(word));
}

function typedDates(query: string, now: string): DateChoice[] {
  const q = query.trim().toLowerCase().replace(/,/g, ' ').replace(/\s+/g, ' ');
  if (isDate(q)) return [choice(q, longDate(q), now)];
  const [y] = now.split('-').map(Number);
  const build = (month: number, day: number, year: number | null): DateChoice[] => {
    const exact = (yy: number) => `${String(yy).padStart(4, '0')}-${String(month + 1).padStart(2, '0')}-${String(day).padStart(2, '0')}`;
    let date = exact(year ?? y);
    if (!isDate(date)) return [];
    if (year === null && daysBetween(now, date) < 0) date = exact(y + 1);
    return isDate(date) ? [choice(date, longDate(date), now)] : [];
  };
  let m = /^([a-z]+) (\d{1,2})(?: (\d{4}))?$/.exec(q);
  if (m && monthIndex(m[1]) >= 0) return build(monthIndex(m[1]), Number(m[2]), m[3] ? Number(m[3]) : null);
  m = /^(\d{1,2}) ([a-z]+)(?: (\d{4}))?$/.exec(q);
  if (m && monthIndex(m[2]) >= 0) return build(monthIndex(m[2]), Number(m[1]), m[3] ? Number(m[3]) : null);
  m = /^in (\d{1,3}) (day|days|week|weeks)$/.exec(q);
  if (m) {
    const n = Number(m[1]) * (m[2].startsWith('week') ? 7 : 1);
    const date = addDays(now, n);
    return [choice(date, `In ${m[1]} ${m[2]}`, now)];
  }
  return [];
}

export function dateChoices(query: string, now: string): DateChoice[] {
  const q = query.trim().toLowerCase();
  const fixed: DateChoice[] = [
    choice(now, 'Today', now),
    choice(addDays(now, 1), 'Tomorrow', now),
    ...WEEKDAYS.map((name, day) => choice(nextWeekday(now, day), name, now)),
    choice(nextWeekday(now, 1), 'Next week', now),
  ];
  const typed = typedDates(q, now);
  if (!q) return [fixed[0], fixed[1], fixed[fixed.length - 1]];
  const words = (label: string) => label.toLowerCase().split(' ');
  const matching = fixed.filter((c) => words(c.label).some((w) => w.startsWith(q)) || c.label.toLowerCase().startsWith(q));
  const seen = new Set<string>();
  return [...typed, ...matching].filter((c) => {
    const key = `${c.date}|${c.label}`;
    if (seen.has(key)) return false;
    seen.add(key);
    return true;
  });
}

export function monthGrid(year: number, month: number): string[] {
  const first = new Date(year, month, 1);
  first.setFullYear(year);
  const start = new Date(first);
  start.setDate(1 - ((first.getDay() + 6) % 7));
  const days: string[] = [];
  for (let i = 0; i < 42; i++) {
    const d = new Date(start);
    d.setDate(start.getDate() + i);
    days.push(isoDate(d));
  }
  return days;
}
