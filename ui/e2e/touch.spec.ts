import AxeBuilder from '@axe-core/playwright';
import { expect, test, type Locator, type Page } from '@playwright/test';

const WIDTH = 360;
const HEIGHT = 740;
const KEYBOARD = 300;

test.use({
  viewport: { width: WIDTH, height: HEIGHT },
  isMobile: true,
  hasTouch: true,
  contextOptions: { screen: { width: WIDTH, height: HEIGHT }, reducedMotion: 'reduce' },
});

const main = (page: Page) => page.getByRole('navigation', { name: 'Main' });
const writing = (page: Page) => page.getByRole('toolbar', { name: 'Writing' });
const content = (page: Page) => page.getByLabel('Page content');
const title = (page: Page) => page.getByRole('textbox', { name: 'Page title' });
const tree = (page: Page) => page.getByRole('tree', { name: 'Pages' });
const row = (page: Page, name: string) => tree(page).getByRole('treeitem', { name, exact: true });

async function keyboard(page: Page, open: boolean) {
  await page.setViewportSize({ width: WIDTH, height: open ? HEIGHT - KEYBOARD : HEIGHT });
}

async function middle(of: Locator): Promise<{ x: number; y: number }> {
  const box = (await of.boundingBox())!;
  return { x: box.x + box.width / 2, y: box.y + box.height / 2 };
}

async function finger(page: Page) {
  const session = await page.context().newCDPSession(page);
  const send = (type: 'touchStart' | 'touchMove' | 'touchEnd', x = 0, y = 0) =>
    session.send('Input.dispatchTouchEvent', { type, touchPoints: type === 'touchEnd' ? [] : [{ x, y }] });
  return {
    down: (x: number, y: number) => send('touchStart', x, y),
    up: () => send('touchEnd'),
    async move(from: { x: number; y: number }, to: { x: number; y: number }, steps = 8) {
      for (let i = 1; i <= steps; i++) {
        await send('touchMove', from.x + ((to.x - from.x) * i) / steps, from.y + ((to.y - from.y) * i) / steps);
      }
    },
  };
}

async function drag(page: Page, from: { x: number; y: number }, to: { x: number; y: number }) {
  const touch = await finger(page);
  await touch.down(from.x, from.y);
  await expect(page.locator('.held')).toBeVisible();
  await touch.move(from, to);
  await expect(page.locator('.drag-ghost')).toBeVisible();
  await touch.up();
  await expect(page.locator('.drag-ghost')).toHaveCount(0);
}

async function newPage(page: Page, name: string) {
  await main(page).getByRole('button', { name: 'New' }).tap();
  await expect(title(page)).toBeFocused();
  await page.keyboard.type(name);
}

async function smallTargets(page: Page): Promise<string[]> {
  return page.evaluate(() => {
    const REACH = 21;
    const found: string[] = [];
    for (const el of document.querySelectorAll<HTMLElement>('button, select, input, textarea, [role="treeitem"]')) {
      const rect = el.getBoundingClientRect();
      const down = el.closest('.prose') ? 19 : REACH;
      const [x, y] = [rect.x + rect.width / 2, rect.y + rect.height / 2];
      const hits = (px: number, py: number) => {
        const over = document.elementFromPoint(px, py);
        return !!over && (el.contains(over) || !!over.closest('label')?.contains(el));
      };
      if (!rect.width || el.matches('.menu-backdrop, .menu-shade, .drawer-scrim') || !hits(x, y)) continue;
      const clips: DOMRect[] = [];
      for (let up = el.parentElement; up; up = up.parentElement) {
        if (getComputedStyle(up).overflow !== 'visible') clips.push(up.getBoundingClientRect());
      }
      const shown = (px: number, py: number) => clips.every((c) => px >= c.left && px <= c.right && py >= c.top && py <= c.bottom);
      const inside = (px: number, py: number) => shown(px, py) && px > 0 && py > 0 && px < innerWidth && py < innerHeight;
      const missed = [
        [x - REACH, y],
        [x + REACH, y],
        [x, y - down],
        [x, y + down],
      ].filter(([px, py]) => inside(px, py) && !hits(px, py));
      if (missed.length) found.push(`${el.getAttribute('aria-label') ?? el.textContent?.trim()} is ${Math.round(rect.width)}x${Math.round(rect.height)}`);
    }
    return found;
  });
}

