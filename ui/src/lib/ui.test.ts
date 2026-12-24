import { beforeEach, describe, expect, it } from 'vitest';
import { MockBackend } from './backend/MockBackend';
import { AppUi } from './ui.svelte';
import { Workspace } from './workspace/workspace.svelte';

const shown = (ui: AppUi) => ui.tabs.list.map((t) => ui.workspace.byId.get(t.place.page ?? '')?.title ?? null);

describe('open tabs', () => {
  beforeEach(() => localStorage.clear());

  it('come back after a restart, on the page you left, without pages that are gone', async () => {
    const ws = await Workspace.open(new MockBackend());
    const [one, two, three] = ['One', 'Two', 'Three'].map((title) => ws.create(null, undefined, title));
    const before = new AppUi(ws);
    before.open(one);
    before.open(two, { newTab: true });
    before.open(three, { newTab: true });
    before.selectTabAt(1);
    await ws.deleteForever(one);

    const after = new AppUi(ws);
    expect(shown(after)).toEqual(['Two', 'Three']);
    expect(after.currentId).toBe(two);
    expect(after.recent[0]).toBe(two);
  });

  it('leaving search returns to the page it was opened from', async () => {
    const ws = await Workspace.open(new MockBackend());
    const page = ws.create(null, undefined, 'Page');
    const ui = new AppUi(ws);
    ui.open(page);
    ui.openSearch('a');
    ui.openSearch('ab');
    expect(ui.searchQuery).toBe('ab');
    expect(ui.shownPage).toBeNull();
    ui.closeSearch();
    expect(ui.shownPage).toBe(page);
  });
});
