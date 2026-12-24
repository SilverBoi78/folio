import { describe, expect, it } from 'vitest';
import { pagePlace, Tabs } from './tabs.svelte';

const all = () => true;
const pages = (tabs: Tabs) => tabs.list.map((t) => t.place.page);

describe('moving through history', () => {
  it('goes back and forward, and forgets the way forward after a new turn', () => {
    const tabs = new Tabs([pagePlace('a')]);
    tabs.go(pagePlace('b'));
    tabs.go(pagePlace('c'));
    expect(tabs.travel('back', all)).toBe(true);
    expect(tabs.travel('back', all)).toBe(true);
    expect(tabs.place.page).toBe('a');
    expect(tabs.travel('back', all)).toBe(false);
    tabs.travel('forward', all);
    expect(tabs.place.page).toBe('b');
    tabs.go(pagePlace('d'));
    expect(tabs.canGo('forward', all)).toBe(false);
    tabs.travel('back', all);
    expect(tabs.place.page).toBe('b');
  });

  it('skips pages that no longer exist', () => {
    const tabs = new Tabs([pagePlace('a')]);
    tabs.go(pagePlace('gone'));
    tabs.go(pagePlace('c'));
    const usable = (p: { page: string | null }) => p.page !== 'gone';
    tabs.travel('back', usable);
    expect(tabs.place.page).toBe('a');
    expect(tabs.canGo('back', usable)).toBe(false);
  });

  it('does not record opening the page that is already open, or each letter of a search', () => {
    const tabs = new Tabs([pagePlace('a')]);
    tabs.go(pagePlace('a'));
    expect(tabs.canGo('back', all)).toBe(false);
    tabs.go({ page: 'a', search: '', tasks: false });
    tabs.amend({ page: 'a', search: 'gar', tasks: false });
    tabs.travel('back', all);
    expect(tabs.place).toEqual(pagePlace('a'));
  });
});

describe('tabs', () => {
  it('opens next to the current tab, in front or behind it', () => {
    const tabs = new Tabs([pagePlace('a'), pagePlace('z')]);
    tabs.add(pagePlace('b'), false);
    expect(pages(tabs)).toEqual(['a', 'b', 'z']);
    expect(tabs.place.page).toBe('a');
    tabs.add(pagePlace('c'));
    expect(tabs.place.page).toBe('c');
  });

  it('keeps separate history in each tab', () => {
    const tabs = new Tabs([pagePlace('a')]);
    tabs.go(pagePlace('b'));
    tabs.add(pagePlace('x'));
    expect(tabs.canGo('back', all)).toBe(false);
    tabs.step(-1);
    expect(tabs.canGo('back', all)).toBe(true);
  });

  it('shows a neighbour after closing, and an empty tab after closing the last one', () => {
    const tabs = new Tabs([pagePlace('a'), pagePlace('b'), pagePlace('c')], 1);
    tabs.close(tabs.activeId);
    expect(tabs.place.page).toBe('c');
    tabs.close(tabs.activeId);
    expect(tabs.place.page).toBe('a');
    tabs.close(tabs.activeId);
    expect(pages(tabs)).toEqual([null]);
  });

  it('reopens the last closed tab whose page still exists', () => {
    const tabs = new Tabs([pagePlace('a'), pagePlace('b'), pagePlace('gone')]);
    tabs.close(tabs.list[1].id);
    tabs.close(tabs.list[1].id);
    expect(tabs.reopen((p) => p.page !== 'gone')).toBe(true);
    expect(pages(tabs)).toEqual(['a', 'b']);
    expect(tabs.reopen(all)).toBe(false);
  });

  it('wraps around, moves, and closes tabs whose page was deleted', () => {
    const tabs = new Tabs([pagePlace('a'), pagePlace('b'), pagePlace('c')]);
    tabs.step(-1);
    expect(tabs.place.page).toBe('c');
    tabs.move(tabs.activeId, 0);
    expect(pages(tabs)).toEqual(['c', 'a', 'b']);
    tabs.prune((p) => p.page !== 'a');
    expect(pages(tabs)).toEqual(['c', 'b']);
  });
});

describe('leaving a tab', () => {
  it('returns to the tab it was opened from, once', () => {
    const tabs = new Tabs([pagePlace('a'), pagePlace('b')]);
    tabs.add(pagePlace('c'));
    expect(tabs.leave()).toBe(true);
    expect(tabs.place.page).toBe('a');
    expect(pages(tabs)).toEqual(['a', 'b']);
    expect(tabs.leave()).toBe(false);
  });

  it('stays when the tab it came from is closed', () => {
    const tabs = new Tabs([pagePlace('a')]);
    const first = tabs.activeId;
    tabs.add(pagePlace('b'));
    tabs.close(first);
    expect(tabs.leave()).toBe(false);
    expect(tabs.place.page).toBe('b');
  });
});
