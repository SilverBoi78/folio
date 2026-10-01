/// <reference types="node" />
import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { describe, expect, it } from 'vitest';
import { applyQuery, buildQuery, type DbRow, type PropSpec } from './query';
import type { Filter, Property, Sort, View } from './schema';

interface Fixture {
  properties: Record<string, PropSpec>;
  rows: DbRow[];
  cases: { name: string; query: { filters?: Filter[]; sort?: Partial<Sort>; utcOffset?: number }; expected: string[] }[];
}

const fixture = JSON.parse(
  readFileSync(resolve(process.cwd(), '../crates/core/fixtures/query.json'), 'utf8'),
) as Fixture;

describe('database queries', () => {
  for (const c of fixture.cases) {
    it(c.name, () => {
      const rows = applyQuery(structuredClone(fixture.rows), {
        properties: fixture.properties,
        filters: c.query.filters ?? [],
        sort: c.query.sort ? { property: c.query.sort.property ?? '', descending: !!c.query.sort.descending } : null,
        utcOffset: c.query.utcOffset ?? 0,
      });
      expect(rows.map((r) => r.id)).toEqual(c.expected);
    });
  }

  it('builds a query that leaves out deleted properties', () => {
    const props: Property[] = [
      { id: 'st', name: 'Status', type: 'select', order: 'a0', options: [{ id: 'o1', name: 'Done', color: 'green' }] },
    ];
    const view: View = {
      id: 'v',
      name: 'Table',
      type: 'table',
      filters: [
        { property: 'st', op: 'is', value: 'o1' },
        { property: 'gone', op: 'empty' },
      ],
      sort: { property: 'gone', descending: true },
      hidden: [],
      widths: {},
      groupBy: null,
    };
    expect(buildQuery(props, view, 90)).toEqual({
      properties: { title: { type: 'title' }, st: { type: 'select', options: ['o1'] } },
      filters: [{ property: 'st', op: 'is', value: 'o1' }],
      sort: null,
      utcOffset: 90,
    });
  });
});
