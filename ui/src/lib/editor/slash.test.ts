import { describe, expect, it } from 'vitest';
import { filterSlashItems, slashItems, templateItems } from './slash';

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

  it('lists templates after the blocks, found by name or by "template"', () => {
    const ctx = {
      pickImage: () => {},
      createDatabase: async () => null,
      templates: () => [
        { id: 'm', title: 'Meeting notes' },
        { id: 'w', title: 'Weekly review' },
      ],
    };
    const all = [...slashItems(ctx), ...templateItems(ctx)];
    const find = (q: string) => filterSlashItems(all, q).map((i) => i.id);
    expect(find('meet')).toEqual(['template:m']);
    expect(find('templ')).toEqual(['template:m', 'template:w']);
    expect(find('week')).toEqual(['template:w']);
  });

  it('returns nothing for unknown words', () => {
    expect(ids('zzz')).toEqual([]);
  });
});
