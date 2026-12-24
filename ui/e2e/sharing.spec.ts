import { expect, test, type Page } from '@playwright/test';

const sidebar = (page: Page) => page.getByRole('complementary', { name: 'Sidebar' });
const tree = (page: Page) => page.getByRole('tree', { name: 'Pages' });
const title = (page: Page) => page.getByRole('textbox', { name: 'Page title' });
const editor = (page: Page) => page.getByLabel('Page content');
const switcher = (page: Page) => sidebar(page).getByRole('button', { name: 'Switch workspace' });
const workspaces = (page: Page) => page.getByRole('dialog', { name: 'Workspaces' });

type Mock = {
  changeRole: (ws: string, role: string) => void;
  peer: (ws: string, peer: { name: string; color: string; pageId?: string | null }) => Promise<number>;
  backend: (ws: string) => { removePeer: (id: number) => void } | undefined;
  setStatus: (ws: string, status: { state: string; message?: string | null; retryInMs?: number | null }) => void;
  workspaces: () => Promise<{ id: string; name: string }[]>;
};

async function workspaceId(page: Page, name: string): Promise<string> {
  return page.evaluate(async (wanted) => {
    const mock = (window as unknown as { folioMock: Mock }).folioMock;
    return (await mock.workspaces()).find((w) => w.name === wanted)!.id;
  }, name);
}

async function signIn(page: Page) {
  await switcher(page).click();
  await workspaces(page).getByRole('button', { name: 'Add a server' }).click();
  const dialog = page.getByRole('dialog', { name: 'Add a server' });
  await dialog.getByLabel('Server address').fill('notes.example.com');
  await dialog.getByRole('button', { name: 'Continue' }).click();
  const signInDialog = page.getByRole('dialog', { name: 'Sign in to Folio server' });
  await signInDialog.getByLabel('Username').fill('ann');
  await signInDialog.getByLabel('Password').fill('correct horse');
  await signInDialog.getByRole('button', { name: 'Sign in' }).click();
  return page.getByRole('dialog', { name: "You're signed in" });
}

async function newPage(page: Page, name: string) {
  await page.getByRole('button', { name: /^(New page|Create your first page)$/ }).first().click();
  await expect(title(page)).toBeFocused();
  await title(page).fill(name);
  await title(page).press('Enter');
  await expect(editor(page)).toBeFocused();
}

test('signing in to a server adds its workspaces, kept apart from the private notes', async ({ page }) => {
  await page.goto('/?blank');
  await expect(switcher(page)).toContainText('My Notes');
  await expect(switcher(page)).toContainText('On this device');
  await newPage(page, 'Private diary');

  await switcher(page).click();
  await expect(workspaces(page).getByRole('button', { name: /My Notes/ })).toContainText('Private · stays here');
  await workspaces(page).getByRole('button', { name: 'Add a server' }).click();
  const add = page.getByRole('dialog', { name: 'Add a server' });
  await add.getByLabel('Server address').fill('nowhere.invalid');
  await add.getByRole('button', { name: 'Continue' }).click();
  await expect(add.getByRole('alert')).toContainText("Couldn't reach the server");
  await add.getByLabel('Server address').fill('notes.example.com');
  await add.getByRole('button', { name: 'Continue' }).click();

  const signInDialog = page.getByRole('dialog', { name: 'Sign in to Folio server' });
  await expect(signInDialog).toContainText('https://notes.example.com');
  await signInDialog.getByLabel('Username').fill('ann');
  await signInDialog.getByLabel('Password').fill('wrong');
  await signInDialog.getByRole('button', { name: 'Sign in' }).click();
  await expect(signInDialog.getByRole('alert')).toHaveText('Wrong username or password.');
  await signInDialog.getByLabel('Password').fill('correct horse');
  await signInDialog.getByRole('button', { name: 'Sign in' }).click();

  const done = page.getByRole('dialog', { name: "You're signed in" });
  await expect(done).toContainText('as Ann');
  await done.getByRole('button', { name: 'Team notes' }).click();
  await expect(done).toBeHidden();
  await expect(switcher(page)).toContainText('Team notes');
  await expect(switcher(page)).toContainText('Synced');
  await expect(page.getByRole('button', { name: 'Sync: Synced' })).toBeVisible();
  await expect(tree(page)).toHaveCount(0);

  await newPage(page, 'Shared plan');
  await expect(tree(page).getByRole('treeitem')).toHaveCount(1);

  await switcher(page).click();
  const menu = workspaces(page);
  await expect(menu).toContainText('notes.example.com · ann');
  await expect(menu.getByRole('button', { name: /Team notes/ })).toContainText('Synced · Owner');
  await menu.getByRole('button', { name: /My Notes/ }).click();
  await expect(tree(page).getByRole('treeitem')).toHaveText(['Private diary']);
  await expect(page.getByRole('status').filter({ hasText: 'Saved on this device' })).toBeVisible();

  await page.keyboard.press('Control+Shift+P');
  await page.keyboard.type('switch to');
  await page.getByRole('option', { name: /Switch to workspace: Team notes/ }).click();
  await expect(tree(page).getByRole('treeitem')).toHaveText(['Shared plan']);
  await expect(title(page)).toHaveValue('Shared plan');
});

