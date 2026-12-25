import { expect, test, type Locator, type Page } from '@playwright/test';

const tree = (page: Page) => page.getByRole('tree', { name: 'Pages' });
const rowNames = (page: Page) => page.locator('[data-row] .title-text');

async function newDatabase(page: Page, title: string) {
  await page.getByRole('complementary', { name: 'Sidebar' }).getByRole('button', { name: 'New', exact: true }).click();
  await page.getByRole('dialog', { name: 'New' }).getByRole('button', { name: /Database/ }).click();
  const titleBox = page.getByRole('textbox', { name: 'Page title' });
  await expect(titleBox).toBeFocused();
  await titleBox.fill(title);
  await expect(page.getByRole('tab', { name: 'Table' })).toHaveAttribute('aria-selected', 'true');
}

async function addRow(page: Page, name: string, scope: Page | Locator = page) {
  await scope.getByRole('button', { name: 'New row' }).click();
  const input = page.getByRole('textbox', { name: 'Row name' });
  await expect(input).toBeFocused();
  await input.fill(name);
  await input.press('Enter');
  await expect(page.locator('[data-row] .title-text', { hasText: name })).toBeVisible();
}

async function choose(page: Page, cell: string, option: string) {
  await page.getByRole('button', { name: cell, exact: true }).click();
  const picker = page.getByRole('dialog', { name: /^Choose/ });
  await picker.getByRole('option', { name: option }).click();
  await expect(picker).toBeHidden();
}

test('a database keeps rows with properties, and filters and sorts them', async ({ page }) => {
  await page.goto('/?blank');
  await newDatabase(page, 'Reading list');
  for (const name of ['Dune', 'Emma', 'Beloved']) await addRow(page, name);
  await expect(rowNames(page)).toHaveText(['Dune', 'Emma', 'Beloved']);
  await expect(tree(page).getByRole('treeitem', { name: /Reading list/ })).toBeVisible();
  await expect(tree(page)).not.toContainText('Dune');

  await choose(page, 'Status of Dune', 'Done');
  await choose(page, 'Status of Emma', 'In progress');
  await expect(page.getByRole('button', { name: 'Status of Dune' })).toHaveText('Done');

  await page.getByRole('button', { name: 'Add a property' }).click();
  const menu = page.getByRole('dialog', { name: /^Edit property/ });
  await menu.getByRole('textbox', { name: 'Property name' }).fill('Pages');
  await menu.getByRole('combobox', { name: 'Type' }).selectOption('number');
  await page.keyboard.press('Escape');
  await expect(menu).toBeHidden();
  for (const [book, pages] of [
    ['Dune', '412'],
    ['Emma', '474'],
    ['Beloved', '324'],
  ]) {
    await page.getByRole('button', { name: `Pages of ${book}` }).click();
    const input = page.getByRole('textbox', { name: `Pages of ${book}` });
    await input.fill(pages);
    await input.press('Enter');
  }
  await expect(page.getByRole('button', { name: 'Pages of Emma' })).toHaveText('474');

  await page.getByRole('button', { name: 'Sort' }).click();
  const sort = page.getByRole('dialog', { name: 'Sort' });
  await sort.getByRole('combobox', { name: 'Sort by' }).selectOption({ label: 'Pages' });
  await sort.getByRole('combobox', { name: 'Sort direction' }).selectOption('desc');
  await page.keyboard.press('Escape');
  await expect(rowNames(page)).toHaveText(['Emma', 'Dune', 'Beloved']);

  await page.getByRole('button', { name: 'Filter' }).click();
  const filters = page.getByRole('dialog', { name: 'Filters' });
  await filters.getByRole('button', { name: 'Add a filter' }).click();
  await filters.getByRole('combobox', { name: 'Filter property' }).selectOption({ label: 'Status' });
  await filters.getByRole('combobox', { name: 'Filter value' }).selectOption({ label: 'Done' });
  await page.keyboard.press('Escape');
  await expect(rowNames(page)).toHaveText(['Dune']);
  await expect(page.getByRole('button', { name: /Filter/ })).toContainText('1');

  await addRow(page, 'Middlemarch');
  await expect(page.getByRole('button', { name: 'Status of Middlemarch' })).toHaveText('Done');

  await page.getByRole('button', { name: 'Open Dune' }).click();
  await expect(page.getByRole('textbox', { name: 'Page title' })).toHaveValue('Dune');
  await expect(page.getByRole('navigation', { name: 'Location' })).toContainText('Reading list');
  const props = page.getByRole('region', { name: 'Properties' });
  await expect(props.getByRole('button', { name: 'Status', exact: true })).toHaveText('Done');
  await expect(props.getByRole('button', { name: 'Pages', exact: true })).toHaveText('412');

  await choose(page, 'Status', 'In progress');
  await page.getByRole('navigation', { name: 'Location' }).getByRole('button', { name: 'Reading list' }).click();
  await expect(rowNames(page)).toHaveText(['Middlemarch']);
});

