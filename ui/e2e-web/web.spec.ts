import AxeBuilder from '@axe-core/playwright';
import { expect, test, type Browser, type BrowserContext, type Page } from '@playwright/test';

const PASSWORD = 'correct horse';
const title = (page: Page) => page.getByRole('textbox', { name: 'Page title' });
const editor = (page: Page) => page.getByLabel('Page content');
const tree = (page: Page) => page.getByRole('tree', { name: 'Pages' });
const row = (page: Page, name: string) => tree(page).getByRole('treeitem', { name, exact: true });
const switcher = (page: Page) => page.getByRole('button', { name: 'Switch workspace' });
const synced = (page: Page) => expect(page.getByRole('button', { name: 'Sync: Synced' })).toBeVisible({ timeout: 15_000 });

let people = 0;
async function account(page: Page, name = 'Ann'): Promise<string> {
  const username = `${name.toLowerCase()}${Date.now().toString(36)}${people++}${Math.floor(Math.random() * 1e6).toString(36)}`;
  const made = await page.request.post('/api/v1/signup', { data: { username, name, password: PASSWORD } });
  expect(made.status()).toBe(201);
  return username;
}

async function signIn(page: Page, username: string, keep = false) {
  await page.goto('/');
  await page.getByLabel('Username').fill(username);
  await page.getByLabel('Password').fill(PASSWORD);
  if (keep) await page.getByRole('checkbox', { name: /Keep my notes/ }).check();
  await page.getByRole('button', { name: 'Sign in' }).click();
  await expect(switcher(page)).toBeVisible({ timeout: 15_000 });
}

async function newPage(page: Page, name: string, text = '') {
  await page.keyboard.press('Alt+n');
  await expect(title(page)).toBeFocused();
  await expect(title(page)).toHaveValue('');
  await title(page).fill(name);
  await title(page).press('Enter');
  await expect(editor(page)).toBeFocused();
  if (text) await page.keyboard.type(text);
}

async function signOut(page: Page) {
  await page.keyboard.press('Control+,');
  await page.getByRole('button', { name: 'Sign out', exact: true }).click();
  await page.getByRole('button', { name: 'Sign out?' }).click();
  await expect(page.getByRole('heading', { name: 'Sign in to Folio' })).toBeVisible();
}

const leftBehind = (page: Page) =>
  page.evaluate(async () => {
    const files: string[] = [];
    const root = await navigator.storage.getDirectory().catch(() => null);
    if (root) for await (const name of (root as unknown as { keys(): AsyncIterable<string> }).keys()) files.push(name);
    const keys = Object.keys(localStorage).filter((key) => key !== 'folio.appearance');
    return { files, keys, caches: await caches.keys() };
  });

const keepsNotes = (page: Page) => page.evaluate(() => JSON.parse(localStorage.getItem('folio.web') ?? '{}').keep === true);

const context = (browser: Browser): Promise<BrowserContext> => browser.newContext({ baseURL: 'http://localhost:4180' });

test('the sign-in page is accessible and explains a wrong password', async ({ page }) => {
  await page.goto('/');
  await expect(page.getByRole('heading', { name: 'Sign in to Folio' })).toBeVisible();
  const { violations } = await new AxeBuilder({ page }).withTags(['wcag2a', 'wcag2aa', 'wcag21aa', 'wcag22aa']).analyze();
  expect(violations.map((v) => `${v.id}: ${v.nodes.map((n) => n.html).join(' ')}`)).toEqual([]);
  await page.getByLabel('Username').fill(await account(page));
  await page.getByLabel('Password').fill('not this one');
  await page.keyboard.press('Enter');
  await expect(page.getByRole('alert')).toContainText("don't match");
});

test('on a shared computer notes come from the server and nothing is left behind', async ({ page }) => {
  const ann = await account(page);
  await signIn(page, ann);
  await expect(switcher(page)).toContainText('Ann’s notes');
  await newPage(page, 'Soup', 'Leeks and potatoes');
  await synced(page);
  expect((await leftBehind(page)).files).toEqual([]);

  await page.reload();
  await row(page, 'Soup').click();
  await expect(editor(page)).toHaveText('Leeks and potatoes');
  await page.keyboard.press('Control+Shift+f');
  await page.keyboard.type('potatoes');
  await expect(page.getByRole('main')).toContainText('Leeks and potatoes');

  await signOut(page);
  expect(await leftBehind(page)).toEqual({ files: [], keys: [], caches: [] });
  await page.reload();
  await expect(page.getByRole('heading', { name: 'Sign in to Folio' })).toBeVisible();
});