async function check(page: Page, view: string) {
  expect.soft(await smallTargets(page), `${view}: things too small to tap`).toEqual([]);
  expect.soft(await page.evaluate(() => document.documentElement.scrollWidth), `${view}: no sideways scrolling`).toBeLessThanOrEqual(WIDTH);
  const { violations } = await new AxeBuilder({ page })
    .withTags(['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa', 'wcag22aa'])
    .analyze();
  expect.soft(violations.flatMap((v) => v.nodes.map((n) => `${view}: ${v.id} at ${n.target.join(' ')}`))).toEqual([]);
}

test('write a page with the toolbar alone', async ({ page }) => {
  await page.goto('/');
  await newPage(page, 'Trip plan');
  await page.keyboard.press('Enter');
  await expect(content(page)).toBeFocused();
  await keyboard(page, true);
  await expect(main(page)).toBeHidden();
  await expect(writing(page)).toBeVisible();

  await page.keyboard.type('Pack early');
  await writing(page).getByRole('button', { name: 'Text style' }).tap();
  await page.getByRole('group', { name: 'Text style' }).getByRole('button', { name: 'Heading 2' }).tap();
  await expect(content(page).locator('h2')).toHaveText('Pack early');
  await expect(content(page)).toBeFocused();

  await writing(page).getByRole('button', { name: 'Add a block' }).tap();
  await page.getByRole('group', { name: 'Add a block' }).getByRole('button', { name: 'Checklist' }).tap();
  await page.keyboard.type('Tent');
  await page.keyboard.press('Enter');
  await page.keyboard.type('Pegs');
  await writing(page).getByRole('button', { name: 'Indent', exact: true }).tap();
  await expect(content(page).locator('li li')).toContainText('Pegs');
  await writing(page).getByRole('button', { name: 'Outdent' }).tap();
  await expect(content(page).locator('li li')).toHaveCount(0);

  await writing(page).getByRole('button', { name: 'Move, duplicate or delete' }).tap();
  await page.getByRole('button', { name: 'Move up' }).tap();
  await expect(content(page).locator('li > div')).toHaveText(['Pegs', 'Tent']);
  await expect(page.getByRole('button', { name: 'Move up' })).toBeVisible();
  await page.getByRole('button', { name: 'Delete', exact: true }).tap();
  await expect(content(page).locator('li > div')).toHaveText(['Tent']);
  await page.waitForTimeout(600);
  await writing(page).getByRole('button', { name: 'Checklist' }).tap();
  await expect(content(page).locator('li > div')).toHaveCount(0);
  await writing(page).getByRole('button', { name: 'Undo' }).tap();
  await expect(content(page).locator('li > div')).toHaveCount(1);

  await writing(page).getByRole('button', { name: 'Hide the keyboard' }).tap();
  await keyboard(page, false);
  await expect(writing(page)).toBeHidden();
  await expect(main(page)).toBeVisible();
});

test('format selected words and edit links', async ({ page }) => {
  await page.goto('/');
  await newPage(page, 'Links');
  await page.keyboard.press('Enter');
  await page.keyboard.type('Read this');
  await page.keyboard.press('Shift+Control+ArrowLeft');
  await writing(page).getByRole('button', { name: 'Bold' }).tap();
  await expect(content(page).locator('strong')).toHaveText('this');
  await writing(page).getByRole('button', { name: 'Link' }).tap();
  await page.getByLabel('Link address').fill('example.com/read');
  await page.getByRole('button', { name: 'Done' }).tap();
  await expect(content(page).locator('a')).toHaveAttribute('href', 'https://example.com/read');
  await page.keyboard.press('ArrowRight');
  await page.keyboard.press('ArrowLeft');
  await expect(page.getByRole('button', { name: 'Open example.com/read' })).toBeVisible();
  await page.keyboard.press('End');
  await page.keyboard.type(' or ');
  await page.getByLabel('Page content').press('Control+b');
  await writing(page).getByRole('button', { name: 'Link' }).tap();
  await page.getByLabel('Link address').fill('folio.test');
  await page.getByRole('button', { name: 'Done' }).tap();
  await expect(content(page).locator('a').last()).toHaveText('folio.test');
});

