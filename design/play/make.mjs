import { createRequire } from 'node:module';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const here = dirname(fileURLToPath(import.meta.url));
const require = createRequire(join(here, '../../ui/package.json'));
const { chromium } = require('@playwright/test');
const base = process.argv[2] ?? 'http://localhost:5173';
const PHONE = { width: 390, height: 760 };

const TRIP = `
<p>Three days, one small bag, and as much custard tart as possible. <span>#travel</span></p>
<h2>Before we leave</h2>
<ul data-type="taskList">
  <li data-type="taskItem" data-checked="true"><p>Book the tram tickets</p></li>
  <li data-type="taskItem" data-checked="true"><p>Tell Bea the flight number</p></li>
  <li data-type="taskItem" data-checked="false"><p>Pack the small camera</p></li>
  <li data-type="taskItem" data-checked="false"><p>Water the plants</p></li>
</ul>
<h2>Saturday</h2>
<ul><li><p>Walk up to the castle before it gets busy</p></li><li><p>Lunch by the river</p></li><li><p>Tile museum, open until 18:00</p></li></ul>
<blockquote><p>The best view is from the ferry.</p></blockquote>`;

const BREAD = `
<p>Makes one large loaf. Start the evening before.</p>
<h2>You need</h2>
<ul><li><p>500 g strong flour</p></li><li><p>350 g water</p></li><li><p>10 g salt</p></li><li><p>100 g starter</p></li></ul>
<h2>Steps</h2>
<ol><li><p>Mix, then rest for an hour</p></li><li><p>Fold four times</p></li><li><p>Leave overnight in the fridge</p></li></ol>`;

const browser = await chromium.launch();

async function open(theme) {
  const context = await browser.newContext({
    viewport: PHONE,
    deviceScaleFactor: 2.5,
    isMobile: true,
    hasTouch: true,
    reducedMotion: 'reduce',
  });
  await context.addInitScript((t) => localStorage.setItem('folio.appearance', JSON.stringify({ theme: t })), theme);
  const page = await context.newPage();
  page.setDefaultTimeout(8000);
  await page.goto(`${base}/?blank`);
  const main = page.getByRole('navigation', { name: 'Main' });
  const go = (name) => main.getByRole('button', { name, exact: true }).tap();
  const write = async (title, icon, html) => {
    await go('New');
    await page.getByRole('textbox', { name: 'Page title' }).fill(title);
    await page.getByRole('button', { name: 'Add icon' }).tap();
    await page.getByRole('dialog', { name: /icon/i }).getByText(icon, { exact: true }).first().tap();
    const content = page.getByLabel('Page content');
    await content.click();
    await content.evaluate((el, text) => {
      const data = new DataTransfer();
      data.setData('text/html', text);
      el.dispatchEvent(new ClipboardEvent('paste', { clipboardData: data, bubbles: true, cancelable: true }));
    }, html);
    await page.evaluate(() => document.activeElement?.blur());
    await page.waitForTimeout(700);
    await page.evaluate(() => document.querySelectorAll('main, main *').forEach((el) => (el.scrollTop = 0)));
    await page.waitForTimeout(200);
  };
  return { page, go, write };
}

const shots = {};
const keep = async (page, name) => {
  await page.waitForTimeout(400);
  shots[name] = `data:image/png;base64,${(await page.screenshot()).toString('base64')}`;
};

const dark = await open('dark');
await dark.write('Sourdough', '🍲', BREAD);
await dark.write('Lisbon in May', '✈️', TRIP);
await keep(dark.page, 'page');
await dark.page.evaluate(() =>
  window.folioMock.arrive({ kind: 'share', title: 'Bakeries near the river', text: 'https://example.com/bakeries', pictures: [], skipped: 0 }),
);
await dark.page.getByRole('dialog', { name: 'Add to Folio' }).waitFor();
await keep(dark.page, 'share');

const light = await open('light');
await light.write('Books to read', '📚', '<ul><li><p>Dune</p></li><li><p>Piranesi</p></li></ul>');
await light.write('Sourdough', '🍲', BREAD);
await light.write('Garden plan', '🌱', '<p>Tomatoes by the south wall. <span>#garden</span></p>');
await light.write('Lisbon in May', '✈️', TRIP);
await light.go('Pages');
await keep(light.page, 'pages');