test('an invite link as a viewer opens a read-only workspace', async ({ page }) => {
  await page.goto('/?blank');
  await switcher(page).click();
  await workspaces(page).getByRole('button', { name: 'Use a link' }).click();
  const paste = page.getByRole('dialog', { name: 'Use a link' });
  await paste.getByLabel('Link').fill('not a link');
  await paste.getByRole('button', { name: 'Continue' }).click();
  await expect(paste.getByRole('alert')).toContainText("doesn't look like a Folio link");
  await paste.getByLabel('Link').fill('https://notes.example.com/invite/view42');
  await paste.getByRole('button', { name: 'Continue' }).click();
  const join = page.getByRole('dialog', { name: 'Join a shared workspace' });
  await expect(join).toContainText('Bea invited you to view this workspace on Folio server.');
  await join.getByRole('tab', { name: 'Make an account' }).click();
  await join.getByLabel('Username').fill('vic');
  await join.getByLabel('Your name').fill('Vic Reader');
  await join.getByLabel('Password').fill('secret words');
  await join.getByRole('button', { name: 'Join' }).click();

  await expect(switcher(page)).toContainText('Book club');
  await expect(switcher(page)).toContainText('View only');
  await expect(page.getByText('View only').first()).toBeVisible();
  await tree(page).getByRole('treeitem', { name: /Reading list/ }).click();
  await expect(editor(page)).toContainText('Dune, then Piranesi.');
  await expect(editor(page)).toHaveAttribute('contenteditable', 'false');
  await expect(title(page)).toHaveAttribute('readonly', '');
  await expect(sidebar(page).getByRole('button', { name: 'New page' })).toHaveCount(0);

  await page.keyboard.press('Control+n');
  await expect(page.locator('.editor-notice')).toHaveText('You can only view this workspace.');
  await page.locator('header.topbar').getByRole('button', { name: 'Page options' }).click();
  await expect(page.getByRole('menuitem')).toHaveText([/Copy or move to/, /Export as Markdown/, /Export as HTML/, /Print or save as PDF/]);
  await page.keyboard.press('Escape');

  const ws = await workspaceId(page, 'Book club');
  await page.evaluate((ws) => (window as unknown as { folioMock: Mock }).folioMock.changeRole(ws, 'editor'), ws);
  await expect(page.locator('.editor-notice')).toHaveText('You can now edit “Book club”.');
  await expect(switcher(page)).not.toContainText('View only');
  await expect(editor(page)).toHaveAttribute('contenteditable', 'true');
});

test('a new shared workspace can be shared with an invite link and roles', async ({ page }) => {
  await page.goto('/?blank');
  const done = await signIn(page);
  await done.getByRole('button', { name: 'New shared workspace' }).click();
  const create = page.getByRole('dialog', { name: 'New shared workspace' });
  await create.getByLabel('Name').fill('Trip planning');
  await create.getByRole('button', { name: 'Create' }).click();
  await expect(switcher(page)).toContainText('Trip planning');

  await page.getByRole('button', { name: 'Share' }).click();
  const share = page.getByRole('dialog', { name: 'Share “Trip planning”' });
  const people = share.getByRole('listitem');
  await expect(people).toHaveCount(2);
  await expect(people.first()).toContainText('Ann (you)');
  await share.getByRole('combobox', { name: 'What invited people can do' }).selectOption('viewer');
  await share.getByRole('button', { name: 'Create invite link' }).click();
  await expect(share.getByRole('textbox', { name: 'Invite link' })).toHaveValue(/^https:\/\/notes\.example\.com\/invite\/view/);
  await expect(share).toContainText('It works once');

  await share.getByRole('combobox', { name: 'What Bea can do' }).selectOption('viewer');
  await expect(share.getByRole('combobox', { name: 'What Bea can do' })).toHaveValue('viewer');
  await share.getByRole('button', { name: 'Remove Bea' }).click();
  await expect(people).toHaveCount(1);
});