test('opening existing notes in another browser adds nothing to them', async ({ page, browser }) => {
  const ann = await account(page);
  await signIn(page, ann);
  await expect(tree(page).getByRole('treeitem')).toHaveCount(2);
  await synced(page);
  for (const keep of [false, true]) {
    const other = await context(browser);
    const second = await other.newPage();
    await signIn(second, ann, keep);
    await synced(second);
    await second.waitForTimeout(500);
    await expect(tree(second).getByRole('treeitem')).toHaveCount(2);
    await other.close();
  }
  await expect(tree(page).getByRole('treeitem')).toHaveCount(2);
});

test('a browser that cannot keep notes says so and still works', async ({ page }) => {
  await page.addInitScript(() => {
    navigator.storage.getDirectory = () => Promise.reject(new DOMException('no', 'SecurityError'));
  });
  await signIn(page, await account(page), true);
  await expect(page.locator('.editor-notice')).toContainText('can’t keep your notes here');
  await synced(page);
});

test('kept notes open and change without a connection, then sync', async ({ page, context: mine, browser, browserName }) => {
  const ann = await account(page);
  await signIn(page, ann, true);
  test.skip(browserName === 'webkit' && !(await keepsNotes(page)), 'This WebKit has no storage for keeping notes');
  await newPage(page, 'Plans', 'first line');
  await synced(page);
  await page.waitForFunction(() => navigator.serviceWorker.ready.then((r) => !!r.active));

  await mine.setOffline(true);
  await page.reload();
  await row(page, 'Plans').click();
  await expect(editor(page)).toHaveText('first line');
  await editor(page).click();
  await page.keyboard.press('Control+End');
  await page.keyboard.type(' and an offline one');
  await newPage(page, 'Made offline', 'on a train');
  await page.waitForTimeout(500);
  await page.reload();
  await row(page, 'Made offline').click();
  await expect(editor(page)).toHaveText('on a train');

  await mine.setOffline(false);
  await synced(page);
  const other = await context(browser);
  const second = await other.newPage();
  await signIn(second, ann);
  await row(second, 'Made offline').click();
  await expect(editor(second)).toHaveText('on a train');
  await row(second, 'Plans').click();
  await expect(editor(second)).toHaveText('first line and an offline one');
  await other.close();

  await signOut(page);
  expect(await leftBehind(page)).toEqual({ files: [], keys: [], caches: [] });
});

test('several tabs share one copy and any of them can close', async ({ page, context: mine }) => {
  const ann = await account(page);
  await signIn(page, ann, true);
  await newPage(page, 'Shared', 'one');
  const second = await mine.newPage();
  await second.goto('/');
  await row(second, 'Shared').click();
  await expect(editor(second)).toHaveText('one');
  const third = await mine.newPage();
  await third.goto('/');
  await row(third, 'Shared').click();

  await editor(third).click();
  await third.keyboard.press('Control+End');
  await third.keyboard.type(' two');
  await expect(editor(page)).toHaveText('one two');
  await expect(editor(second)).toHaveText('one two');

  await page.close();
  await third.keyboard.type(' three');
  await expect(editor(second)).toHaveText('one two three');
  await second.close();
  await third.keyboard.type(' four');
  await synced(third);
  await third.reload();
  await row(third, 'Shared').click();
  await expect(editor(third)).toHaveText('one two three four');
});

test('two people write on the same page at the same time', async ({ page, browser }) => {
  const ann = await account(page);
  await signIn(page, ann);
  await newPage(page, 'Trip', 'Pack: ');
  await page.getByRole('button', { name: 'Share' }).click();
  await page.getByRole('button', { name: 'Create invite link' }).click();
  const link = await page.getByRole('textbox', { name: 'Invite link' }).inputValue();
  await page.keyboard.press('Escape');

  const other = await context(browser);
  const bea = await other.newPage();
  await bea.goto(new URL(link).pathname);
  await expect(bea.getByRole('heading', { name: 'Join Ann’s notes' })).toBeVisible();
  await expect(bea.getByRole('link', { name: 'Open in the Folio app' })).toHaveAttribute('href', /^folio:\/\/open\?link=http/);
  await bea.getByLabel('Username').fill(`bea${Date.now().toString(36)}${Math.floor(Math.random() * 1e6)}`);
  await bea.getByLabel('Your name').fill('Bea');
  await bea.getByLabel('Password').fill(PASSWORD);
  await bea.getByRole('button', { name: 'Join' }).click();
  await row(bea, 'Trip').click();
  await expect(editor(bea)).toHaveText('Pack:');
  await expect(bea).toHaveURL('/');

  await editor(page).click();
  await page.keyboard.press('Control+End');
  await page.keyboard.type('boots');
  await expect(editor(bea)).toContainText('boots');
  const started = Date.now();
  await page.keyboard.type('Z');
  await bea.waitForFunction(() => document.querySelector('.prose')?.textContent?.includes('bootsZ'), null, { polling: 10 });
  const took = Date.now() - started;
  test.info().annotations.push({ type: 'live typing', description: `${took} ms` });
  expect(took).toBeLessThan(1000);
  await expect(page.locator('.collab-caret, .collaboration-carets__caret, [data-peer]').or(page.getByText('Bea').first()).first()).toBeVisible();
  await other.close();
});

