import AxeBuilder from '@axe-core/playwright';
import { expect, test, type Page } from '@playwright/test';

test.use({ reducedMotion: 'reduce' });

const sidebar = (page: Page) => page.getByRole('complementary', { name: 'Sidebar' });
const tree = (page: Page) => page.getByRole('tree', { name: 'Pages' });
const title = (page: Page) => page.getByRole('textbox', { name: 'Page title' });

async function expectNoViolations(page: Page, view: string) {
  const { violations } = await new AxeBuilder({ page })
    .withTags(['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa', 'wcag22aa', 'best-practice'])
    .disableRules(['region'])
    .analyze();
  const found = violations.flatMap((v) => v.nodes.map((n) => `${view}: ${v.id} at ${n.target.join(' ')} (${v.help})`));
  expect(found).toEqual([]);
}

for (const style of ['graphite', 'paper', 'soft']) {
  for (const theme of ['dark', 'light']) {
    test(`the welcome page passes an accessibility audit in ${style} ${theme}`, async ({ page }) => {
      await page.addInitScript((a) => localStorage.setItem('folio.appearance', JSON.stringify(a)), { style, theme });
      await page.clock.setFixedTime(new Date(2026, 9, 1, 9, 30));
      await page.goto('/');
      await expect(title(page)).toHaveValue('Welcome to Folio');
      await expect(page.getByRole('heading', { level: 1, name: 'Welcome to Folio' })).toBeVisible();
      await expectNoViolations(page, `${style} ${theme}`);
    });
  }
}

test('every main view passes an accessibility audit', async ({ page }) => {
  await page.clock.setFixedTime(new Date(2026, 9, 1, 9, 30));
  await page.goto('/');
  await expect(title(page)).toHaveValue('Welcome to Folio');

  await page.keyboard.press('Control+k');
  await expect(page.getByRole('dialog')).toBeVisible();
  await expectNoViolations(page, 'quick switcher');
  await page.keyboard.press('Escape');

  await page.keyboard.press('Control+/');
  await expect(page.getByRole('dialog', { name: 'Keyboard shortcuts' })).toBeVisible();
  await expectNoViolations(page, 'shortcuts');
  await page.keyboard.press('Escape');

  await sidebar(page).getByRole('button', { name: 'Settings' }).click();
  await expectNoViolations(page, 'settings');
  await page.keyboard.press('Escape');

  await sidebar(page).getByRole('button', { name: 'Tasks' }).click();
  await expect(page.getByRole('tab', { name: /To do/ })).toBeVisible();
  await expectNoViolations(page, 'tasks');

  await page.keyboard.press('Control+t');
  await expect(page.getByRole('heading', { name: 'Recent pages' })).toBeVisible();
  await expectNoViolations(page, 'start');

  await page.keyboard.press('Control+Shift+P');
  await expect(page.getByRole('dialog', { name: 'Command palette' })).toBeVisible();
  await expectNoViolations(page, 'command palette');
  await page.keyboard.press('Escape');

  await sidebar(page).getByRole('button', { name: 'Trash' }).click();
  await expectNoViolations(page, 'trash');
  await page.keyboard.press('Escape');

  await page.keyboard.press('Control+Shift+F');
  await page.keyboard.type('folio');
  await expect(page.locator('.search mark').first()).toBeVisible();
  await expectNoViolations(page, 'search');

  await tree(page).getByRole('treeitem').first().click();
  await tree(page).getByRole('treeitem').first().getByRole('button', { name: 'Page options' }).click();
  await expect(page.getByRole('menu')).toBeVisible();
  await expectNoViolations(page, 'page menu');
  await page.keyboard.press('Escape');

  await sidebar(page).getByRole('button', { name: 'New', exact: true }).click();
  await expectNoViolations(page, 'new menu');
  await page.getByRole('dialog', { name: 'New' }).getByRole('button', { name: /Database/ }).click();
  await page.getByRole('button', { name: 'New row' }).click();
  await page.keyboard.type('First row');
  await page.keyboard.press('Escape');
  await expectNoViolations(page, 'database');
});