test('collaborators show up in the sidebar, the page header and as cursors', async ({ page }) => {
  await page.goto('/?blank');
  const done = await signIn(page);
  await done.getByRole('button', { name: 'Team notes' }).click();
  await newPage(page, 'Agenda');
  await page.keyboard.type('First item');
  const ws = await workspaceId(page, 'Team notes');
  const pageId = await page.evaluate(() => localStorage.getItem(Object.keys(localStorage).find((k) => k.startsWith('folio.lastPage:'))!));

  const peer = await page.evaluate(
    async ({ ws, pageId }) => {
      const mock = (window as unknown as { folioMock: Mock }).folioMock;
      return mock.peer(ws, { name: 'Bea Bloom', color: '#d6409f', pageId: JSON.parse(pageId!) });
    },
    { ws, pageId },
  );

  const here = sidebar(page).getByRole('list', { name: 'Here now' });
  await expect(here.getByRole('button')).toHaveText(/Bea Bloom\s*Agenda/);
  await expect(page.getByRole('group', { name: 'Also on this page' }).locator('.face')).toHaveText(['BB']);
  await expect(editor(page).locator('.collab-label')).toHaveText('Bea Bloom');

  await page.evaluate(
    ({ ws, peer }) => (window as unknown as { folioMock: Mock }).folioMock.backend(ws)!.removePeer(peer),
    { ws, peer },
  );
  await expect(here).toHaveCount(0);
  await expect(editor(page).locator('.collab-label')).toHaveCount(0);
});

test('the sync status says when a shared workspace is offline, and signing out removes it', async ({ page }) => {
  await page.goto('/?blank');
  const done = await signIn(page);
  await done.getByRole('button', { name: 'Team notes' }).click();
  const ws = await workspaceId(page, 'Team notes');

  await page.evaluate(
    (ws) =>
      (window as unknown as { folioMock: Mock }).folioMock.setStatus(ws, {
        state: 'offline',
        message: "Couldn't reach the server.",
        retryInMs: 4000,
      }),
    ws,
  );
  const status = page.getByRole('button', { name: 'Sync: Offline' });
  await expect(status).toBeVisible();
  await expect(status).toHaveAttribute('title', /saved on this device.*in 4s/);
  await expect(switcher(page)).toContainText('Offline');

  await page.evaluate((ws) => (window as unknown as { folioMock: Mock }).folioMock.setStatus(ws, { state: 'syncing' }), ws);
  await expect(page.getByRole('button', { name: 'Sync: Syncing…' })).toBeVisible();

  await page.keyboard.press('Control+,');
  const settings = page.getByRole('dialog', { name: 'Settings' });
  const account = settings.getByRole('region', { name: 'Servers and accounts' });
  await expect(account).toContainText('Folio server');
  await expect(account).toContainText('notes.example.com · Ann');
  await account.getByRole('button', { name: 'Sign out' }).click();
  await expect(account).toContainText('The copies of 1 shared workspace leave this device');
  await account.getByRole('button', { name: 'Sign out?' }).click();
  await expect(switcher(page)).toContainText('My Notes');
  await expect(page.locator('.editor-notice')).toContainText('no longer on this device');
});

test('pasting an invite link into Add a server goes straight to joining', async ({ page }) => {
  await page.goto('/?blank');
  await switcher(page).click();
  await workspaces(page).getByRole('button', { name: 'Add a server' }).click();
  const add = page.getByRole('dialog', { name: 'Add a server' });
  await add.getByLabel('Server address').fill('https://notes.example.com/invite/edit7');
  await add.getByRole('button', { name: 'Continue' }).click();
  const join = page.getByRole('dialog', { name: 'Join a shared workspace' });
  await expect(join).toContainText('Bea invited you to edit this workspace on Folio server.');
});

test('a server on the local network is added with the address it shows, fingerprint and all', async ({ page }) => {
  const pin = '45b8cc3aacd112cc8f91cee96941568c9a022a68098514236a77c2d71675fb6b';
  await page.goto('/?blank');
  await switcher(page).click();
  await workspaces(page).getByRole('button', { name: 'Add a server' }).click();
  const add = page.getByRole('dialog', { name: 'Add a server' });
  await add.getByLabel('Server address').fill('192.168.1.54:8443');
  await add.getByRole('button', { name: 'Continue' }).click();
  await expect(add.getByRole('alert')).toContainText('it ends in #pin=');

  await add.getByLabel('Server address').fill(`https://192.168.1.54:8443#pin=${pin}`);
  await add.getByRole('button', { name: 'Continue' }).click();
  const signInDialog = page.getByRole('dialog', { name: 'Sign in to Folio server' });
  await expect(signInDialog).toContainText('https://192.168.1.54:8443');
  await expect(signInDialog).not.toContainText(pin);
  await expect(signInDialog).toContainText('Checked against the fingerprint of its own certificate.');
  await signInDialog.getByLabel('Username').fill('ann');
  await signInDialog.getByLabel('Password').fill('correct horse');
  await signInDialog.getByRole('button', { name: 'Sign in' }).click();
  await expect(page.getByRole('dialog', { name: "You're signed in" })).toContainText('as Ann');
});
