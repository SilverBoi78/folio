import { isDate } from '../dates';
import { compareSiblings, isTrashed, type PageMeta } from './pages';

export const JOURNAL_TITLE = 'Journal';
export const JOURNAL_ICON = '📓';

export function liveJournal(byId: Map<string, PageMeta>, journalId: string | null): string | null {
  return journalId && byId.has(journalId) && !isTrashed(byId, journalId) ? journalId : null;
}

export function dailyNotes(pages: PageMeta[], byId: Map<string, PageMeta>, journalId: string | null): Map<string, string> {
  const notes = new Map<string, string>();
  if (!journalId) return notes;
  const children = pages.filter((p) => p.parentId === journalId && !isTrashed(byId, p.id)).sort(compareSiblings);
  for (const p of children) {
    const title = p.title.trim();
    if (isDate(title) && !notes.has(title)) notes.set(title, p.id);
  }
  return notes;
}

export function dailyNoteDate(byId: Map<string, PageMeta>, journalId: string | null, id: string): string | null {
  const page = byId.get(id);
  if (!page || !journalId || page.parentId !== journalId) return null;
  const title = page.title.trim();
  return isDate(title) ? title : null;
}

export function newestFirstIndex(pages: PageMeta[], byId: Map<string, PageMeta>, journalId: string, date: string): number {
  const siblings = pages.filter((p) => p.parentId === journalId && !isTrashed(byId, p.id)).sort(compareSiblings);
  const at = siblings.findIndex((p) => isDate(p.title.trim()) && p.title.trim() < date);
  return at === -1 ? siblings.length : at;
}

export function adjacentNote(notes: Map<string, string>, date: string, step: -1 | 1): string | null {
  const dates = [...notes.keys()].sort();
  if (step < 0) return dates.filter((d) => d < date).pop() ?? null;
  return dates.find((d) => d > date) ?? null;
}
