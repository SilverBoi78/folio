import { expect, test, type Page } from '@playwright/test';

const sidebar = (page: Page) => page.getByRole('complementary', { name: 'Sidebar' });
const tree = (page: Page) => page.getByRole('tree', { name: 'Pages' });
const title = (page: Page) => page.getByRole('textbox', { name: 'Page title' });
const editor = (page: Page) => page.getByLabel('Page content');
const switcher = (page: Page) => sidebar(page).getByRole('button', { name: 'Switch workspace' });
const dialog = (page: Page, name: string | RegExp) => page.getByRole('dialog', { name });
const PIN = 'ab'.repeat(32);

async function newPage(page: Page, name: string, parent?: string) {
  await expect(page.getByRole('main')).toBeVisible();
  if (parent) {
    await tree(page).getByRole('treeitem', { name: parent }).hover();
    await tree(page).getByRole('treeitem', { name: parent }).getByRole('button', { name: 'Add a page inside' }).click();
  } else await page.keyboard.press('Control+n');
  await expect(title(page)).toBeFocused();
  await expect(title(page)).toHaveValue('');
  await title(page).fill(name);
  await title(page).press('Enter');
  await expect(editor(page)).toBeFocused();
}

async function signIn(page: Page) {
  await switcher(page).click();
  await dialog(page, 'Workspaces').getByRole('button', { name: 'Add a server' }).click();
  await dialog(page, 'Add a server').getByLabel('Server address').fill('notes.example.com');
  await page.keyboard.press('Enter');
  const form = dialog(page, 'Sign in to Folio server');
  await form.getByLabel('Username').fill('ann');
  await form.getByLabel('Password').fill('correct horse');
  await page.keyboard.press('Enter');
  await expect(dialog(page, "You're signed in")).toBeVisible();
}

test('after adding a server, offline notes can be brought along in one go', async ({ page }) => {
  await page.goto('/?blank');
  await newPage(page, 'Recipes');
  await newPage(page, 'Soup', 'Recipes');
  await page.keyboard.type('Leeks and potatoes');
  await signIn(page);
  await dialog(page, "You're signed in").getByRole('button', { name: 'Choose what to bring' }).click();

  const transfer = dialog(page, 'Copy or move pages');
  await expect(transfer.getByRole('combobox', { name: 'To', exact: true })).toContainText('Team notes (notes.example.com)');
  await transfer.getByRole('combobox', { name: 'To', exact: true }).selectOption({ label: 'A new workspace on notes.example.com…' });
  await expect(transfer).toContainText('Whoever runs notes.example.com can read');
  await expect(transfer.getByLabel('Name')).toHaveValue('Ann’s notes');
  await transfer.getByLabel('Name').fill('Everywhere');
  await transfer.getByRole('button', { name: 'Copy 2 pages' }).click();
  const done = dialog(page, 'Copied');
  await expect(done).toContainText('Copied 2 pages to Everywhere');
  await done.getByRole('button', { name: 'Open Everywhere' }).click();

  await expect(switcher(page)).toContainText('Everywhere');
  await tree(page).getByRole('treeitem', { name: 'Recipes' }).press('ArrowRight');
  await tree(page).getByRole('treeitem', { name: 'Soup' }).click();
  await expect(editor(page)).toContainText('Leeks and potatoes');
  await switcher(page).click();
  await dialog(page, 'Workspaces').getByRole('button', { name: /My Notes/ }).click();
  await expect(tree(page).getByRole('treeitem', { name: 'Recipes' })).toBeVisible();
});

test('one page moves from its menu into a page of a shared workspace', async ({ page }) => {
  await page.goto('/?blank');
  await newPage(page, 'Stays');
  await newPage(page, 'Trip');
  await page.keyboard.type('See [[Stays');
  await page.keyboard.press('Enter');
  await page.keyboard.type(' first');
  await newPage(page, 'Packing', 'Trip');
  await signIn(page);
  await dialog(page, "You're signed in").getByRole('button', { name: 'Team notes' }).click();
  await newPage(page, 'Plans');
  await switcher(page).click();
  await dialog(page, 'Workspaces').getByRole('button', { name: /My Notes/ }).click();

  await tree(page).getByRole('treeitem', { name: 'Trip' }).click({ button: 'right' });
  await page.getByRole('menuitem', { name: 'Copy or move to…' }).click();
  const transfer = dialog(page, 'Copy or move pages');
  await expect(transfer.getByLabel('Include 1 page inside it')).toBeChecked();
  await transfer.getByRole('combobox', { name: 'To', exact: true }).selectOption({ label: 'Team notes (notes.example.com)' });
  await transfer.getByRole('combobox', { name: 'Inside', exact: true }).selectOption({ label: 'Plans' });
  await transfer.getByRole('radio', { name: 'Move' }).click();
  await expect(transfer).toContainText('The originals go to the trash here.');
  await expect(transfer).toContainText('Everyone in Team notes will be able to read them.');
  await expect(transfer).toContainText('1 link to pages you’re leaving behind will turn into plain text.');
  await transfer.getByRole('button', { name: 'Move 2 pages' }).click();
  await dialog(page, 'Moved').getByRole('button', { name: 'Stay here' }).click();
  await expect(tree(page).getByRole('treeitem')).toHaveText(['Stays']);

  await switcher(page).click();
  await dialog(page, 'Workspaces').getByRole('button', { name: /Team notes/ }).click();
  await tree(page).getByRole('treeitem', { name: 'Plans' }).press('ArrowRight');
  await tree(page).getByRole('treeitem', { name: 'Trip' }).click();
  await expect(editor(page)).toHaveText('See Stays first');
});

