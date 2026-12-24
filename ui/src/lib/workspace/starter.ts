import type { JSONContent } from '@tiptap/core';
import { today } from '../dates';
import type { Workspace } from './workspace.svelte';

type Mark = 'bold' | 'italic' | 'code';

const t = (text: string, ...marks: Mark[]): JSONContent => ({
  type: 'text',
  text,
  ...(marks.length ? { marks: marks.map((type) => ({ type })) } : {}),
});
const b = (text: string) => t(text, 'bold');
const p = (...content: JSONContent[]): JSONContent => (content.length ? { type: 'paragraph', content } : { type: 'paragraph' });
const h2 = (text: string): JSONContent => ({ type: 'heading', attrs: { level: 2 }, content: [t(text)] });
const bullets = (...items: JSONContent[][]): JSONContent => ({
  type: 'bulletList',
  content: items.map((content) => ({ type: 'listItem', content: [p(...content)] })),
});
const tasks = (...items: JSONContent[][]): JSONContent => ({
  type: 'taskList',
  content: items.map((content) => ({ type: 'taskItem', attrs: { checked: false }, content: [p(...content)] })),
});
const callout = (icon: string, ...content: JSONContent[]): JSONContent => ({ type: 'callout', attrs: { icon }, content: [p(...content)] });
const link = (pageId: string): JSONContent => ({ type: 'pageLink', attrs: { pageId } });
const due = (date: string): JSONContent => ({ type: 'dueDate', attrs: { date } });
const doc = (...content: JSONContent[]): JSONContent => ({ type: 'doc', content });

export interface Surroundings {
  touch: boolean;
  mirror: boolean;
}

export function welcomeContent(templatesId: string, date: string, { touch, mirror }: Surroundings = { touch: false, mirror: true }): JSONContent {
  return doc(
    p(t('Folio saves as you type. This page is an ordinary note: edit it, check things off, delete it when you’re done.')),
    h2('Write'),
    bullets(
      touch
        ? [t('Tap '), b('+'), t(' above the keyboard for headings, checklists, tables, images and databases.')]
        : [t('Type '), b('/'), t(' on an empty line for headings, checklists, tables, images and databases.')],
      [t('Type '), b('[['), t(' to link another page. Links follow renames, and every page shows what links to it.')],
      [t('Add '), b('#tags'), t(touch ? ' anywhere. They’re listed under your pages.' : ' anywhere. They’re listed in the sidebar.')],
    ),
    h2('Plan'),
    tasks(
      [t('Check this off')],
      [t('Type '), b('@'), t(' in a task to give it a due date, like this one '), due(date)],
      [t('Open '), b('Tasks'), t(touch ? ' under ' : ' in the sidebar'), ...(touch ? [b('Pages')] : []), t(' to see every checklist item in one place')],
    ),
    p(
      b('Today'),
      ...(touch ? [] : [t(' or '), t('Ctrl+J', 'code')]),
      t(' opens a note for the date, so there’s always somewhere to jot things down. '),
      t('Pages in '),
      link(templatesId),
      t(' start new pages for you: '),
      ...(touch ? [t('hold '), b('New'), t(' to pick one.')] : [t('use '), b('New'), t(' next to Pages, or type / and a template’s name.')]),
    ),
    h2('Find'),
    touch
      ? bullets(
          [b('Search'), t(' finds pages by name and by the words in them.')],
          [t('Swipe right for all your pages. Hold one to drag it somewhere else or see what you can do with it.')],
        )
      : bullets(
          [t('Ctrl+K', 'code'), t(' jumps to any page by its name. '), t('Ctrl+Shift+F', 'code'), t(' searches the text of every page.')],
          [t('Ctrl+Shift+P', 'code'), t(' lists every command with its shortcut, so you never need to remember one.')],
        ),
    callout(
      '💡',
      t('Your notes are never locked in. '),
      b('Settings'),
      t(
        mirror
          ? ' can keep a plain Markdown copy of every page in a folder, and import Obsidian vaults.'
          : ' can export every page as Markdown, and import Obsidian vaults.',
      ),
    ),
  );
}

export function templatesContent(): JSONContent {
  return doc(
    p(t('The pages in here are templates. Each one starts new pages with the same headings and checklists.')),
    bullets(
      [t('Use one from the '), b('New'), t(' menu next to Pages in the sidebar, or type '), b('/'), t(' and its name on any page.')],
      [t('Make your own: choose '), b('Use as template'), t(' in any page’s ⋯ menu.')],
      [t('{{date}}', 'code'), t(', '), t('{{time}}', 'code'), t(' and '), t('{{title}}', 'code'), t(' in a template are filled in when it’s used.')],
    ),
  );
}

export function meetingContent(): JSONContent {
  return doc(
    p(b('When: '), t('{{date}} at {{time}}')),
    p(b('Who: ')),
    h2('Agenda'),
    bullets([]),
    h2('Notes'),
    p(),
    h2('Action items'),
    tasks([]),
  );
}

export function projectContent(): JSONContent {
  return doc(
    callout('🎯', b('Goal: '), t('what does done look like, in one sentence?')),
    h2('Why'),
    p(t('Who is this for, and why now?', 'italic')),
    h2('Scope'),
    bullets([b('In: ')], [b('Out: ')]),
    h2('Milestones'),
    tasks([t('Plan')], [t('First version')], [t('Share it')]),
    h2('Open questions'),
    bullets([]),
  );
}

export function weeklyContent(): JSONContent {
  return doc(
    p(t('Week ending {{date}}', 'italic')),
    h2('What went well'),
    bullets([]),
    h2('What didn’t'),
    bullets([]),
    h2('Next week'),
    tasks([]),
  );
}

export async function addStarterTemplates(ws: Workspace, index?: number): Promise<string> {
  const folder = await ws.createWithContent({ title: 'Templates', icon: '🧩', index, content: templatesContent() });
  await ws.createWithContent({ parentId: folder, title: 'Meeting {{date}}', icon: '👥', kind: 'template', content: meetingContent() });
  await ws.createWithContent({ parentId: folder, title: 'Project brief', icon: '🚀', kind: 'template', content: projectContent() });
  await ws.createWithContent({ parentId: folder, title: 'Weekly review {{date}}', icon: '🔁', kind: 'template', content: weeklyContent() });
  await ws.meta.flush();
  return folder;
}

export async function welcome(ws: Workspace, around?: Surroundings, now = new Date()): Promise<string | null> {
  if (ws.settings.welcomed) return null;
  if (ws.pages.length) {
    ws.setSetting('welcomed', true);
    return null;
  }
  const welcomeId = crypto.randomUUID();
  const templates = await addStarterTemplates(ws);
  await ws.createWithContent({
    id: welcomeId,
    title: 'Welcome to Folio',
    icon: '👋',
    index: 0,
    content: welcomeContent(templates, today(now), around),
  });
  ws.setSetting('welcomed', true);
  await ws.meta.flush();
  return welcomeId;
}
