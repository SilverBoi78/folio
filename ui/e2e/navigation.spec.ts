import { expect, test, type Page } from '@playwright/test';

const title = (page: Page) => page.getByRole('textbox', { name: 'Page title' });
const editor = (page: Page) => page.getByLabel('Page content');
const tabs = (page: Page) => page.getByRole('navigation', { name: 'Open tabs' });
const tabNames = (page: Page) => tabs(page).locator('.tab-label');
const tree = (page: Page) => page.getByRole('tree', { name: 'Pages' });
const row = (page: Page, name: string) => tree(page).getByRole('treeitem', { name, exact: true });

async function newPage(page: Page, name: string) {
  await expect(page.getByRole('main')).toBeVisible();
  await page.keyboard.press('Control+n');
  await expect(title(page)).toBeFocused();
  await expect(title(page)).toHaveValue('');
  await title(page).fill(name);
  await title(page).press('Enter');
  await expect(editor(page)).toBeFocused();
}

test('back and forward retrace the pages you visited', async ({ page }) => {
  await page.goto('/?blank');
  await expect(page.getByRole('button', { name: 'Back', exact: true })).toBeDisabled();
  for (const name of ['One', 'Two', 'Three']) await newPage(page, name);

  await page.keyboard.press('Alt+ArrowLeft');
  await expect(title(page)).toHaveValue('Two');
  await page.getByRole('button', { name: 'Back', exact: true }).click();
  await expect(title(page)).toHaveValue('One');
  await page.keyboard.press('Alt+ArrowRight');
  await expect(title(page)).toHaveValue('Two');

  await row(page, 'One').click();
  await expect(page.getByRole('button', { name: 'Forward', exact: true })).toBeDisabled();
});

test('tabs open, switch, close and reopen', async ({ page }) => {
  await page.goto('/?blank');
  for (const name of ['One', 'Two', 'Three']) await newPage(page, name);
  await expect(tabNames(page)).toHaveText(['Three']);

  await row(page, 'One').click({ modifiers: ['Control'] });
  await expect(tabNames(page)).toHaveText(['Three', 'One']);
  await expect(title(page)).toHaveValue('One');
  await page.keyboard.press('Control+Tab');
  await expect(title(page)).toHaveValue('Three');
  await page.keyboard.press('Control+Shift+Tab');
  await expect(title(page)).toHaveValue('One');

  await page.keyboard.press('Control+t');
  await expect(tabNames(page)).toHaveText(['Three', 'One', 'Start']);
  await page.keyboard.press('Control+k');
  await page.keyboard.type('two');
  await page.keyboard.press('Enter');
  await expect(tabNames(page)).toHaveText(['Three', 'One', 'Two']);

  await page.keyboard.press('Control+w');
  await expect(tabNames(page)).toHaveText(['Three', 'One']);
  await page.keyboard.press('Control+Shift+T');
  await expect(tabNames(page)).toHaveText(['Three', 'One', 'Two']);
  await expect(title(page)).toHaveValue('Two');

  await page.keyboard.press('Control+1');
  await expect(title(page)).toHaveValue('Three');
});

test('Ctrl+Enter in the quick switcher opens a page in a new tab', async ({ page }) => {
  await page.goto('/?blank');
  for (const name of ['One', 'Two']) await newPage(page, name);
  await page.keyboard.press('Control+k');
  await page.keyboard.type('one');
  await expect(page.getByRole('option').first()).toContainText('One');
  await page.keyboard.press('Control+Enter');
  await expect(tabNames(page)).toHaveText(['Two', 'One']);
  await expect(title(page)).toHaveValue('One');
});

test('the start page offers recent pages, tasks that are due and ways to begin', async ({ page }) => {
  await page.clock.setFixedTime(new Date(2026, 9, 1, 9, 30));
  await page.goto('/');
  await expect(title(page)).toHaveValue('Welcome to Folio');
  await page.keyboard.press('Control+t');
  await expect(page.getByRole('heading', { level: 1, name: 'Thursday, October 1, 2026' })).toBeVisible();
  await expect(page.getByRole('region', { name: 'Due now' }).getByRole('listitem')).toHaveCount(1);
  await expect(page.getByRole('region', { name: 'Start something' }).getByRole('button')).toHaveCount(4);
  await page.getByRole('region', { name: 'Recent pages' }).getByRole('button').first().click();
  await expect(title(page)).toHaveValue('Welcome to Folio');
});

test('the outline lists the headings of a page and jumps to them', async ({ page }) => {
  await page.goto('/?blank');
  await newPage(page, 'Long page');
  const outline = page.getByRole('navigation', { name: 'On this page' });
  await expect(outline).toBeHidden();
  for (const name of ['First', 'Second', 'Third']) {
    await page.keyboard.type(`## ${name}`);
    await page.keyboard.press('Enter');
    for (let i = 0; i < 14; i++) await page.keyboard.press('Enter');
  }
  await expect(outline.getByRole('button')).toHaveText(['First', 'Second', 'Third']);
  await expect(outline.getByRole('button', { name: 'Third' })).toHaveAttribute('aria-current', 'true');

  await outline.hover();
  await outline.getByRole('button', { name: 'First' }).click();
  await expect(editor(page).getByRole('heading', { name: 'First' })).toBeInViewport();
  await expect(outline.getByRole('button', { name: 'First' })).toHaveAttribute('aria-current', 'true');
});

test('the sidebar can be resized by dragging or from the keyboard, and keeps its width', async ({ page }) => {
  await page.goto('/?blank');
  const handle = page.getByRole('separator', { name: 'Sidebar width' });
  const width = async () => Math.round((await page.getByRole('complementary', { name: 'Sidebar' }).boundingBox())!.width);
  expect(await width()).toBe(256);

  const box = (await handle.boundingBox())!;
  await page.mouse.move(box.x + box.width / 2, 300);
  await page.mouse.down();
  await page.mouse.move(340, 300, { steps: 4 });
  await page.mouse.up();
  expect(await width()).toBe(340);

  await handle.focus();
  await page.keyboard.press('ArrowLeft');
  expect(await width()).toBe(324);
  await page.reload();
  await expect.poll(width).toBe(324);
  await handle.dblclick();
  expect(await width()).toBe(256);
});

test('settings sections can be reached from the list on the left', async ({ page }) => {
  await page.goto('/?blank');
  await expect(page.getByRole('main')).toBeVisible();
  await page.keyboard.press('Control+,');
  const settings = page.getByRole('dialog', { name: 'Settings' });
  const sections = settings.getByRole('navigation', { name: 'Settings sections' });
  await sections.getByRole('button', { name: 'Help' }).click();
  await expect(settings.getByRole('button', { name: /Show shortcuts/ })).toBeInViewport();
  await expect(sections.getByRole('button', { name: 'Help' })).toHaveAttribute('aria-current', 'true');
  await page.keyboard.press('Escape');

  await page.keyboard.press('Control+Shift+P');
  await page.keyboard.type('keep a markdown');
  await page.keyboard.press('Enter');
  await expect(settings.getByRole('button', { name: 'Choose a folder…' })).toBeInViewport();
});