test('the server, sign-in and share dialogs pass an accessibility audit', async ({ page }) => {
  await page.goto('/');
  await expect(title(page)).toHaveValue('Welcome to Folio');
  await sidebar(page).getByRole('button', { name: /Switch workspace/ }).click();
  await page.getByRole('dialog', { name: 'Workspaces' }).getByRole('button', { name: 'Add a server' }).click();
  const add = page.getByRole('dialog', { name: 'Add a server' });
  await expectNoViolations(page, 'add a server');
  await add.getByLabel('Server address').fill('notes.example.com');
  await add.getByRole('button', { name: 'Continue' }).click();
  const signIn = page.getByRole('dialog', { name: 'Sign in to Folio server' });
  await signIn.getByLabel('Username').fill('ann');
  await signIn.getByLabel('Password').fill('correct horse');
  await signIn.getByRole('button', { name: 'Sign in' }).click();
  const done = page.getByRole('dialog', { name: "You're signed in" });
  await expectNoViolations(page, 'signed in');
  await done.getByRole('button', { name: 'Choose what to bring' }).click();
  const transfer = page.getByRole('dialog', { name: 'Copy or move pages' });
  await transfer.getByRole('radio', { name: 'Let me choose' }).click();
  await transfer.getByRole('checkbox', { name: 'Templates' }).check();
  await expectNoViolations(page, 'copy or move pages');
  await page.keyboard.press('Escape');
  await page.keyboard.press('Control+,');
  await page.getByRole('button', { name: 'Manage…' }).click();
  await page.getByRole('button', { name: 'Add a device' }).click();
  await expect(page.getByRole('img', { name: /QR code/ })).toBeVisible();
  await expectNoViolations(page, 'account');
  await page.keyboard.press('Escape');
  await sidebar(page).getByRole('button', { name: /Switch workspace/ }).click();
  await page.getByRole('dialog', { name: 'Workspaces' }).getByRole('button', { name: /Team notes/ }).click();
  await expect(sidebar(page).getByRole('button', { name: /Switch workspace/ })).toContainText('Team notes');

  await addPeer(page);
  await page.getByRole('button', { name: /^(New page|Create your first page)$/ }).first().click();
  await page.keyboard.type('Plans');
  await page.keyboard.press('Control+Shift+P');
  await page.keyboard.type('share this');
  await page.keyboard.press('Enter');
  await expect(page.getByRole('dialog', { name: /Share/ })).toBeVisible();
  await expectNoViolations(page, 'share');
});

async function addPeer(page: Page) {
  await page.evaluate(async () => {
    type Mock = { workspaces: () => Promise<{ id: string; name: string }[]>; peer: (ws: string, p: { name: string; color: string }) => Promise<number> };
    const mock = (window as unknown as { folioMock: Mock }).folioMock;
    const ws = (await mock.workspaces()).find((w) => w.name === 'Team notes')!;
    await mock.peer(ws.id, { name: 'Bea Brown', color: '#f76b15' });
  });
}

test('the page tree works from the keyboard alone', async ({ page }) => {
  await page.goto('/?blank');
  for (const name of ['Alpha', 'Beta', 'Gamma']) {
    await page.getByRole('button', { name: /^(New page|Create your first page)$/ }).first().click();
    await title(page).fill(name);
  }
  await tree(page).getByRole('treeitem', { name: 'Beta' }).hover();
  await tree(page).getByRole('treeitem', { name: 'Beta' }).getByRole('button', { name: 'Add a page inside' }).click();
  await title(page).fill('Beta child');

  const row = (name: string) => tree(page).getByRole('treeitem', { name, exact: true });
  await expect(tree(page).locator('[tabindex="0"]')).toHaveCount(1);
  await row('Beta child').focus();
  await page.keyboard.press('ArrowLeft');
  await expect(row('Beta')).toBeFocused();
  await page.keyboard.press('ArrowLeft');
  await expect(row('Beta')).toHaveAttribute('aria-expanded', 'false');
  await expect(row('Beta child')).toBeHidden();
  await page.keyboard.press('ArrowRight');
  await expect(row('Beta')).toHaveAttribute('aria-expanded', 'true');
  await page.keyboard.press('ArrowRight');
  await expect(row('Beta child')).toBeFocused();
  await page.keyboard.press('Home');
  await expect(row('Alpha')).toBeFocused();
  await page.keyboard.press('g');
  await expect(row('Gamma')).toBeFocused();

  await page.keyboard.press('ArrowUp');
  await page.keyboard.press('ArrowUp');
  await page.keyboard.press('Enter');
  await expect(title(page)).toHaveValue('Beta');
  await expect(row('Beta')).toHaveAttribute('aria-current', 'page');
  await expect(row('Beta')).toBeFocused();

  await page.keyboard.press('F2');
  await page.keyboard.type('Bravo');
  await page.keyboard.press('Enter');
  await expect(row('Bravo')).toBeFocused();
  await expect(title(page)).toHaveValue('Bravo');

  await page.keyboard.press('Shift+F10');
  await expect(page.getByRole('menu')).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(row('Bravo')).toBeFocused();

  await page.keyboard.press('End');
  await expect(row('Gamma')).toBeFocused();
  await page.keyboard.press('Delete');
  await expect(row('Gamma')).toHaveCount(0);
  await expect(row('Beta child')).toBeFocused();
  await expect(sidebar(page).getByRole('button', { name: /Trash/ })).toContainText('1');
});
