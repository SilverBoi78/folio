import { expect, test, type Page } from '@playwright/test';

const tree = (page: Page) => page.getByRole('tree', { name: 'Pages' });
const childrenOf = (page: Page, name: string) =>
  tree(page)
    .getByRole('treeitem')
    .evaluateAll((rows, wanted) => {
      const level = (r: Element) => Number(r.getAttribute('aria-level'));
      const at = rows.findIndex((r) => r.getAttribute('aria-label') === wanted);
      if (at < 0) return [];
      const out: string[] = [];
      for (const r of rows.slice(at + 1)) {
        if (level(r) <= level(rows[at])) break;
        if (level(r) === level(rows[at]) + 1) out.push(r.getAttribute('aria-label') ?? '');
      }
      return out;
    }, name);
const title = (page: Page) => page.getByRole('textbox', { name: 'Page title' });
const editor = (page: Page) => page.getByLabel('Page content');
const sidebar = (page: Page) => page.getByRole('complementary', { name: 'Sidebar' });

async function newPage(page: Page, name: string) {
  await page.getByRole('button', { name: /^(New page|Create your first page)$/ }).first().click();
  await expect(title(page)).toBeFocused();
  await title(page).fill(name);
  await title(page).press('Enter');
  await expect(editor(page)).toBeFocused();
}

test.beforeEach(async ({ page }) => {
  await page.clock.setFixedTime(new Date(2026, 9, 1, 9, 30));
});

test('first launch opens a welcome page, with starter templates', async ({ page }) => {
  await page.goto('/');
  await expect(title(page)).toHaveValue('Welcome to Folio');
  await expect(editor(page).locator('time.due')).toHaveText('Today');
  await expect(tree(page).getByRole('treeitem', { name: /Templates/ })).toBeVisible();

  await sidebar(page).getByRole('button', { name: 'Tasks' }).click();
  await expect(page.getByRole('tab', { name: /To do/ })).toContainText('3');
  await expect(page.getByRole('region', { name: 'Welcome to Folio' }).getByRole('listitem')).toHaveCount(3);

  await sidebar(page).getByRole('button', { name: 'New', exact: true }).click();
  const menu = page.getByRole('dialog', { name: 'New' });
  await expect(menu.getByRole('button')).toHaveText([/Page/, /Database/, /Meeting \{\{date\}\}$/, /Project brief$/, /Weekly review \{\{date\}\}$/]);
  await menu.getByRole('button', { name: /Meeting/ }).click();
  await expect(title(page)).toHaveValue('Meeting 2026-10-01');
  await expect(editor(page)).toContainText('When: 2026-10-01 at 09:30');
});

test('@ gives tasks a due date, and the Tasks view checks them off in place', async ({ page }) => {
  await page.goto('/?blank');
  await newPage(page, 'Garden');
  await page.keyboard.type('[] Buy seeds');
  await newPage(page, 'Chores');
  await page.keyboard.type('[] Water plants @tom');
  const dates = page.getByRole('listbox', { name: 'Pick a due date' });
  await expect(dates.getByRole('option')).toHaveText([/Tomorrow/]);
  await page.keyboard.press('Enter');
  await page.keyboard.press('Enter');
  await page.keyboard.type('Pay rent @oct 5');
  await expect(dates.getByRole('option').first()).toContainText('Monday, October 5, 2026');
  await page.keyboard.press('Enter');
  await expect(editor(page).locator('time.due')).toHaveText(['Tomorrow', 'Monday']);
  await page.keyboard.type('@ the bank');
  await expect(dates).toBeHidden();

  await sidebar(page).getByRole('button', { name: 'Tasks' }).click();
  await expect(page.getByRole('navigation', { name: 'Location' })).toHaveText('Tasks');
  const groups = page.locator('section.group');
  await expect(groups.locator('.page .name')).toHaveText(['Chores', 'Garden']);
  const chores = page.getByRole('region', { name: 'Chores' });
  await expect(chores.getByRole('listitem')).toHaveCount(2);
  await expect(chores.getByRole('listitem').first()).toContainText('Water plants');
  await expect(chores.locator('time.due')).toHaveText(['Tomorrow', 'Monday']);

  const rent = chores.getByRole('listitem').filter({ hasText: 'Pay rent' });
  await rent.getByRole('checkbox').click();
  await expect(rent.getByRole('checkbox')).toHaveAttribute('aria-checked', 'true');
  await expect(page.getByRole('tab', { name: /To do/ })).toContainText('2');
  await page.getByRole('tab', { name: /Done/ }).click();
  await expect(page.locator('section.group .text')).toHaveText(['Pay rent @ the bank']);
  await page.getByRole('tab', { name: /To do/ }).click();

  await chores.getByRole('button', { name: 'Water plants' }).click();
  await expect(title(page)).toHaveValue('Chores');
  await expect(editor(page).locator('li[data-checked="true"]')).toContainText('Pay rent');
  await expect(editor(page).locator('li[data-checked="false"]')).toContainText('Water plants');

  await editor(page).locator('time.due').first().click();
  const picker = page.getByRole('dialog', { name: 'Due date' });
  await picker.getByRole('button', { name: 'Thursday, October 8, 2026' }).click();
  await expect(editor(page).locator('time.due').first()).toHaveText('Oct 8');
  await editor(page).locator('time.due').first().click();
  await picker.getByRole('button', { name: 'Remove' }).click();
  await expect(editor(page).locator('time.due')).toHaveText(['Monday']);
});