const team = await open('light');
await team.go('Pages');
await team.page.getByRole('button', { name: 'Switch workspace' }).tap();
await team.page.getByRole('button', { name: 'Add a server' }).tap();
const sign = team.page.getByRole('dialog');
await sign.getByLabel('Server address').fill('notes.example.com');
await sign.getByRole('button', { name: 'Continue' }).tap();
await sign.getByLabel('Username').fill('ann');
await sign.getByLabel('Password').fill('correct horse');
await sign.getByRole('button', { name: 'Sign in' }).last().tap();
await sign.getByRole('button', { name: 'Team notes' }).tap();
await team.write('Lisbon in May', '✈️', TRIP);
await team.page.evaluate(async () => {
  const ws = JSON.parse(JSON.stringify(localStorage.getItem('folio.workspace'))).replaceAll('"', '');
  const last = Object.keys(localStorage).find((k) => k.startsWith('folio.lastPage:'));
  await window.folioMock.peer(ws, { name: 'Bea', color: '#b1357f', pageId: JSON.parse(localStorage.getItem(last)) });
});
await keep(team.page, 'together');

const start = await open('dark');
await start.write('Sourdough', '🍲', BREAD);
await start.write('Garden plan', '🌱', '<p>Tomatoes by the south wall. <span>#garden</span></p>');
await start.write('Lisbon in May', '✈️', TRIP);
await start.go('Start');
await keep(start.page, 'start');

const CAPTIONS = [
  ['page', 'dark', 'Notes that stay yours'],
  ['together', 'light', 'Write together, live'],
  ['share', 'dark', 'Save from any app'],
  ['pages', 'light', 'Everything in its place'],
  ['start', 'dark', 'Pick up where you left off'],
];
const SKINS = {
  dark: { back: '#16191e', ink: '#eef1f1', edge: '#3a4244' },
  light: { back: '#c9dfe9', ink: '#10252f', edge: '#9db8c4' },
};
const LOGO = `
  <path d="M340 236h262l142 142v410a40 40 0 0 1-40 40H340a40 40 0 0 1-40-40V276a40 40 0 0 1 40-40z" fill="#e6e8ec"/>
  <path d="M602 236v106a36 36 0 0 0 36 36h106z" fill="#a9b1c0"/>
  <rect x="384" y="468" width="268" height="40" rx="20" fill="#5b7cf0"/>
  <rect x="384" y="560" width="206" height="40" rx="20" fill="#9aa3b2"/>
  <rect x="384" y="652" width="240" height="40" rx="20" fill="#9aa3b2"/>`;

const context = await browser.newContext({ reducedMotion: 'reduce' });
const canvas = await context.newPage();
await canvas.goto(`${base}/?blank`);
await canvas.waitForTimeout(500);
const family = await canvas.evaluate(() => getComputedStyle(document.querySelector('h1, .title') ?? document.body).fontFamily);

async function draw(name, width, height, html) {
  await canvas.setViewportSize({ width, height });
  await canvas.evaluate((h) => (document.body.innerHTML = h), html);
  await canvas.evaluate(() => Promise.all([document.fonts.ready, ...[...document.images].map((i) => i.decode())]));
  await canvas.screenshot({ path: join(here, `${name}.png`) });
}

for (const [i, [shot, skin, caption]] of CAPTIONS.entries()) {
  const { back, ink, edge } = SKINS[skin];
  await draw(
    `phone-${i + 1}-${shot}`,
    1080,
    1920,
    `<div style="position:fixed;inset:0;background:${back};color:${ink};font-family:${family.replaceAll('"', "'")};text-align:center">
      <div style="padding-top:104px;font-size:72px;line-height:1.1;font-weight:700;letter-spacing:-0.03em">${caption}</div>
      <img src="${shots[shot]}" style="position:absolute;left:147px;top:290px;width:786px;border-radius:44px;box-shadow:0 0 0 3px ${edge}" />
    </div>`,
  );
}

await draw(
  'icon',
  512,
  512,
  `<svg xmlns="http://www.w3.org/2000/svg" viewBox="64 64 896 896" style="position:fixed;inset:0;background:#16191e">${LOGO}</svg>`,
);
await draw(
  'feature',
  1024,
  500,
  `<div style="position:fixed;inset:0;overflow:hidden;background:#16191e;color:#eef1f1;font-family:${family.replaceAll('"', "'")}">
    <div style="position:absolute;left:72px;top:140px;font-size:92px;line-height:1;font-weight:700;letter-spacing:-0.04em">Folio</div>
    <div style="position:absolute;left:76px;top:262px;width:440px;font-size:34px;line-height:1.3;color:#b4bfc1">Your notes, on your device and your own server.</div>
    <img src="${shots.page}" style="position:absolute;left:590px;top:70px;width:300px;border-radius:24px;box-shadow:0 0 0 2px #3a4244" />
    <img src="${shots.together}" style="position:absolute;left:800px;top:150px;width:300px;border-radius:24px;box-shadow:0 0 0 2px #3a4244" />
  </div>`,
);
await browser.close();