test('the line being typed and its menu stay above the keyboard', async ({ page }) => {
  await page.goto('/');
  await newPage(page, 'Long');
  await page.keyboard.press('Enter');
  for (let i = 0; i < 24; i++) {
    await page.keyboard.type(`Line ${i}`);
    await page.keyboard.press('Enter');
  }
  await content(page).locator('p').nth(20).tap();
  await keyboard(page, true);
  const line = content(page).locator('p').nth(20);
  const bottom = async (of: Locator) => (await of.boundingBox())!.y + (await of.boundingBox())!.height;
  const top = async (of: Locator) => (await of.boundingBox())!.y;
  await expect.poll(async () => (await bottom(line)) <= (await top(writing(page)))).toBe(true);

  await page.keyboard.press('End');
  await page.keyboard.type(' [[wel');
  const menu = page.getByRole('listbox', { name: 'Link to a page' });
  await expect(menu.getByRole('option').first()).toContainText('Welcome to Folio');
  await expect.poll(async () => (await bottom(line)) <= (await top(menu))).toBe(true);
  expect(await bottom(menu)).toBeLessThanOrEqual(await top(writing(page)));
  expect(await bottom(writing(page))).toBeLessThanOrEqual(HEIGHT - KEYBOARD);
  await menu.getByRole('option').first().tap();
  await expect(content(page).locator('.page-link')).toContainText('Welcome to Folio');
});

test('reading doesn’t bring up the keyboard', async ({ page }) => {
  await page.goto('/');
  await expect(title(page)).toHaveValue('Welcome to Folio');
  const box = content(page).getByRole('checkbox').first();
  await box.tap();
  await expect(box).toBeChecked();
  await expect(content(page)).not.toBeFocused();
  await content(page).locator('.tag').tap();
  await expect(page.getByRole('navigation', { name: 'Pages tagged #tags' })).toBeVisible();
  await expect(content(page)).not.toBeFocused();
});

test('hold a page for its menu, or drag it somewhere else', async ({ page }) => {
  await page.goto('/?blank');
  for (const name of ['One', 'Two', 'Three']) await newPage(page, name);
  await main(page).getByRole('button', { name: 'Pages' }).tap();
  const order = () => tree(page).getByRole('treeitem').evaluateAll((items) => items.map((i) => i.querySelector('.title')?.textContent));
  await expect.poll(order).toEqual(['One', 'Two', 'Three']);

  const touch = await finger(page);
  const two = await middle(row(page, 'Two'));
  await touch.down(two.x, two.y);
  await expect(page.locator('.held')).toBeVisible();
  await touch.up();
  const menu = page.getByRole('menu', { name: 'Page options' });
  await expect(menu.getByRole('menuitem', { name: 'Rename' })).toBeVisible();
  await check(page, 'page menu');
  await page.goBack();
  await expect(menu).toBeHidden();

  const one = await middle(row(page, 'One'));
  await drag(page, await middle(row(page, 'Three')), { x: one.x, y: one.y - 18 });
  await expect.poll(order).toEqual(['Three', 'One', 'Two']);
  await drag(page, await middle(row(page, 'Two')), await middle(row(page, 'One')));
  await expect(row(page, 'Two')).toHaveAttribute('aria-level', '2');
  await expect(tree(page)).toBeVisible();
});

test('swipe to open and close the pages, and pull a sheet down to close it', async ({ page }) => {
  await page.goto('/');
  await expect(title(page)).toHaveValue('Welcome to Folio');
  const touch = await finger(page);
  await touch.down(80, 300);
  await touch.move({ x: 80, y: 300 }, { x: 220, y: 306 });
  await touch.up();
  await expect(tree(page)).toBeVisible();
  await touch.down(250, 600);
  await touch.move({ x: 250, y: 600 }, { x: 90, y: 604 });
  await touch.up();
  await expect(tree(page)).toBeHidden();

  await touch.down(200, 300);
  await touch.move({ x: 200, y: 300 }, { x: 215, y: 420 });
  await touch.up();
  await expect(tree(page)).toBeHidden();

  await page.getByRole('button', { name: 'Page options' }).tap();
  const menu = page.getByRole('menu', { name: 'Page options' });
  const box = (await menu.boundingBox())!;
  await touch.down(180, box.y + 12);
  await touch.move({ x: 180, y: box.y + 12 }, { x: 184, y: box.y + 170 });
  await touch.up();
  await expect(menu).toBeHidden();
});

