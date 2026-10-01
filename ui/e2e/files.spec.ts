import { expect, test, type Page } from '@playwright/test';

async function newPage(page: Page, title: string) {
  await page.getByRole('button', { name: /^(New page|Create your first page)$/ }).first().click();
  const titleBox = page.getByRole('textbox', { name: 'Page title' });
  await expect(titleBox).toBeFocused();
  await titleBox.fill(title);
  await titleBox.press('Enter');
  await expect(page.getByLabel('Page content')).toBeFocused();
}

async function runCommand(page: Page, name: string) {
  await page.keyboard.press('Control+Shift+P');
  const input = page.getByRole('combobox');
  await input.fill(`>${name}`);
  await page.getByRole('option', { name: new RegExp(name) }).first().click();
}

const tree = (page: Page) => page.getByRole('tree', { name: 'Pages' });
const toast = (page: Page) => page.locator('.editor-notice');

test('importing a Markdown folder adds its pages and opens them', async ({ page }) => {
  await page.goto('/?blank');
  await runCommand(page, 'Import a Markdown folder');

  await expect(toast(page)).toHaveText('Imported 3 pages.');
  await expect(page.getByRole('textbox', { name: 'Page title' })).toHaveValue('Sample vault');
  const welcome = tree(page).getByRole('treeitem', { name: /Welcome/ });
  await expect(welcome).toHaveAttribute('aria-level', '2');
  await welcome.getByRole('button', { name: 'Welcome', exact: true }).click();

  const editor = page.getByLabel('Page content');
  await expect(editor).toContainText('Imported from Markdown.');
  await editor.locator('a.page-link', { hasText: 'Ideas' }).click();
  await expect(page.getByRole('textbox', { name: 'Page title' })).toHaveValue('Ideas');
  await expect(page.getByRole('region', { name: /Linked from 1 page/ })).toContainText('Welcome');
});

test('a page exports from its menu and the whole workspace from settings', async ({ page }) => {
  await page.goto('/?blank');
  await newPage(page, 'Trip notes');
  await page.keyboard.type('Bring a map.');

  await page.locator('.topbar').getByRole('button', { name: 'Page options' }).click();
  await page.getByRole('menuitem', { name: 'Export as Markdown' }).click();
  await expect(toast(page)).toHaveText('Exported to ~/Documents/Trip notes.md');

  await page.keyboard.press('Control+,');
  const settings = page.getByRole('dialog', { name: 'Settings' });
  await settings.getByRole('button', { name: 'HTML' }).click();
  await expect(toast(page)).toHaveText('Exported 1 page to ~/Documents/My Notes');
});

test('the Markdown mirror can be turned on and off', async ({ page }) => {
  await page.goto('/?blank');
  await newPage(page, 'Mirrored');
  await page.keyboard.press('Control+,');
  const settings = page.getByRole('dialog', { name: 'Settings' });

  await settings.getByRole('button', { name: 'Choose a folder…' }).click();
  await expect(settings.getByRole('status')).toHaveText('Up to date · 1 page · saved just now');
  await expect(settings).toContainText('~/Documents/Folio mirror');

  await settings.getByRole('button', { name: 'Stop' }).click();
  await expect(settings.getByRole('button', { name: 'Choose a folder…' })).toBeVisible();
  await expect(toast(page)).toContainText('The Markdown mirror is off');
});

test('printing shows only the page', async ({ page }) => {
  await page.addInitScript(() => {
    (window as unknown as { printed: number }).printed = 0;
    window.print = () => {
      (window as unknown as { printed: number }).printed++;
    };
  });
  await page.goto('/?blank');
  await newPage(page, 'Packing list');
  await page.keyboard.type('Tent and stove');

  await page.keyboard.press('Control+p');
  await expect.poll(() => page.evaluate(() => (window as unknown as { printed: number }).printed)).toBe(1);

  await page.emulateMedia({ media: 'print' });
  await expect(page.locator('.sidebar')).toBeHidden();
  await expect(page.locator('.topbar')).toBeHidden();
  await expect(page.getByRole('textbox', { name: 'Page title' })).toBeVisible();
  await expect(page.getByLabel('Page content')).toContainText('Tent and stove');
});
