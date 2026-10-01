import type { PageMeta } from '../workspace/pages';
import { fuzzyMatch } from './fuzzy';

export interface RankedPage {
  page: PageMeta;
  score: number;
  indices: number[];
}

const RECENT_BONUS = 40;

export function rankPages(
  pages: PageMeta[],
  query: string,
  recent: string[],
  limit: number,
  title: (page: PageMeta) => string,
): RankedPage[] {
  const recency = new Map(recent.map((id, i) => [id, i]));
  const bonus = (id: string) => {
    const at = recency.get(id);
    return at === undefined ? 0 : RECENT_BONUS - Math.min(at, RECENT_BONUS);
  };
  if (!query.trim()) {
    return [...pages]
      .sort((a, b) => {
        const ra = recency.get(a.id) ?? Infinity;
        const rb = recency.get(b.id) ?? Infinity;
        return ra - rb || b.createdAt - a.createdAt || (a.id < b.id ? -1 : 1);
      })
      .slice(0, limit)
      .map((page) => ({ page, score: 0, indices: [] }));
  }
  const ranked: RankedPage[] = [];
  for (const page of pages) {
    const match = fuzzyMatch(query, title(page));
    if (match) ranked.push({ page, score: match.score + bonus(page.id), indices: match.indices });
  }
  return ranked.sort((a, b) => b.score - a.score || (a.page.id < b.page.id ? -1 : 1)).slice(0, limit);
}