test('board cards move between columns by dragging and from the keyboard', async ({ page }) => {
  await page.setViewportSize({ width: 1600, height: 900 });
  await page.goto('/?blank');
  await newDatabase(page, 'Chores');
  for (const name of ['Laundry', 'Dishes', 'Plants']) await addRow(page, name);

  await page.getByRole('button', { name: 'Add a view' }).click();
  await page.getByRole('dialog', { name: 'Add a view' }).getByRole('button', { name: 'Board' }).click();
  await expect(page.getByRole('tab', { name: 'Board' })).toHaveAttribute('aria-selected', 'true');

  const column = (name: string) => page.getByRole('listitem', { name, exact: true });
  const card = (name: string) => page.getByRole('button', { name, exact: true }).and(page.locator('[data-card]'));
  await expect(column('No Status').locator('[data-card]')).toHaveCount(3);

  await card('Laundry').dragTo(column('Done'));
  await expect(column('Done').locator('[data-card]')).toHaveText(['Laundry']);

  await card('Dishes').focus();
  await page.keyboard.press('Alt+Shift+ArrowRight');
  await expect(column('Not started').locator('[data-card]')).toHaveText(['Dishes']);
  await expect(card('Dishes')).toBeFocused();
  await page.keyboard.press('Alt+Shift+ArrowRight');
  await page.keyboard.press('Alt+Shift+ArrowRight');
  await expect(column('Done').locator('[data-card]')).toHaveText(['Laundry', 'Dishes']);
  await page.keyboard.press('Alt+Shift+ArrowUp');
  await expect(column('Done').locator('[data-card]')).toHaveText(['Dishes', 'Laundry']);

  await page.getByRole('tab', { name: 'Table' }).click();
  await expect(page.getByRole('button', { name: 'Status of Laundry' })).toHaveText('Done');
  await expect(rowNames(page)).toHaveText(['Dishes', 'Laundry', 'Plants']);

  await tree(page).getByRole('treeitem', { name: 'Chores', exact: true }).click();
  await page.getByRole('button', { name: 'Open Laundry' }).click();
  await expect(page.getByRole('region', { name: 'Properties' }).getByRole('button', { name: 'Status', exact: true })).toHaveText(
    'Done',
  );
});

test('/database puts a database inside a page', async ({ page }) => {
  await page.goto('/?blank');
  await page.getByRole('button', { name: 'Create your first page' }).click();
  await page.getByRole('textbox', { name: 'Page title' }).fill('Home');
  await page.getByRole('textbox', { name: 'Page title' }).press('Enter');
  await page.keyboard.type('Projects:');
  await page.keyboard.press('Enter');
  await page.keyboard.type('/datab');
  await page.getByRole('listbox', { name: 'Insert a block' }).getByRole('option', { name: /Database/ }).click();

  const inline = page.locator('.database-block');
  await expect(inline.getByRole('tab', { name: 'Table' })).toBeVisible();
  await expect(tree(page).getByRole('treeitem', { name: /Untitled/ })).toHaveAttribute('aria-level', '2');
  await addRow(page, 'Garden', inline);

  await inline.getByRole('button', { name: /Untitled/ }).click();
  await expect(page.getByRole('textbox', { name: 'Page title' })).toHaveValue('');
  await page.getByRole('textbox', { name: 'Page title' }).fill('Projects');
  await expect(rowNames(page)).toHaveText(['Garden']);
  await tree(page).getByRole('treeitem', { name: 'Home', exact: true }).click();
  await expect(inline.getByRole('button', { name: /Projects/ })).toBeVisible();
  await expect(inline.locator('[data-row] .title-text')).toHaveText(['Garden']);

  await page.getByRole('main').getByRole('button', { name: 'Page options' }).click();
  await page.getByRole('menuitem', { name: 'Move to trash' }).click();
  await expect(page.getByText('This page is in the trash.')).toBeVisible();
  await expect(inline.getByRole('button', { name: 'New row' })).toHaveCount(0);
  await page.getByRole('button', { name: 'Restore' }).click();
  await expect(inline.getByRole('button', { name: 'New row' })).toBeVisible();
});