test('images, exports and imports work in a browser', async ({ page, browserName }) => {
  const ann = await account(page);
  await signIn(page, ann, true);
  await newPage(page, 'Photos', 'Look: ');
  const png = Buffer.from('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNkYPhfDwAChwGA60e6kgAAAABJRU5ErkJggg==', 'base64');
  const picker = page.waitForEvent('filechooser');
  await page.keyboard.type('/image');
  await page.getByRole('option', { name: /Image/ }).first().click();
  await (await picker).setFiles({ name: 'dot.png', mimeType: 'image/png', buffer: png });
  const image = editor(page).locator('img[data-attachment]');
  const shown = () => image.evaluate((img: HTMLImageElement) => img.complete && img.naturalWidth > 0);
  await expect.poll(shown).toBe(true);
  await synced(page);
  await page.reload();
  await row(page, 'Photos').click();
  await expect.poll(shown).toBe(true);

  const download = page.waitForEvent('download');
  await page.keyboard.press('Control+Shift+p');
  await page.keyboard.type('export this page as markdown');
  await page.keyboard.press('Enter');
  expect((await download).suggestedFilename()).toBe('Photos.zip');

  test.skip(browserName === 'webkit', 'Playwright cannot pick folders in WebKit');
  const chooser = page.waitForEvent('filechooser');
  await page.keyboard.press('Control+Shift+p');
  await page.keyboard.type('import a markdown folder');
  await page.keyboard.press('Enter');
  await (await chooser).setFiles('../crates/core/fixtures/vault');
  await expect(page.locator('.editor-notice')).toContainText('Imported');
  await expect(row(page, 'vault')).toBeVisible();
});

test('signing this browser out from another device ends it here', async ({ page, browser }) => {
  const ann = await account(page);
  await signIn(page, ann);
  const other = await context(browser);
  const second = await other.newPage();
  await signIn(second, ann);
  await second.keyboard.press('Control+,');
  await second.getByRole('button', { name: 'Manage…' }).click();
  const manage = second.getByRole('dialog', { name: /Ann on/ });
  await manage.getByRole('button', { name: 'Change password' }).click();
  await manage.getByLabel('Current password').fill(PASSWORD);
  await manage.getByLabel('New password', { exact: true }).fill('something new');
  await manage.getByRole('button', { name: 'Change password' }).click();
  await expect(page.getByText('Your sign-in has ended')).toBeVisible({ timeout: 15_000 });
  await other.close();
});

test('on a phone, sign in, write a page and find it on another device', async ({ browser, browserName }) => {
  test.skip(browserName === 'firefox', 'Firefox can’t pretend to be a phone');
  const phone = await browser.newContext({
    baseURL: 'http://localhost:4180',
    viewport: { width: 360, height: 740 },
    screen: { width: 360, height: 740 },
    isMobile: true,
    hasTouch: true,
  });
  const page = await phone.newPage();
  const ann = await account(page);
  await page.goto('/');
  await page.getByLabel('Username').tap();
  await page.keyboard.type(ann);
  await page.getByLabel('Password').fill(PASSWORD);
  await page.getByRole('button', { name: 'Sign in' }).tap();
  const bar = page.getByRole('navigation', { name: 'Main' });
  await bar.getByRole('button', { name: 'New' }).tap({ timeout: 15_000 });
  await expect(title(page)).toBeFocused();
  await page.keyboard.type('Shopping');
  await page.keyboard.press('Enter');
  await page.getByRole('toolbar', { name: 'Writing' }).getByRole('button', { name: 'Checklist' }).tap();
  await page.keyboard.type('Oat milk');
  expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(360);

  const other = await context(browser);
  const desk = await other.newPage();
  await signIn(desk, ann);
  await row(desk, 'Shopping').click();
  await expect(editor(desk).getByRole('listitem')).toContainText('Oat milk');
  await editor(desk).getByRole('checkbox').check();
  await expect(editor(page).getByRole('checkbox')).toBeChecked();
  await other.close();
  await phone.close();
});
