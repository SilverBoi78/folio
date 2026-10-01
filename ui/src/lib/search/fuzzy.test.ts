import { describe, expect, it } from 'vitest';
import type { PageMeta } from '../workspace/pages';
import { fuzzyMatch, highlightIndices, highlightTerms } from './fuzzy';
import { rankPages } from './pageSearch';

const page = (id: string, title: string, createdAt = 0): PageMeta => ({
  id,
  title,
  icon: '',
  parentId: null,
  order: 'a0',
  kind: 'page',
  createdAt,
  trashedAt: null,
});

describe('fuzzy matching', () => {
  it('prefers prefixes, then word starts, then scattered letters', () => {
    const score = (q: string, t: string) => fuzzyMatch(q, t)?.score ?? -Infinity;
    expect(score('back', 'Backup plan')).toBeGreaterThan(score('back', 'Garden backyard'));
    expect(score('plan', 'Backup plan')).toBeGreaterThan(score('pln', 'Backup plan'));
    expect(fuzzyMatch('bkp', 'Backup plan')?.indices).toEqual([0, 3, 5]);
    expect(fuzzyMatch('xyz', 'Backup plan')).toBeNull();
  });

  it('ignores case and accents', () => {
    expect(fuzzyMatch('cafe', 'Café notes')?.indices).toEqual([0, 1, 2, 3]);
    expect(highlightIndices('Café', [0, 1])).toEqual([
      { text: 'Ca', hit: true },
      { text: 'fé', hit: false },
    ]);
  });

  it('highlights whole-word prefixes for search terms', () => {
    expect(highlightTerms('Backup the garden', 'gar back')).toEqual([
      { text: 'Back', hit: true },
      { text: 'up the ', hit: false },
      { text: 'gar', hit: true },
      { text: 'den', hit: false },
    ]);
  });
});

describe('page ranking', () => {
  const pages = [page('a', 'Alpha', 1), page('b', 'Beta', 2), page('c', 'Alphabet soup', 3)];
  const title = (p: PageMeta) => p.title;

  it('lists recent pages first when there is no query', () => {
    expect(rankPages(pages, '', ['b'], 10, title).map((r) => r.page.id)).toEqual(['b', 'c', 'a']);
  });

  it('boosts recently opened pages among similar matches', () => {
    expect(rankPages(pages, 'alp', [], 10, title).map((r) => r.page.id)).toEqual(['a', 'c']);
    expect(rankPages(pages, 'alp', ['c'], 10, title)[0].page.id).toBe('c');
    expect(rankPages(pages, 'alp', [], 1, title)).toHaveLength(1);
  });
});