test('the back button closes what is open, then goes back a page', async ({ page }) => {
  await page.goto('/');
  await main(page).getByRole('button', { name: 'Start' }).tap();
  await expect(page.getByRole('heading', { name: 'Recent pages' })).toBeVisible();
  await page.getByRole('button', { name: 'Templates', exact: true }).tap();
  await expect(title(page)).toHaveValue('Templates');
  await main(page).getByRole('button', { name: 'Pages' }).tap();
  await page.getByRole('button', { name: 'Settings' }).tap();
  await expect(page.getByRole('dialog', { name: 'Settings' })).toBeVisible();
  await page.goBack();
  await expect(page.getByRole('dialog', { name: 'Settings' })).toBeHidden();
  await expect(title(page)).toHaveValue('Templates');
  await page.goBack();
  await expect(page.getByRole('heading', { name: 'Recent pages' })).toBeVisible();
  await page.goBack();
  await expect(title(page)).toHaveValue('Welcome to Folio');
  await page.goForward();
  await expect(page.getByRole('heading', { name: 'Recent pages' })).toBeVisible();
});

test('the browser around the app takes the color of the page', async ({ page }) => {
  await page.addInitScript(() => localStorage.setItem('folio.appearance', JSON.stringify({ style: 'paper', theme: 'light' })));
  await page.goto('/');
  await expect(title(page)).toHaveValue('Welcome to Folio');
  const [around, background] = await page.evaluate(() => {
    const probe = document.createElement('i');
    probe.style.color = document.querySelector<HTMLMetaElement>('meta[name="theme-color"]')!.content;
    document.body.append(probe);
    return [getComputedStyle(probe).color, getComputedStyle(document.body).backgroundColor];
  });
  expect(around).toBe(background);
});

test('open tabs are a list', async ({ page }) => {
  await page.goto('/');
  await main(page).getByRole('button', { name: 'Pages' }).tap();
  await row(page, 'Templates').getByRole('button', { name: 'Page options' }).tap();
  await page.getByRole('menuitem', { name: 'Open in new tab' }).tap();
  await expect(title(page)).toHaveValue('Templates');
  await page.getByRole('button', { name: 'Open tabs (2)' }).tap();
  const list = page.getByRole('dialog', { name: 'Open tabs' });
  await check(page, 'open tabs');
  await list.getByRole('button', { name: 'Welcome to Folio', exact: true }).tap();
  await expect(title(page)).toHaveValue('Welcome to Folio');
  await page.getByRole('button', { name: 'Open tabs (2)' }).tap();
  await list.getByRole('button', { name: 'Close Templates' }).tap();
  await expect(list.getByRole('listitem')).toHaveCount(1);
  await page.goBack();
  await expect(page.getByRole('button', { name: /Open tabs/ })).toBeHidden();
});