test('chosen pages come back from a server into My Notes', async ({ page }) => {
  await page.goto('/?blank');
  await newPage(page, 'Mine');
  await signIn(page);
  await dialog(page, "You're signed in").getByRole('button', { name: 'Team notes' }).click();
  for (const name of ['Alpha', 'Beta', 'Gamma']) await newPage(page, name);
  await page.keyboard.press('Control+Shift+P');
  await page.keyboard.type('copy or move pages');
  await page.keyboard.press('Enter');

  const transfer = dialog(page, 'Copy or move pages');
  await expect(transfer.getByRole('combobox', { name: 'From', exact: true })).toContainText('Team notes');
  await expect(transfer.getByRole('combobox', { name: 'To', exact: true })).toHaveValue(/.+/);
  await expect(transfer.getByRole('button', { name: 'Copy 3 pages' })).toBeEnabled();
  await expect(transfer.getByLabel('Keep them together in a page called “Team notes”')).toBeChecked();
  await transfer.getByRole('radio', { name: 'Let me choose' }).click();
  await expect(transfer.getByRole('button', { name: 'Copy 0 pages' })).toBeDisabled();
  await transfer.getByLabel('Alpha').check();
  await transfer.getByLabel('Gamma').check();
  await transfer.getByRole('button', { name: 'Copy 2 pages' }).click();
  await dialog(page, 'Copied').getByRole('button', { name: 'Open My Notes' }).click();
  await expect(tree(page).getByRole('treeitem')).toHaveText(['Mine', 'Alpha', 'Gamma']);
});

test('a sign-in link opened from outside signs this device in', async ({ page }) => {
  await page.goto('/?blank');
  await expect(switcher(page)).toBeVisible();
  const open = (link: string) =>
    page.evaluate((l) => (window as unknown as { folioMock: { openLink: (link: string) => void } }).folioMock.openLink(l), link);
  await open(`https://203.0.113.9:8443/invite/device1#pin=${PIN}`);
  const device = dialog(page, 'Sign in on this device');
  await expect(device).toContainText('ann on https://203.0.113.9:8443');
  await expect(device.getByRole('button', { name: 'Sign in' })).toBeFocused();
  await page.keyboard.press('Enter');
  await expect(dialog(page, "You're signed in")).toContainText('as Ann');
  await page.keyboard.press('Escape');

  await open('https://notes.example.com/invite/reset1');
  const reset = dialog(page, 'Choose a new password');
  await expect(reset.getByRole('button', { name: 'Save and sign in' })).toBeDisabled();
  await reset.getByLabel('New password').fill('a better one');
  await reset.getByRole('button', { name: 'Save and sign in' }).click();
  await expect(dialog(page, "You're signed in")).toBeVisible();
});

test('an account can add and sign out devices, change its password and look after people', async ({ page }) => {
  await page.goto('/?blank');
  await signIn(page);
  await dialog(page, "You're signed in").getByRole('button', { name: 'Done' }).click();
  await page.keyboard.press('Control+,');
  await dialog(page, 'Settings').getByRole('button', { name: 'Manage…' }).click();

  const manage = dialog(page, 'Ann on notes.example.com');
  await expect(manage).toContainText('This device');
  await manage.getByRole('button', { name: 'Sign out Folio on old-pc' }).click();
  await expect(manage.getByText('Folio on old-pc')).toBeHidden();
  await manage.getByRole('button', { name: 'Add a device' }).click();
  await expect(manage.getByRole('img', { name: 'The sign-in link as a QR code' })).toBeVisible();
  await expect(manage.getByLabel('Sign-in link', { exact: true })).toHaveValue(/\/invite\/device/);

  await manage.getByRole('button', { name: 'Make a new password link for Bea' }).click();
  await expect(manage.getByRole('textbox', { name: 'New password link for Bea' })).toHaveValue(/\/invite\/reset/);
  await manage.getByRole('button', { name: 'Remove Bea' }).click();
  await expect(manage).toContainText('Press again to delete Bea’s account');
  await manage.getByRole('button', { name: 'Really remove Bea?' }).click();
  await expect(manage.getByText('bea ·')).toBeHidden();

  await manage.getByRole('button', { name: 'Change password' }).click();
  await manage.getByLabel('Current password').fill('wrong');
  await manage.getByLabel('New password', { exact: true }).fill('a better one');
  await manage.getByRole('button', { name: 'Change password' }).click();
  await expect(manage.getByRole('alert')).toHaveText("That isn't your current password.");
  await manage.getByLabel('Current password').fill('correct horse');
  await manage.getByRole('button', { name: 'Change password' }).click();
  await expect(page.locator('.editor-notice')).toContainText('Password changed');

  await manage.getByRole('button', { name: 'Delete account…' }).click();
  await manage.getByLabel('Password', { exact: true }).fill('a better one');
  await manage.getByRole('button', { name: 'Delete my account' }).click();
  await expect(manage).toBeHidden();
  await switcher(page).click();
  await expect(dialog(page, 'Workspaces').getByRole('button', { name: /Team notes/ })).toHaveCount(0);
});
