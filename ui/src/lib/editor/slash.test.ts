import { describe, expect, it } from 'vitest';
import { filterSlashItems, slashItems } from './slash';

const items = slashItems({ pickImage: () => {}, createDatabase: async () => null });
const ids = (q: string) => filterSlashItems(items, q).map((i) => i.id);

describe('slash menu filtering', () => {
  it('shows everything for an empty query', () => {
    expect(ids('')).toHaveLength(items.length);
  });

  it('ranks title prefixes first, then words, then keywords', () => {
    expect(ids('head')).toEqual(['h1', 'h2', 'h3']);
    expect(ids('list')).toEqual(['bullet', 'numbered', 'check']);
    expect(ids('todo')).toEqual(['check']);
    expect(ids('h2')).toEqual(['h2']);
    expect(ids('co')).toEqual(['code', 'toggle', 'table']);
    expect(ids('table')).toEqual(['table', 'database']);
    expect(ids('kanban')).toEqual(['database']);
  });

  it('returns nothing for unknown words', () => {
    expect(ids('zzz')).toEqual([]);
  });
});
