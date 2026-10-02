import { expect, test } from '@playwright/test';

test('create a page, type and use the slash menu', async ({ page }) => {
  await page.goto('/?blank');

  await page.getByRole('button', { name: 'Create your first page' }).click();
  const title = page.getByRole('textbox', { name: 'Page title' });
  await expect(title).toBeFocused();
  await title.fill('Trip plan');
  await expect(page.getByRole('tree', { name: 'Pages' }).getByText('Trip plan')).toBeVisible();

  await title.press('Enter');
  const editor = page.getByLabel('Page content');
  await expect(editor).toBeFocused();
  await page.keyboard.type('Pack the tent');

  await page.keyboard.press('Enter');
  await page.keyboard.type('/check');
  const menu = page.getByRole('listbox', { name: 'Insert a block' });
  await expect(menu.getByRole('option', { name: /Checklist/ })).toBeVisible();
  await page.keyboard.press('Enter');
  await expect(menu).toBeHidden();
  await page.keyboard.type('Buy gas');

  await expect(editor.locator('p').first()).toHaveText('Pack the tent');
  await expect(editor.locator('li[data-type="taskItem"] > div')).toHaveText('Buy gas');
  await expect(editor).not.toContainText('/check');

  await page.keyboard.press('Enter');
  await page.keyboard.press('Enter');
  await page.keyboard.type('## Packing');
  await expect(editor.locator('h2')).toHaveText('Packing');
});

test('pages nest, and survive switching away and back', async ({ page }) => {
  await page.goto('/?blank');
  await page.getByRole('button', { name: 'Create your first page' }).click();
  await page.getByRole('textbox', { name: 'Page title' }).fill('Parent');

  await page.getByRole('treeitem', { name: /Parent/ }).getByRole('button', { name: 'Add a page inside' }).click();
  const title = page.getByRole('textbox', { name: 'Page title' });
  await expect(title).toBeFocused();
  await title.fill('Child');
  await title.press('Enter');
  await page.keyboard.type('Remember me');

  const tree = page.getByRole('tree', { name: 'Pages' });
  await expect(tree.getByRole('treeitem', { name: /Child/ })).toHaveAttribute('aria-level', '2');
  await expect(page.getByRole('navigation', { name: 'Location' })).toContainText('Parent');

  await tree.getByRole('treeitem', { name: 'Parent', exact: true }).click();
  await expect(title).toHaveValue('Parent');
  await tree.getByRole('treeitem', { name: 'Child', exact: true }).click();
  await expect(page.getByLabel('Page content')).toContainText('Remember me');
});

test('trash and restore a page', async ({ page }) => {
  await page.goto('/?blank');
  await page.getByRole('button', { name: 'Create your first page' }).click();
  await page.getByRole('textbox', { name: 'Page title' }).fill('Old notes');

  await page.getByRole('main').getByRole('button', { name: 'Page options' }).click();
  await page.getByRole('menuitem', { name: 'Move to trash' }).click();
  await expect(page.getByRole('tree', { name: 'Pages' })).toHaveCount(0);
  await expect(page.getByText('This page is in the trash.')).toBeVisible();

  await page.getByRole('button', { name: 'Restore' }).click();
  await expect(page.getByRole('tree', { name: 'Pages' }).getByText('Old notes')).toBeVisible();
});

test('drag pages to reorder and nest them', async ({ page }) => {
  await page.goto('/?blank');
  for (const name of ['One', 'Two', 'Three']) {
    await page.getByRole('button', { name: 'New page' }).first().click();
    await page.getByRole('textbox', { name: 'Page title' }).fill(name);
  }
  const tree = page.getByRole('tree', { name: 'Pages' });
  const row = (name: string) => tree.getByRole('treeitem', { name, exact: true });
  const order = () => tree.getByRole('treeitem').evaluateAll((items) => items.map((i) => i.querySelector('.title')?.textContent));
  await expect.poll(order).toEqual(['One', 'Two', 'Three']);

  const one = (await row('One').boundingBox())!;
  await row('Three').dragTo(row('One'), { targetPosition: { x: 20, y: 2 } });
  await expect.poll(order).toEqual(['Three', 'One', 'Two']);

  await row('Two').dragTo(row('One'), { targetPosition: { x: 20, y: one.height / 2 } });
  await expect(tree.getByRole('treeitem', { name: /Two/ })).toHaveAttribute('aria-level', '2');
});

test('a startup problem is explained instead of an empty window', async ({ page }) => {
  await page.goto('/?broken');
  const alert = page.getByRole('alert');
  await expect(alert.getByRole('heading', { name: "Folio couldn't open your notes" })).toBeVisible();
  await expect(alert).toContainText("Folio isn't allowed to write there.");
  await expect(alert).toContainText('Nothing has been deleted.');
});

test('a repaired database is reported once, after the notes open', async ({ page }) => {
  await page.goto('/?repaired');
  const dialog = page.getByRole('dialog', { name: 'Folio repaired your notes' });
  await expect(dialog).toContainText('Nothing was lost.');
  await expect(page.getByRole('textbox', { name: 'Page title' })).toHaveValue('Welcome to Folio');
  await dialog.getByRole('button', { name: 'OK' }).click();
  await expect(dialog).toBeHidden();
});
