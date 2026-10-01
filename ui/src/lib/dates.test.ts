import { describe, expect, it } from 'vitest';
import { addDays, dateChoices, daysBetween, dueLabel, dueState, isDate, longDate, monthGrid, today } from './dates';

const NOW = '2026-10-01';

describe('dates', () => {
  it('uses the local calendar day', () => {
    expect(today(new Date(2026, 9, 1, 23, 59))).toBe('2026-10-01');
    expect(today(new Date(2026, 9, 2, 0, 1))).toBe('2026-10-02');
  });

  it('checks and moves calendar dates', () => {
    expect(isDate('2024-02-29')).toBe(true);
    expect(isDate('2026-02-29')).toBe(false);
    expect(isDate('2026-4-03')).toBe(false);
    expect(addDays('2026-12-31', 1)).toBe('2027-01-01');
    expect(addDays('2026-03-01', -1)).toBe('2026-02-28');
    expect(daysBetween('2026-03-28', '2026-03-30')).toBe(2);
    expect(longDate(NOW)).toBe('Thursday, October 1, 2026');
  });

  it('labels due dates relative to today', () => {
    expect(dueLabel('2026-10-01', NOW)).toBe('Today');
    expect(dueLabel('2026-10-02', NOW)).toBe('Tomorrow');
    expect(dueLabel('2026-09-30', NOW)).toBe('Yesterday');
    expect(dueLabel('2026-10-05', NOW)).toBe('Monday');
    expect(dueLabel('2026-10-08', NOW)).toBe('Oct 8');
    expect(dueLabel('2027-01-08', NOW)).toBe('Jan 8, 2027');
    expect(dueState('2026-09-20', NOW)).toBe('overdue');
    expect(dueState(NOW, NOW)).toBe('today');
    expect(dueState('2026-10-07', NOW)).toBe('soon');
    expect(dueState('2026-10-08', NOW)).toBe('later');
  });

  it('suggests dates for what was typed after @', () => {
    const picks = (q: string) => dateChoices(q, NOW).map((c) => `${c.label}=${c.date}`);
    expect(picks('')).toEqual(['Today=2026-10-01', 'Tomorrow=2026-10-02', 'Next week=2026-10-05']);
    expect(picks('tom')).toEqual(['Tomorrow=2026-10-02']);
    expect(picks('thu')).toEqual(['Thursday=2026-10-08']);
    expect(picks('fri')).toEqual(['Friday=2026-10-02']);
    expect(picks('oct 20')).toEqual(['Tuesday, October 20, 2026=2026-10-20']);
    expect(picks('3 jan')).toEqual(['Sunday, January 3, 2027=2027-01-03']);
    expect(picks('sep 2 2025')).toEqual(['Tuesday, September 2, 2025=2025-09-02']);
    expect(picks('2026-12-24')).toEqual(['Thursday, December 24, 2026=2026-12-24']);
    expect(picks('in 3 days')).toEqual(['In 3 days=2026-10-04']);
    expect(picks('feb 30')).toEqual([]);
    expect(picks('zzz')).toEqual([]);
  });

  it('lays a month out in Monday-first weeks', () => {
    const grid = monthGrid(2026, 9);
    expect(grid).toHaveLength(42);
    expect(grid[0]).toBe('2026-09-28');
    expect(grid[3]).toBe('2026-10-01');
    expect(grid[41]).toBe('2026-11-08');
  });
});
