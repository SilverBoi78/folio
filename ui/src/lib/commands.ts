import type { AppearanceStore } from './appearance.svelte';
import type { Style, ThemePreference } from './appearance';
import { exportPage, exportWorkspace, importFolder, printPage } from './portability';
import type { AppUi } from './ui.svelte';
import { addStarterTemplates } from './workspace/starter';
import { databaseOf } from './workspace/pages';
import { displayTitle } from './workspace/workspace.svelte';

export interface Command {
  id: string;
  title: string;
  keywords?: string[];
  shortcut?: string;
  run: () => void | Promise<void>;
}

export interface CommandContext {
  ui: AppUi;
  appearance: AppearanceStore;
  toggleSidebar: () => void;
  openSettings: () => void;
  openTrash: () => void;
  openShortcuts: () => void;
}

const THEMES: [ThemePreference, string][] = [
  ['dark', 'Dark'],
  ['light', 'Light'],
  ['system', 'Match the system'],
];

const EDITS = new Set([
  'new-page',
  'new-database',
  'new-subpage',
  'rename',
  'icon',
  'unmake-template',
  'make-template',
  'trash-page',
  'restore',
  'import',
  'starter-templates',
]);

const STYLES: [Style, string][] = [
  ['graphite', 'Graphite'],
  ['paper', 'Paper'],
  ['soft', 'Soft'],
];