test('a table keeps its first column in view, and board cards can be dragged', async ({ page }) => {
  await page.goto('/?blank');
  const touch = await finger(page);
  const plus = await middle(main(page).getByRole('button', { name: 'New' }));
  await touch.down(plus.x, plus.y);
  await page.waitForTimeout(500);
  await touch.up();
  await page.getByRole('dialog', { name: 'New' }).getByRole('button', { name: /Database/ }).tap();
  for (const name of ['Garden', 'Kitchen']) {
    await page.getByRole('button', { name: 'New row' }).tap();
    await page.keyboard.type(name);
    await page.keyboard.press('Enter');
  }
  await check(page, 'table');
  const name = page.getByRole('button', { name: 'Open Garden' });
  const before = (await name.boundingBox())!.x;
  await page.locator('.db-scroll').evaluate((el) => (el.scrollLeft = 200));
  expect(await page.locator('.db-scroll').evaluate((el) => el.scrollLeft)).toBeGreaterThan(50);
  expect((await name.boundingBox())!.x).toBe(before);

  await page.getByRole('button', { name: 'Add a view' }).tap();
  await page.getByRole('button', { name: 'Board' }).tap();
  const column = page.getByRole('listitem', { name: 'Not started' });
  await check(page, 'board');
  const card = await middle(page.getByRole('button', { name: 'Garden' }));
  await touch.down(card.x, card.y);
  await expect(page.locator('.held')).toBeVisible();
  await touch.move(card, { x: WIDTH - 30, y: card.y });
  await expect.poll(async () => (await column.boundingBox())!.x).toBeLessThan(WIDTH / 2);
  await touch.move({ x: WIDTH - 30, y: card.y }, { x: WIDTH / 2, y: card.y });
  await expect(column).toHaveClass(/drop/);
  await touch.up();
  await expect(column.getByRole('button', { name: 'Garden' })).toBeVisible();
  await column.getByRole('button', { name: 'Garden' }).tap();
  await expect(title(page)).toHaveValue('Garden');
});

test('everything can be tapped, and nothing mentions keys a phone doesn’t have', async ({ page }) => {
  await page.goto('/');
  await expect(title(page)).toHaveValue('Welcome to Folio');
  const noKeys = async (view: string) => {
    expect.soft(await page.locator('body').innerText(), view).not.toMatch(/Ctrl|Alt\+|Shift\+|\bEsc\b/);
    await expect.soft(page.locator('kbd:visible')).toHaveCount(0);
    await check(page, view);
  };
  await noKeys('page');
  await page.getByRole('button', { name: 'Change icon' }).tap();
  await noKeys('icons');
  await page.goBack();
  await content(page).locator('.due').tap();
  await noKeys('due date');
  await page.goBack();
  await content(page).locator('h2').first().tap();
  await noKeys('writing');
  await writing(page).getByRole('button', { name: 'Hide the keyboard' }).tap();
  await main(page).getByRole('button', { name: 'Search' }).tap();
  await noKeys('search');
  await page.getByRole('combobox').fill('folio');
  await page.getByRole('option', { name: /Search every page/ }).tap();
  await expect(page.locator('.search mark').first()).toBeVisible();
  await noKeys('search results');
  await main(page).getByRole('button', { name: 'Start' }).tap();
  await noKeys('start');
  await main(page).getByRole('button', { name: 'Today' }).tap();
  await expect(title(page)).toHaveValue(/^\d{4}-/);
  await noKeys('today');
  await main(page).getByRole('button', { name: 'Pages' }).tap();
  await noKeys('pages');
  await page.getByRole('button', { name: /Switch workspace/ }).tap();
  await noKeys('workspaces');
  await page.getByRole('button', { name: 'Add a server' }).tap();
  await noKeys('add a server');
  await page.goBack();
  await main(page).getByRole('button', { name: 'Pages' }).tap();
  await page.getByRole('button', { name: 'Tasks' }).tap();
  await noKeys('tasks');
  await main(page).getByRole('button', { name: 'Pages' }).tap();
  await page.getByRole('button', { name: 'Settings' }).tap();
  await noKeys('settings');
});

test('closing the keyboard puts the writing toolbar away', async ({ page }) => {
  await page.goto('/');
  await content(page).locator('p').first().tap();
  await keyboard(page, true);
  await expect(writing(page)).toBeVisible();
  await keyboard(page, false);
  await expect(writing(page)).toBeHidden();
  await expect(content(page)).not.toBeFocused();
});

test('bringing something into view never moves the top bar off the screen', async ({ page }) => {
  await page.goto('/');
  await expect(content(page)).toBeVisible();
  const top = await page.locator('.sheet').evaluate((sheet) => {
    const tall = document.createElement('div');
    tall.style.cssText = 'flex: none; height: 3000px';
    sheet.append(tall);
    tall.scrollIntoView({ block: 'end' });
    sheet.scrollTop = 500;
    return sheet.querySelector('.topbar')!.getBoundingClientRect().top;
  });
  expect(top).toBe(0);
});
