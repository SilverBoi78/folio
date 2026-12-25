import {
  AppWindow,
  ArrowLeft,
  ArrowLeftRight,
  ArrowRight,
  CalendarDays,
  Minimize2,
  Database,
  Eraser,
  FileCode,
  FileDown,
  FilePlus,
  FileUp,
  FolderInput,
  FolderSync,
  Keyboard,
  LayoutTemplate,
  Link2,
  ListTodo,
  Maximize2,
  Monitor,
  Moon,
  Palette,
  PanelLeft,
  PencilLine,
  Printer,
  RefreshCw,
  RotateCcw,
  ScanQrCode,
  Search,
  Server,
  Settings,
  Share2,
  Smile,
  Sun,
  TextSearch,
  Trash2,
  Undo2,
  UserPlus,
  Users,
  X,
  type LucideIcon,
} from '@lucide/svelte';
import type { AppearanceStore } from './appearance.svelte';
import type { Style, ThemePreference } from './appearance';
import { exportPage, exportWorkspace, importFolder, printPage, sharePage } from './portability';
import type { AppUi } from './ui.svelte';
import { addStarterTemplates } from './workspace/starter';
import { databaseOf } from './workspace/pages';
import { displayTitle } from './workspace/workspace.svelte';

export const COMMAND_GROUPS = ['This page', 'Create', 'Go to', 'Tabs', 'Workspaces and sharing', 'Look', 'Files', 'Upkeep'] as const;

export type CommandGroup = (typeof COMMAND_GROUPS)[number];

export interface Command {
  id: string;
  group: CommandGroup;
  icon: LucideIcon;
  title: string;
  keywords?: string[];
  shortcut?: string;
  run: () => void | Promise<void>;
}

export interface CommandContext {
  ui: AppUi;
  appearance: AppearanceStore;
  toggleSidebar: () => void;
  openSettings: (section?: 'files') => void;
  openTrash: () => void;
  openShortcuts: () => void;
}

const THEMES: [ThemePreference, string, LucideIcon][] = [
  ['dark', 'Dark', Moon],
  ['light', 'Light', Sun],
  ['system', 'Match the system', Monitor],
];