export function buildCommands(ctx: CommandContext): Command[] {
  const { ui, appearance } = ctx;
  const ws = ui.workspace;
  const page = ui.currentId && ws.byId.has(ui.currentId) ? ui.currentId : null;
  const trashed = page ? ws.isTrashed(page) : false;

  const list: Command[] = [
    { id: 'new-page', title: 'New page', shortcut: 'Ctrl+N', keywords: ['create', 'add'], run: () => ui.newPage() },
    {
      id: 'new-database',
      title: 'New database',
      keywords: ['table', 'board', 'kanban', 'spreadsheet', 'list', 'tracker', 'create'],
      run: () => void ui.newDatabase(),
    },
    {
      id: 'today',
      title: 'Open today’s daily note',
      shortcut: 'Ctrl+J',
      keywords: ['journal', 'daily', 'diary', 'date', 'today'],
      run: () => ui.openDaily(),
    },
    {
      id: 'tasks',
      title: 'Show all tasks',
      keywords: ['todo', 'checklist', 'checkbox', 'due', 'tasks'],
      run: () => ui.openTasks(),
    },
  ];
  for (const t of ws.canEdit ? ws.templates : []) {
    list.push({
      id: `new-from-${t.id}`,
      title: `New page from template: ${displayTitle(t)}`,
      keywords: ['template', 'create', 'copy'],
      run: () => void ui.newFromTemplate(t.id),
    });
  }
  if (page && !trashed) {
    list.push(
      { id: 'new-subpage', title: 'New page inside this one', keywords: ['subpage', 'child', 'nested'], run: () => ui.newPage(page) },
      {
        id: 'rename',
        title: 'Rename this page',
        keywords: ['title'],
        run: () => {
          ui.focusTitleFor = page;
        },
      },
      { id: 'icon', title: 'Change this page’s icon', keywords: ['emoji'], run: () => openIconPicker(ui, page) },
      ...(ws.byId.get(page)?.kind === 'template'
        ? [{ id: 'unmake-template', title: 'Stop using this page as a template', keywords: ['template'], run: () => ui.run('unmake-template', page) }]
        : ws.byId.get(page)?.kind === 'page' && !databaseOf(ws.byId, page) && ws.journalId !== page
          ? [{ id: 'make-template', title: 'Use this page as a template', keywords: ['template', 'reuse', 'copy'], run: () => ui.run('make-template', page) }]
          : []),
      { id: 'trash-page', title: 'Move this page to trash', keywords: ['delete', 'remove'], run: () => ui.run('trash', page) },
      {
        id: 'export-page-markdown',
        title: 'Export this page as Markdown',
        keywords: ['download', 'save', 'file', 'md', 'copy'],
        run: () => exportPage(ui, page, 'markdown'),
      },
      {
        id: 'export-page-html',
        title: 'Export this page as HTML',
        keywords: ['download', 'save', 'file', 'web', 'share'],
        run: () => exportPage(ui, page, 'html'),
      },
      {
        id: 'print',
        title: 'Print or save this page as PDF',
        shortcut: 'Ctrl+P',
        keywords: ['pdf', 'paper', 'export'],
        run: () => printPage(ui),
      },
    );
  }
  if (page && ws.byId.get(page)?.trashedAt != null) {
    list.push({ id: 'restore', title: 'Restore this page', keywords: ['undelete', 'trash'], run: () => ui.run('restore', page) });
  }
  list.push(
    {
      id: 'go-to',
      title: 'Go to page…',
      shortcut: 'Ctrl+K',
      keywords: ['switch', 'open', 'find', 'quick'],
      run: () => {
        ui.palette = 'pages';
      },
    },
    { id: 'search', title: 'Search all pages', shortcut: 'Ctrl+Shift+F', keywords: ['find', 'text', 'full'], run: () => ui.openSearch() },
    { id: 'sidebar', title: 'Show or hide the sidebar', shortcut: 'Ctrl+\\', keywords: ['toggle', 'panel'], run: ctx.toggleSidebar },
    { id: 'settings', title: 'Open settings', shortcut: 'Ctrl+,', keywords: ['preferences', 'appearance', 'options'], run: ctx.openSettings },
    { id: 'trash', title: 'Open trash', keywords: ['deleted', 'restore', 'bin'], run: ctx.openTrash },
    {
      id: 'shortcuts',
      title: 'Show keyboard shortcuts',
      shortcut: 'Ctrl+/',
      keywords: ['keys', 'hotkeys', 'help', 'cheat sheet', 'keyboard'],
      run: ctx.openShortcuts,
    },
    {
      id: 'import',
      title: 'Import a Markdown folder…',
      keywords: ['obsidian', 'vault', 'md', 'files', 'notes'],
      run: () => importFolder(ui),
    },
    {
      id: 'export-all-markdown',
      title: 'Export all pages as Markdown',
      keywords: ['backup', 'download', 'folder', 'obsidian', 'md'],
      run: () => exportWorkspace(ui, 'markdown'),
    },
    {
      id: 'export-all-html',
      title: 'Export all pages as HTML',
      keywords: ['backup', 'download', 'website', 'web'],
      run: () => exportWorkspace(ui, 'html'),
    },
    {
      id: 'mirror',
      title: 'Keep a Markdown copy in a folder…',
      keywords: ['mirror', 'sync', 'backup', 'obsidian', 'git', 'files'],
      run: ctx.openSettings,
    },
  );
  for (const other of ui.workspaces.filter((w) => w.id !== ws.info.id)) {
    list.push({
      id: `switch-${other.id}`,
      title: `Switch to workspace: ${other.name}`,
      keywords: ['workspace', 'switch', 'shared', 'team', other.kind === 'local' ? 'private' : 'server'],
      run: () => ui.switchTo(other.id),
    });
  }
  if (ui.folio) {
    if (ws.shared) {
      list.push({
        id: 'share',
        title: 'Share this workspace…',
        keywords: ['invite', 'members', 'people', 'collaborate', 'roles', 'link'],
        run: () => {
          ui.dialog = { kind: 'share' };
        },
      });
    }
    list.push(
      {
        id: 'new-shared-workspace',
        title: 'New shared workspace…',
        keywords: ['team', 'collaborate', 'server', 'sync', 'create'],
        run: () => {
          ui.dialog = { kind: 'new-workspace' };
        },
      },
      {
        id: 'join-invite',
        title: 'Join with an invite link…',
        keywords: ['invite', 'accept', 'link', 'team', 'shared'],
        run: () => {
          ui.dialog = { kind: 'invite' };
        },
      },
      {
        id: 'add-server',
        title: 'Add a server and sign in…',
        keywords: ['account', 'login', 'sign in', 'sync', 'server', 'self-host'],
        run: () => {
          ui.dialog = { kind: 'sign-in' };
        },
      },
    );
  }
  if (ui.tagFilter) {
    const tag = ui.tagFilter;
    list.push({ id: 'clear-tag', title: `Stop showing only #${tag}`, keywords: ['tag', 'filter', 'clear'], run: () => ui.filterByTag(null) });
  }
  for (const [theme, label] of THEMES) {
    list.push({
      id: `theme-${theme}`,
      title: `Theme: ${label}`,
      keywords: ['appearance', 'dark', 'light', 'mode', 'color'],
      run: () => appearance.setTheme(theme),
    });
  }
  for (const [style, label] of STYLES) {
    list.push({ id: `style-${style}`, title: `Style: ${label}`, keywords: ['appearance', 'look', 'font'], run: () => appearance.setStyle(style) });
  }
  const wide = appearance.width === 'wide';
  list.push(
    {
      id: 'width',
      title: wide ? 'Use narrow pages' : 'Use wide pages',
      keywords: ['width', 'layout', 'appearance'],
      run: () => appearance.setWidth(wide ? 'narrow' : 'wide'),
    },
    {
      id: 'starter-templates',
      title: 'Add the starter templates',
      keywords: ['template', 'meeting', 'project', 'weekly', 'review', 'examples'],
      run: async () => {
        const id = await addStarterTemplates(ws);
        ui.open(id);
        ui.notify('Added Meeting notes, Project brief and Weekly review to a Templates page.');
      },
    },
    {
      id: 'rebuild-index',
      title: 'Rebuild search index',
      keywords: ['reindex', 'repair', 'search', 'backlinks', 'tags'],
      run: () => ui.rebuildIndex(),
    },
  );
  return ws.canEdit ? list : list.filter((c) => !EDITS.has(c.id));
}

function openIconPicker(ui: AppUi, pageId: string) {
  const anchor = document.querySelector<HTMLElement>('.page .page-icon, .page .add-icon');
  if (anchor) ui.iconPicker = { pageId, anchor };
}
