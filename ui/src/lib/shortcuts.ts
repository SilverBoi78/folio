export interface Shortcut {
  keys: string[];
  does: string;
}

export interface ShortcutGroup {
  title: string;
  items: Shortcut[];
}

export const SHORTCUTS: ShortcutGroup[] = [
  {
    title: 'Anywhere',
    items: [
      { keys: ['Ctrl+K'], does: 'Go to a page' },
      { keys: ['Ctrl+Shift+P'], does: 'Run a command' },
      { keys: ['Ctrl+Shift+F'], does: 'Search all pages' },
      { keys: ['Ctrl+N'], does: 'New page' },
      { keys: ['Ctrl+J'], does: 'Today’s daily note' },
      { keys: ['Ctrl+\\'], does: 'Show or hide the sidebar' },
      { keys: ['Ctrl+,'], does: 'Settings' },
      { keys: ['Ctrl+P'], does: 'Print or save as PDF' },
      { keys: ['Ctrl+/'], does: 'This list of shortcuts' },
    ],
  },
  {
    title: 'Tabs and history',
    items: [
      { keys: ['Alt+←', 'Alt+→'], does: 'Back and forward' },
      { keys: ['Ctrl+T'], does: 'New tab' },
      { keys: ['Ctrl+W'], does: 'Close the tab' },
      { keys: ['Ctrl+Shift+T'], does: 'Reopen the last closed tab' },
      { keys: ['Ctrl+Tab', 'Ctrl+Shift+Tab'], does: 'Next or previous tab' },
      { keys: ['Ctrl+1'], does: 'Go to a tab by its number' },
      { keys: ['Ctrl+Click'], does: 'Open a page in a new tab' },
    ],
  },
  {
    title: 'Page list in the sidebar',
    items: [
      { keys: ['↑', '↓'], does: 'Move between pages' },
      { keys: ['→', '←'], does: 'Open or close a page’s subpages' },
      { keys: ['Enter'], does: 'Open the page' },
      { keys: ['F2'], does: 'Rename' },
      { keys: ['Delete'], does: 'Move to trash' },
      { keys: ['Alt+Shift+↑', 'Alt+Shift+↓'], does: 'Move up or down' },
      { keys: ['Alt+Shift+→', 'Alt+Shift+←'], does: 'Move into the page above, or out' },
      { keys: ['Shift+F10'], does: 'More options' },
      { keys: ['A–Z'], does: 'Jump to a page by its first letters' },
    ],
  },
  {
    title: 'Writing',
    items: [
      { keys: ['/'], does: 'Insert any kind of block' },
      { keys: ['[['], does: 'Link to a page' },
      { keys: ['#'], does: 'Add a tag, like #idea' },
      { keys: ['@'], does: 'Give a task a due date' },
      { keys: ['Ctrl+B'], does: 'Bold' },
      { keys: ['Ctrl+I'], does: 'Italic' },
      { keys: ['Ctrl+U'], does: 'Underline' },
      { keys: ['Ctrl+Shift+S'], does: 'Strikethrough' },
      { keys: ['Ctrl+E'], does: 'Inline code' },
      { keys: ['Ctrl+Click'], does: 'Open a web link or a tag' },
      { keys: ['Ctrl+Z'], does: 'Undo' },
      { keys: ['Ctrl+Y'], does: 'Redo' },
    ],
  },
  {
    title: 'Blocks',
    items: [
      { keys: ['# ', '## ', '### '], does: 'Heading' },
      { keys: ['- '], does: 'Bulleted list' },
      { keys: ['1. '], does: 'Numbered list' },
      { keys: ['[] '], does: 'Checklist' },
      { keys: ['> '], does: 'Quote' },
      { keys: ['```'], does: 'Code block' },
      { keys: ['---'], does: 'Divider' },
      { keys: ['Tab', 'Shift+Tab'], does: 'Indent or outdent a list item' },
      { keys: ['Alt+Shift+↑', 'Alt+Shift+↓'], does: 'Move the block up or down' },
      { keys: ['Ctrl+Shift+D'], does: 'Duplicate the block' },
    ],
  },
];

export function keyParts(combo: string): string[] {
  return combo.length > 1 ? combo.split('+') : [combo];
}