const STYLES: [Style, string][] = [
  ['graphite', 'Graphite'],
  ['paper', 'Paper'],
  ['soft', 'Soft'],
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

export function buildCommands(ctx: CommandContext): Command[] {
  const list = [
    ...pageCommands(ctx),
    ...createCommands(ctx),
    ...goToCommands(ctx),
    ...tabCommands(ctx),
    ...workspaceCommands(ctx),
    ...lookCommands(ctx),
    ...fileCommands(ctx),
    ...upkeepCommands(ctx),
  ];
  return ctx.ui.workspace.canEdit ? list : list.filter((c) => !EDITS.has(c.id));
}

function pageCommands({ ui }: CommandContext): Command[] {
  const ws = ui.workspace;
  const page = ui.currentId && ws.byId.has(ui.currentId) ? ui.currentId : null;
  if (!page) return [];
  const group: CommandGroup = 'This page';
  const meta = ws.byId.get(page);
  if (ws.isTrashed(page)) {
    if (meta?.trashedAt == null) return [];
    return [{ id: 'restore', group, icon: Undo2, title: 'Restore this page', keywords: ['undelete', 'trash'], run: () => ui.run('restore', page) }];
  }
  const list: Command[] = [
    { id: 'new-subpage', group, icon: FilePlus, title: 'New page inside this one', keywords: ['subpage', 'child', 'nested'], run: () => ui.newPage(page) },
    {
      id: 'rename',
      group,
      icon: PencilLine,
      title: 'Rename this page',
      keywords: ['title'],
      run: () => {
        ui.focusTitleFor = page;
      },
    },
    { id: 'icon', group, icon: Smile, title: 'Change this page’s icon', keywords: ['emoji'], run: () => openIconPicker(ui, page) },
  ];
  if (meta?.kind === 'template') {
    list.push({
      id: 'unmake-template',
      group,
      icon: LayoutTemplate,
      title: 'Stop using this page as a template',
      keywords: ['template'],
      run: () => ui.run('unmake-template', page),
    });
  } else if (meta?.kind === 'page' && !databaseOf(ws.byId, page) && ws.journalId !== page) {
    list.push({
      id: 'make-template',
      group,
      icon: LayoutTemplate,
      title: 'Use this page as a template',
      keywords: ['template', 'reuse', 'copy'],
      run: () => ui.run('make-template', page),
    });
  }
  if (ui.can.share) {
    const keywords = ['send', 'message', 'mail', 'copy'];
    list.push(
      { id: 'share-page-text', group, icon: Share2, title: 'Share this page as text…', keywords, run: () => sharePage(ui, page, 'markdown') },
      { id: 'share-page-file', group, icon: FileUp, title: 'Share this page as a file…', keywords, run: () => sharePage(ui, page, 'html') },
    );
  }
  list.push(
    {
      id: 'export-page-markdown',
      group,
      icon: FileDown,
      title: 'Export this page as Markdown',
      keywords: ['download', 'save', 'file', 'md', 'copy'],
      run: () => exportPage(ui, page, 'markdown'),
    },
    {
      id: 'export-page-html',
      group,
      icon: FileCode,
      title: 'Export this page as HTML',
      keywords: ['download', 'save', 'file', 'web', 'share'],
      run: () => exportPage(ui, page, 'html'),
    },
    {
      id: 'print',
      group,
      icon: Printer,
      title: 'Print or save this page as PDF',
      shortcut: 'Ctrl+P',
      keywords: ['pdf', 'paper', 'export'],
      run: () => printPage(ui),
    },
    { id: 'trash-page', group, icon: Trash2, title: 'Move this page to trash', keywords: ['delete', 'remove'], run: () => ui.run('trash', page) },
  );
  return list;
}

function createCommands({ ui }: CommandContext): Command[] {
  const ws = ui.workspace;
  const group: CommandGroup = 'Create';
  return [
    { id: 'new-page', group, icon: FilePlus, title: 'New page', shortcut: 'Ctrl+N', keywords: ['create', 'add'], run: () => ui.newPage() },
    {
      id: 'new-database',
      group,
      icon: Database,
      title: 'New database',
      keywords: ['table', 'board', 'kanban', 'spreadsheet', 'list', 'tracker', 'create'],
      run: () => void ui.newDatabase(),
    },
    ...(ws.canEdit ? ws.templates : []).map((t) => ({
      id: `new-from-${t.id}`,
      group,
      icon: LayoutTemplate,
      title: `New page from template: ${displayTitle(t)}`,
      keywords: ['template', 'create', 'copy'],
      run: () => void ui.newFromTemplate(t.id),
    })),
  ] satisfies Command[];
}

function goToCommands({ ui, toggleSidebar, openSettings, openTrash, openShortcuts }: CommandContext): Command[] {
  const group: CommandGroup = 'Go to';
  const list: Command[] = [
    {
      id: 'go-to',
      group,
      icon: Search,
      title: 'Go to page…',
      shortcut: 'Ctrl+K',
      keywords: ['switch', 'open', 'find', 'quick'],
      run: () => {
        ui.palette = 'pages';
      },
    },
    {
      id: 'today',
      group,
      icon: CalendarDays,
      title: 'Open today’s daily note',
      shortcut: 'Ctrl+J',
      keywords: ['journal', 'daily', 'diary', 'date', 'today'],
      run: () => ui.openDaily(),
    },
    { id: 'tasks', group, icon: ListTodo, title: 'Show all tasks', keywords: ['todo', 'checklist', 'checkbox', 'due', 'tasks'], run: () => ui.openTasks() },
    {
      id: 'search',
      group,
      icon: TextSearch,
      title: 'Search all pages',
      shortcut: 'Ctrl+Shift+F',
      keywords: ['find', 'text', 'full'],
      run: () => ui.openSearch(),
    },
    { id: 'trash', group, icon: Trash2, title: 'Open trash', keywords: ['deleted', 'restore', 'bin'], run: openTrash },
    {
      id: 'settings',
      group,
      icon: Settings,
      title: 'Open settings',
      shortcut: 'Ctrl+,',
      keywords: ['preferences', 'appearance', 'options'],
      run: () => openSettings(),
    },
    {
      id: 'shortcuts',
      group,
      icon: Keyboard,
      title: 'Show keyboard shortcuts',
      shortcut: 'Ctrl+/',
      keywords: ['keys', 'hotkeys', 'help', 'cheat sheet', 'keyboard'],
      run: openShortcuts,
    },
    {
      id: 'sidebar',
      group,
      icon: PanelLeft,
      title: 'Show or hide the sidebar',
      shortcut: 'Ctrl+\\',
      keywords: ['toggle', 'panel'],
      run: toggleSidebar,
    },
  ];
  if (ui.tagFilter) {
    const tag = ui.tagFilter;
    list.push({
      id: 'clear-tag',
      group,
      icon: Eraser,
      title: `Stop showing only #${tag}`,
      keywords: ['tag', 'filter', 'clear'],
      run: () => ui.filterByTag(null),
    });
  }
  return list;
}

function tabCommands({ ui }: CommandContext): Command[] {
  const group: CommandGroup = 'Tabs';
  const list: Command[] = [
    { id: 'new-tab', group, icon: AppWindow, title: 'New tab', shortcut: 'Ctrl+T', keywords: ['start', 'home', 'open'], run: () => ui.newTab() },
  ];
  if (ui.tabs.canGo('back', ui.usable)) {
    list.push({ id: 'back', group, icon: ArrowLeft, title: 'Go back', shortcut: 'Alt+←', keywords: ['previous', 'history'], run: () => ui.travel('back') });
  }
  if (ui.tabs.canGo('forward', ui.usable)) {
    list.push({ id: 'forward', group, icon: ArrowRight, title: 'Go forward', shortcut: 'Alt+→', keywords: ['next', 'history'], run: () => ui.travel('forward') });
  }
  if (ui.tabs.list.length > 1) {
    list.push(
      { id: 'close-tab', group, icon: X, title: 'Close this tab', shortcut: 'Ctrl+W', keywords: ['close'], run: () => ui.closeTab() },
      { id: 'close-other-tabs', group, icon: Minimize2, title: 'Close all other tabs', keywords: ['close', 'tidy'], run: () => ui.closeOtherTabs() },
    );
  }
  list.push({
    id: 'reopen-tab',
    group,
    icon: RotateCcw,
    title: 'Reopen the last closed tab',
    shortcut: 'Ctrl+Shift+T',
    keywords: ['undo', 'restore'],
    run: () => ui.reopenTab(),
  });
  return list;
}

function workspaceCommands({ ui }: CommandContext): Command[] {
  const ws = ui.workspace;
  const group: CommandGroup = 'Workspaces and sharing';
  const list: Command[] = ui.workspaces
    .filter((w) => w.id !== ws.info.id)
    .map((other) => ({
      id: `switch-${other.id}`,
      group,
      icon: ArrowLeftRight,
      title: `Switch to workspace: ${other.name}`,
      keywords: ['workspace', 'switch', 'shared', 'team', other.kind === 'local' ? 'private' : 'server'],
      run: () => ui.switchTo(other.id),
    }));
  if (!ui.folio) return list;
  if (ws.shared) {
    list.push({
      id: 'share',
      group,
      icon: UserPlus,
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
      group,
      icon: Users,
      title: 'New shared workspace…',
      keywords: ['team', 'collaborate', 'server', 'sync', 'create'],
      run: () => {
        ui.dialog = { kind: 'new-workspace' };
      },
    },
    {
      id: 'join-invite',
      group,
      icon: Link2,
      title: 'Use an invite or sign-in link…',
      keywords: ['join', 'accept', 'device', 'password', 'reset', 'team', 'shared'],
      run: () => {
        ui.dialog = { kind: 'invite' };
      },
    },
    ...(ui.can.scan
      ? [
          {
            id: 'scan',
            group,
            icon: ScanQrCode,
            title: 'Scan a code to sign in…',
            keywords: ['qr', 'camera', 'device', 'connect', 'server', 'invite'],
            run: () => {
              ui.dialog = { kind: 'invite', scan: true };
            },
          },
        ]
      : []),
    {
      id: 'transfer',
      group,
      icon: ArrowLeftRight,
      title: 'Copy or move pages to another workspace…',
      keywords: ['import', 'transfer', 'upload', 'server', 'bring', 'offline', 'duplicate'],
      run: () => {
        ui.dialog = { kind: 'transfer' };
      },
    },
  );
  if (ui.can.manyServers) {
    list.push({
      id: 'add-server',
      group,
      icon: Server,
      title: 'Add a server and sign in…',
      keywords: ['account', 'login', 'sign in', 'sync', 'server', 'self-host'],
      run: () => {
        ui.dialog = { kind: 'sign-in' };
      },
    });
  }
  return list;
}

function lookCommands({ appearance }: CommandContext): Command[] {
  const group: CommandGroup = 'Look';
  const wide = appearance.width === 'wide';
  return [
    ...THEMES.map(([theme, label, icon]) => ({
      id: `theme-${theme}`,
      group,
      icon,
      title: `Theme: ${label}`,
      keywords: ['appearance', 'dark', 'light', 'mode', 'color'],
      run: () => appearance.setTheme(theme),
    })),
    ...STYLES.map(([style, label]) => ({
      id: `style-${style}`,
      group,
      icon: Palette,
      title: `Style: ${label}`,
      keywords: ['appearance', 'look', 'font'],
      run: () => appearance.setStyle(style),
    })),
    {
      id: 'width',
      group,
      icon: Maximize2,
      title: wide ? 'Use narrow pages' : 'Use wide pages',
      keywords: ['width', 'layout', 'appearance'],
      run: () => appearance.setWidth(wide ? 'narrow' : 'wide'),
    },
  ] satisfies Command[];
}

function fileCommands({ ui, openSettings }: CommandContext): Command[] {
  const group: CommandGroup = 'Files';
  return [
    {
      id: 'import',
      group,
      icon: FolderInput,
      title: 'Import a Markdown folder…',
      keywords: ['obsidian', 'vault', 'md', 'files', 'notes'],
      run: () => importFolder(ui),
    },
    {
      id: 'export-all-markdown',
      group,
      icon: FileDown,
      title: 'Export all pages as Markdown',
      keywords: ['backup', 'download', 'folder', 'obsidian', 'md'],
      run: () => exportWorkspace(ui, 'markdown'),
    },
    {
      id: 'export-all-html',
      group,
      icon: FileCode,
      title: 'Export all pages as HTML',
      keywords: ['backup', 'download', 'website', 'web'],
      run: () => exportWorkspace(ui, 'html'),
    },
    {
      id: 'mirror',
      group,
      icon: FolderSync,
      title: 'Keep a Markdown copy in a folder…',
      keywords: ['mirror', 'sync', 'backup', 'obsidian', 'git', 'files'],
      run: () => openSettings('files'),
    },
  ];
}

function upkeepCommands({ ui }: CommandContext): Command[] {
  const group: CommandGroup = 'Upkeep';
  return [
    {
      id: 'starter-templates',
      group,
      icon: LayoutTemplate,
      title: 'Add the starter templates',
      keywords: ['template', 'meeting', 'project', 'weekly', 'review', 'examples'],
      run: async () => {
        const id = await addStarterTemplates(ui.workspace);
        ui.open(id);
        ui.notify('Added Meeting notes, Project brief and Weekly review to a Templates page.');
      },
    },
    {
      id: 'rebuild-index',
      group,
      icon: RefreshCw,
      title: 'Rebuild search index',
      keywords: ['reindex', 'repair', 'search', 'backlinks', 'tags'],
      run: () => ui.rebuildIndex(),
    },
  ];
}

function openIconPicker(ui: AppUi, pageId: string) {
  const anchor = document.querySelector<HTMLElement>('.page .page-icon, .page .add-icon');
  if (anchor) ui.iconPicker = { pageId, anchor };
}
