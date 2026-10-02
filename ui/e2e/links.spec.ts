import { expect, test, type Page } from '@playwright/test';

async function newPage(page: Page, title: string) {
  await page.getByRole('button', { name: /^(New page|Create your first page)$/ }).first().click();
  const titleBox = page.getByRole('textbox', { name: 'Page title' });
  await expect(titleBox).toBeFocused();
  await titleBox.fill(title);
  await titleBox.press('Enter');
  await expect(page.getByLabel('Page content')).toBeFocused();
}

const tree = (page: Page) => page.getByRole('tree', { name: 'Pages' });

test('[[ links a page, follows renames, and shows a backlink', async ({ page }) => {
  await page.goto('/?blank');
  await newPage(page, 'Setup Guide');
  await page.keyboard.type('How to run the server.');
  await newPage(page, 'Weekly');

  await page.keyboard.type('Finish the [[set');
  const menu = page.getByRole('listbox', { name: 'Link to a page' });
  await expect(menu.getByRole('option', { name: /Setup Guide/ })).toBeVisible();
  await page.keyboard.press('Enter');
  await expect(menu).toBeHidden();
  await page.keyboard.type('with Jordan.');
  await page.keyboard.press('Enter');
  await page.keyboard.type('Typed in full: [[setup guide]]');

  const editor = page.getByLabel('Page content');
  const link = editor.locator('a.page-link').first();
  await expect(editor.locator('a.page-link')).toHaveText(['Setup Guide', 'Setup Guide']);
  await expect(editor).not.toContainText('[[');

  await tree(page).getByRole('treeitem', { name: 'Setup Guide', exact: true }).click();
  await page.getByRole('textbox', { name: 'Page title' }).fill('Server Setup');
  await expect(page.getByRole('region', { name: /Linked from 1 page/ })).toContainText('Weekly');
  const backlinks = page.getByRole('region', { name: /Linked from 1 page/ });
  await expect(backlinks).toContainText('Finish the Server Setup with Jordan.');
  await expect(backlinks).toContainText('Typed in full: Server Setup');

  await page.getByRole('region', { name: /Linked from/ }).getByRole('button', { name: /Weekly/ }).click();
  await expect(page.getByRole('textbox', { name: 'Page title' })).toHaveValue('Weekly');
  await expect(editor.locator('a.page-link')).toHaveText(['Server Setup', 'Server Setup']);

  await link.click();
  await expect(page.getByRole('textbox', { name: 'Page title' })).toHaveValue('Server Setup');
});

test('[[ with a new name creates the page inside the current one', async ({ page }) => {
  await page.goto('/?blank');
  await newPage(page, 'Projects');
  await page.keyboard.type('Next up: [[Garden plan');
  const menu = page.getByRole('listbox', { name: 'Link to a page' });
  await expect(menu.getByRole('option', { name: /Create “Garden plan”/ })).toBeVisible();
  await page.keyboard.press('Enter');

  await expect(page.getByLabel('Page content').locator('a.page-link')).toHaveText('Garden plan');
  await expect(tree(page).getByRole('treeitem', { name: /Garden plan/ })).toHaveAttribute('aria-level', '2');
});

test('#tags are highlighted, listed in the sidebar, and filter pages', async ({ page }) => {
  await page.goto('/?blank');
  await newPage(page, 'Trip');
  await page.keyboard.type('Pack for #camping this week');
  await newPage(page, 'Recipes');
  await page.keyboard.type('Nothing tagged here, just `#code` and issue #42');

  await expect(page.getByLabel('Page content').locator('.tag')).toHaveCount(0);
  await tree(page).getByRole('treeitem', { name: 'Trip', exact: true }).click();
  await expect(page.getByLabel('Page content').locator('.tag')).toHaveText('#camping');

  const tags = page.getByRole('list', { name: 'Tags' });
  await expect(tags.getByRole('button', { name: /camping/ })).toBeVisible();
  await expect(tags.getByRole('button')).toHaveCount(1);
  await tags.getByRole('button', { name: /camping/ }).click();

  const filtered = page.getByRole('navigation', { name: 'Pages tagged #camping' });
  await expect(filtered.getByRole('button')).toHaveText(['Trip']);
  await page.getByRole('button', { name: 'Show all pages' }).click();
  await expect(tree(page).getByRole('treeitem')).toHaveCount(2);
});

test('Ctrl+K jumps to pages by title or text, and can create one', async ({ page }) => {
  await page.goto('/?blank');
  await newPage(page, 'Backup plan');
  await page.keyboard.type('Copy the database every night.');
  await newPage(page, 'Camping trip');
  await page.keyboard.type('Bring the backpacking stove.');
  await newPage(page, 'Recipes');

  await page.keyboard.press('Control+k');
  const switcher = page.getByRole('dialog', { name: 'Quick switcher' });
  const input = switcher.getByRole('combobox');
  await expect(input).toBeFocused();
  await expect(switcher.getByRole('option').first()).toContainText('Camping trip');

  await input.fill('bkp');
  await expect(switcher.getByRole('option').first()).toContainText('Backup plan');
  await input.fill('database');
  await expect(switcher.getByText('Found in text')).toBeVisible();
  await expect(switcher.getByRole('option', { name: /Backup plan/ })).toContainText('database');
  await input.press('Enter');
  await expect(switcher).toBeHidden();
  await expect(page.getByRole('textbox', { name: 'Page title' })).toHaveValue('Backup plan');

  await page.keyboard.press('Control+k');
  await input.fill('Shopping list');
  await switcher.getByRole('option', { name: /Create a page called “Shopping list”/ }).click();
  await expect(page.getByRole('textbox', { name: 'Page title' })).toHaveValue('Shopping list');
  await expect(tree(page).getByRole('treeitem', { name: /Shopping list/ })).toBeVisible();
});

test('Ctrl+Shift+P runs commands', async ({ page }) => {
  await page.goto('/?blank');
  await newPage(page, 'Anything');

  await page.keyboard.press('Control+Shift+P');
  const palette = page.getByRole('dialog', { name: 'Command palette' });
  const input = palette.getByRole('combobox');
  await expect(input).toHaveValue('> ');
  await input.pressSequentially('theme light');
  await expect(palette.getByRole('option').first()).toContainText('Theme: Light');
  await input.press('Enter');
  await expect(palette).toBeHidden();
  await expect(page.locator('html')).toHaveAttribute('data-theme', 'light');

  await page.keyboard.press('Control+Shift+P');
  await input.fill('');
  await expect(page.getByRole('dialog', { name: 'Quick switcher' })).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(page.getByRole('dialog', { name: 'Quick switcher' })).toBeHidden();
});

test('full-text search highlights matches and opens the page', async ({ page }) => {
  await page.goto('/?blank');
  await newPage(page, 'Garden');
  await page.keyboard.type('Plant the tomatoes after the last frost.');
  await newPage(page, 'Kitchen');
  await page.keyboard.type('Buy flour.');

  await page.keyboard.press('Control+Shift+F');
  const box = page.getByRole('searchbox', { name: 'Search the text of every page' });
  await expect(box).toBeFocused();
  await box.fill('tomat fros');
  const results = page.locator('#search-results');
  await expect(results.getByRole('button')).toHaveCount(1);
  await expect(results.locator('mark')).toHaveText(['tomatoes', 'frost']);
  await results.getByRole('button', { name: /Garden/ }).click();
  await expect(page.getByRole('textbox', { name: 'Page title' })).toHaveValue('Garden');
});
