import { Extension, type Editor, type JSONContent, type Range } from '@tiptap/core';
import { PluginKey } from '@tiptap/pm/state';
import Suggestion, { type SuggestionOptions } from '@tiptap/suggestion';

export type SlashIcon =
  | 'text'
  | 'h1'
  | 'h2'
  | 'h3'
  | 'bullet'
  | 'numbered'
  | 'check'
  | 'quote'
  | 'code'
  | 'callout'
  | 'divider'
  | 'toggle'
  | 'table'
  | 'image'
  | 'photo'
  | 'link'
  | 'database'
  | 'template'
  | 'due';

export interface SlashItem {
  id: string;
  title: string;
  hint: string;
  icon: SlashIcon;
  keywords: string[];
  run: (editor: Editor, range: Range) => void;
}

export interface TemplateRef {
  id: string;
  title: string;
}

export interface SlashContext {
  pickImage: () => void;
  takePhoto?: () => void;
  createDatabase: () => Promise<string | null>;
  templates?: () => TemplateRef[];
  insertTemplate?: (id: string) => Promise<JSONContent[] | null>;
}

export function templateItems(ctx: SlashContext): SlashItem[] {
  return (ctx.templates?.() ?? []).map((t) => ({
    id: `template:${t.id}`,
    title: t.title,
    hint: 'Template',
    icon: 'template' as const,
    keywords: ['template', 'copy', 'boilerplate'],
    run: (editor: Editor, range: Range) => {
      editor.chain().focus().deleteRange(range).run();
      void ctx.insertTemplate?.(t.id).then((content) => {
        if (content?.length && !editor.isDestroyed) editor.chain().focus().insertContent(content).run();
      });
    },
  }));
}

export function slashItems(ctx: SlashContext): SlashItem[] {
  const chain = (editor: Editor, range: Range) => editor.chain().focus().deleteRange(range);
  return [
    { id: 'text', title: 'Text', hint: '', icon: 'text', keywords: ['paragraph', 'plain'], run: (e, r) => chain(e, r).setParagraph().run() },
    { id: 'h1', title: 'Heading 1', hint: '#', icon: 'h1', keywords: ['h1', 'title', 'big'], run: (e, r) => chain(e, r).setHeading({ level: 1 }).run() },
    { id: 'h2', title: 'Heading 2', hint: '##', icon: 'h2', keywords: ['h2', 'subtitle'], run: (e, r) => chain(e, r).setHeading({ level: 2 }).run() },
    { id: 'h3', title: 'Heading 3', hint: '###', icon: 'h3', keywords: ['h3', 'small'], run: (e, r) => chain(e, r).setHeading({ level: 3 }).run() },
    { id: 'bullet', title: 'Bulleted list', hint: '-', icon: 'bullet', keywords: ['unordered', 'ul'], run: (e, r) => chain(e, r).toggleBulletList().run() },
    { id: 'numbered', title: 'Numbered list', hint: '1.', icon: 'numbered', keywords: ['ordered', 'ol'], run: (e, r) => chain(e, r).toggleOrderedList().run() },
    { id: 'check', title: 'Checklist', hint: '[]', icon: 'check', keywords: ['todo', 'task', 'checkbox'], run: (e, r) => chain(e, r).toggleTaskList().run() },
    { id: 'quote', title: 'Quote', hint: '>', icon: 'quote', keywords: ['blockquote', 'citation'], run: (e, r) => chain(e, r).setBlockquote().run() },
    { id: 'code', title: 'Code', hint: '```', icon: 'code', keywords: ['snippet', 'pre'], run: (e, r) => chain(e, r).setCodeBlock().run() },
    { id: 'callout', title: 'Callout', hint: '', icon: 'callout', keywords: ['note', 'tip', 'warning', 'info'], run: (e, r) => chain(e, r).setCallout().run() },
    { id: 'divider', title: 'Divider', hint: '---', icon: 'divider', keywords: ['line', 'separator', 'hr', 'rule'], run: (e, r) => chain(e, r).setHorizontalRule().run() },
    { id: 'toggle', title: 'Toggle', hint: '', icon: 'toggle', keywords: ['collapse', 'details', 'fold'], run: (e, r) => chain(e, r).setDetails().run() },
    { id: 'table', title: 'Table', hint: '', icon: 'table', keywords: ['grid', 'columns'], run: (e, r) => chain(e, r).insertTable({ rows: 3, cols: 3, withHeaderRow: true }).run() },
    {
      id: 'link',
      title: 'Link to page',
      hint: '[[',
      icon: 'link',
      keywords: ['page', 'mention', 'wiki', 'backlink'],
      run: (e, r) => chain(e, r).insertContent('[[').run(),
    },
    {
      id: 'database',
      title: 'Database',
      hint: '',
      icon: 'database',
      keywords: ['table', 'board', 'kanban', 'spreadsheet', 'tracker', 'inline'],
      run: (e, r) => {
        chain(e, r).run();
        void ctx.createDatabase().then((databaseId) => {
          if (databaseId && !e.isDestroyed) e.chain().focus().insertDatabaseView({ databaseId }).run();
        });
      },
    },
    {
      id: 'image',
      title: 'Image',
      hint: '',
      icon: 'image',
      keywords: ['picture', 'photo', 'png', 'jpg'],
      run: (e, r) => {
        chain(e, r).run();
        ctx.pickImage();
      },
    },
    ...(ctx.takePhoto
      ? [
          {
            id: 'photo',
            title: 'Take a photo',
            hint: '',
            icon: 'photo' as const,
            keywords: ['camera', 'picture', 'image'],
            run: (e: Editor, r: Range) => {
              chain(e, r).run();
              ctx.takePhoto?.();
            },
          },
        ]
      : []),
  ];
}

export function filterSlashItems(items: SlashItem[], query: string): SlashItem[] {
  const q = query.trim().toLowerCase();
  if (!q) return items;
  const score = (item: SlashItem) => {
    const title = item.title.toLowerCase();
    if (title.startsWith(q)) return 0;
    if (title.split(/\s+/).some((w) => w.startsWith(q))) return 1;
    if (item.keywords.some((k) => k.startsWith(q))) return 2;
    if (title.includes(q)) return 3;
    return -1;
  };
  return items
    .map((item) => ({ item, s: score(item) }))
    .filter(({ s }) => s >= 0)
    .sort((a, b) => a.s - b.s)
    .map(({ item }) => item);
}

export const slashPluginKey = new PluginKey('slashCommand');

export interface SlashOptions {
  items: () => SlashItem[];
  render: SuggestionOptions<SlashItem>['render'];
}

export const SlashCommand = Extension.create<SlashOptions>({
  name: 'slashCommand',

  addOptions() {
    return { items: () => [], render: undefined };
  },

  addProseMirrorPlugins() {
    return [
      Suggestion<SlashItem>({
        editor: this.editor,
        pluginKey: slashPluginKey,
        char: '/',
        items: ({ query }) => filterSlashItems(this.options.items(), query),
        allow: ({ state, range }) => {
          const $from = state.doc.resolve(range.from);
          return !$from.parent.type.spec.code && $from.parent.type.name !== 'detailsSummary';
        },
        command: ({ editor, range, props }) => props.run(editor, range),
        render: this.options.render,
      }),
    ];
  },
});
