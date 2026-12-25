import { expect, test, type Page } from '@playwright/test';

test.use({ trace: 'off' });
test.describe.configure({ mode: 'serial' });

const STARTUP_BUDGET_MS = 2000;
const KEY_BUDGET_MS = 100;

async function watchKeys(page: Page) {
  await page.evaluate(() => {
    const w = window as unknown as { keyMs: number[] };
    w.keyMs = [];
    new PerformanceObserver((list) => {
      for (const e of list.getEntries() as PerformanceEventTiming[]) if (e.name === 'keydown') w.keyMs.push(e.duration);
    }).observe({ type: 'event', durationThreshold: 16 } as PerformanceObserverInit);
  });
  return async () => {
    await page.waitForTimeout(200);
    return page.evaluate(() => (window as unknown as { keyMs: number[] }).keyMs);
  };
}

test('a 10k-page workspace starts in under 2 seconds', async ({ page }) => {
  await page.goto('/?pages=10000');
  const tree = page.getByRole('tree', { name: 'Pages' });
  await expect(page.getByRole('textbox', { name: 'Page title' })).toHaveValue('Page 1', { timeout: 10_000 });
  await expect(tree.getByRole('treeitem').first()).toBeVisible();
  const ready = await page.evaluate(() => performance.now());
  console.log(`10k pages ready in ${Math.round(ready)}ms`);
  expect(ready).toBeLessThan(STARTUP_BUDGET_MS);
  expect(await tree.getByRole('treeitem').count()).toBeLessThan(100);

  await tree.getByRole('treeitem', { name: 'Page 1', exact: true }).focus();
  await page.keyboard.press('End');
  await expect(tree.getByRole('treeitem', { name: 'Page 5000', exact: true })).toBeFocused();
  await page.keyboard.press('ArrowRight');
  await page.keyboard.press('ArrowRight');
  await expect(tree.getByRole('treeitem', { name: 'Page 10000', exact: true })).toBeFocused();
  await page.keyboard.press('Home');
  await expect(tree.getByRole('treeitem', { name: 'Page 1', exact: true })).toBeFocused();

  await page.getByRole('textbox', { name: 'Page title' }).focus();
  const keys = await watchKeys(page);
  await page.keyboard.press('End');
  await page.keyboard.type(' renamed', { delay: 30 });
  await expect(tree.getByRole('treeitem', { name: 'Page 1 renamed', exact: true })).toBeVisible();
  const slow = await keys();
  console.log(`renaming among 10k pages: slowest key ${Math.max(0, ...slow)}ms`);
  expect(Math.max(0, ...slow)).toBeLessThan(KEY_BUDGET_MS);
});

test('a 5k-block page types without lag', async ({ page }) => {
  await page.goto('/?blocks=5000');
  await page.getByRole('treeitem', { name: 'Big page' }).click();
  const editor = page.getByLabel('Page content');
  await expect(editor.locator('h2').first()).toBeVisible({ timeout: 10_000 });
  await editor.locator('p').nth(2500).scrollIntoViewIfNeeded();
  await editor.locator('p').nth(2500).click();
  await page.keyboard.press('End');

  const keys = await watchKeys(page);
  const words = ' typing along in a very long page';
  await page.keyboard.type(words, { delay: 30 });
  await expect(editor.locator('p').nth(2500)).toContainText(words.trim());
  const slow = await keys();
  const over = slow.filter((ms) => ms > 50).length;
  console.log(`5k blocks: ${slow.length} key events took 16ms or more; slowest ${Math.max(0, ...slow)}ms`);
  expect(Math.max(0, ...slow)).toBeLessThan(KEY_BUDGET_MS);
  expect(over).toBeLessThanOrEqual(words.length / 10);
});

test('a 500-row database scrolls smoothly', async ({ page }) => {
  const names = page.locator('[data-row] .title-text');
  await page.goto('/?blank');
  await expect(page.getByRole('main')).toBeVisible();
  await page.evaluate(() =>
    (window as unknown as { folioMock: { seedDatabase: (t: string, n: number) => Promise<string> } }).folioMock.seedDatabase(
      'Big list',
      500,
    ),
  );
  await page.getByRole('tree', { name: 'Pages' }).getByRole('treeitem', { name: 'Big list', exact: true }).click();
  await expect(page.locator('[data-row]')).toHaveCount(500);
  await expect(names.first()).toHaveText('Item 001');

  const timing = await page.evaluate(async () => {
    const scroller = document.querySelector<HTMLElement>('.db-scroll');
    if (!scroller) throw new Error('no scroller');
    const longTasks: number[] = [];
    const observer = new PerformanceObserver((list) => longTasks.push(...list.getEntries().map((e) => e.duration)));
    observer.observe({ type: 'longtask' });
    const frame = () => new Promise<number>((r) => requestAnimationFrame(r));
    let last = await frame();
    let worst = 0;
    const steps = 90;
    for (let i = 1; i <= steps; i++) {
      scroller.scrollTop = ((scroller.scrollHeight - scroller.clientHeight) * i) / steps;
      const now = await frame();
      worst = Math.max(worst, now - last);
      last = now;
    }
    observer.disconnect();
    return { worst, longTasks, atBottom: scroller.scrollTop + scroller.clientHeight >= scroller.scrollHeight - 2 };
  });
  expect(timing.atBottom).toBe(true);
  expect(timing.worst).toBeLessThan(100);
  expect(Math.max(0, ...timing.longTasks)).toBeLessThan(100);
  await expect(names.last()).toBeInViewport();

  await page.getByRole('button', { name: 'Sort' }).click();
  await page.getByRole('dialog', { name: 'Sort' }).getByRole('combobox', { name: 'Sort by' }).selectOption({ label: 'Points' });
  await page.keyboard.press('Escape');
  await expect(page.getByRole('button', { name: /^Points of / }).first()).toHaveText('0');
});