test('Today opens a daily note under Journal, and the calendar moves between days', async ({ page }) => {
  await page.goto('/?blank');
  await newPage(page, 'Day plan');
  await page.keyboard.type('## Top three');
  await page.getByRole('button', { name: 'Page options' }).last().click();
  await page.getByRole('menuitem', { name: 'Use as template' }).click();
  await expect(page.getByRole('note')).toContainText('This page is a template');

  await page.keyboard.press('Control+j');
  await expect(title(page)).toHaveValue('2026-10-01');
  await expect(page.getByRole('navigation', { name: 'Location' })).toContainText('Journal');
  await expect(editor(page)).toBeFocused();
  await page.keyboard.type('Coffee with Ana');

  await page.getByRole('button', { name: /Jump to another day/ }).click();
  await page.getByRole('dialog', { name: 'Jump to a day' }).getByRole('button', { name: /Monday, September 28, 2026/ }).click();
  await expect(title(page)).toHaveValue('2026-09-28');
  await expect.poll(() => childrenOf(page, 'Journal')).toEqual(['2026-10-01', '2026-09-28']);

  await page.getByRole('button', { name: 'Next daily note' }).click();
  await expect(title(page)).toHaveValue('2026-10-01');
  await expect(editor(page)).toContainText('Coffee with Ana');
  await expect(page.getByRole('button', { name: 'Next daily note' })).toBeDisabled();
  await page.getByRole('button', { name: 'Previous daily note' }).click();
  await expect(title(page)).toHaveValue('2026-09-28');

  await sidebar(page).getByRole('button', { name: 'Settings' }).click();
  await page.getByRole('combobox', { name: 'New days start from' }).selectOption({ label: 'Day plan' });
  await page.keyboard.press('Escape');
  await page.getByRole('button', { name: /Jump to another day/ }).click();
  await page.getByRole('dialog', { name: 'Jump to a day' }).getByRole('button', { name: /Friday, October 2, 2026/ }).click();
  await expect(title(page)).toHaveValue('2026-10-02');
  await expect(editor(page).locator('h2')).toHaveText('Top three');

  await page.getByRole('button', { name: 'Today', exact: true }).click();
  await expect(title(page)).toHaveValue('2026-10-01');
  await expect.poll(() => childrenOf(page, 'Journal')).toEqual(['2026-10-02', '2026-10-01', '2026-09-28']);
});

test('a page becomes a template, used from the sidebar and from /', async ({ page }) => {
  await page.goto('/?blank');
  await newPage(page, 'Standup {{date}}');
  await page.keyboard.type('Notes for {{title}}');
  await tree(page).getByRole('treeitem', { name: /Standup/ }).hover();
  await tree(page).getByRole('treeitem', { name: /Standup/ }).getByRole('button', { name: 'Add a page inside' }).click();
  await title(page).fill('Agenda');
  await tree(page).getByRole('treeitem', { name: /^Standup/ }).click();
  await page.getByRole('button', { name: 'Page options' }).last().click();
  await page.getByRole('menuitem', { name: 'Use as template' }).click();
  await expect(page.getByRole('note')).toContainText('This page is a template');
  await expect(editor(page).locator('.template-var')).toHaveText('{{title}}');

  await sidebar(page).getByRole('button', { name: 'New', exact: true }).click();
  await page.getByRole('dialog', { name: 'New' }).getByRole('button', { name: /Standup \{\{date\}\}/ }).click();
  await expect(title(page)).toHaveValue('Standup 2026-10-01');
  await expect(editor(page)).toHaveText('Notes for Standup 2026-10-01');
  await expect(page.getByRole('note')).toBeHidden();
  await expect.poll(() => childrenOf(page, 'Standup 2026-10-01')).toEqual(['Agenda']);

  await newPage(page, 'Retro');
  await page.keyboard.type('/stand');
  const slash = page.getByRole('listbox', { name: 'Insert a block' });
  await expect(slash.getByRole('option')).toHaveText([/Standup \{\{date\}\}/]);
  await page.keyboard.press('Enter');
  await expect(editor(page)).toHaveText('Notes for Retro');
  await expect.poll(() => childrenOf(page, 'Retro')).toEqual(['Agenda']);

  await tree(page).getByRole('treeitem', { name: /^Standup \{\{date\}\}/ }).click();
  await page.getByRole('note').getByRole('button', { name: 'Stop using as template' }).click();
  await expect(page.getByRole('note')).toBeHidden();
  await sidebar(page).getByRole('button', { name: 'New', exact: true }).click();
  await expect(page.getByRole('dialog', { name: 'New' })).toContainText('No templates yet');
});
