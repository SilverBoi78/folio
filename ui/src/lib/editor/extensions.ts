import type { AnyExtension, Editor } from '@tiptap/core';
import BubbleMenu from '@tiptap/extension-bubble-menu';
import Collaboration from '@tiptap/extension-collaboration';
import { Details, DetailsContent, DetailsSummary } from '@tiptap/extension-details';
import DragHandle from '@tiptap/extension-drag-handle';
import FileHandler from '@tiptap/extension-file-handler';
import { TaskItem, TaskList } from '@tiptap/extension-list';
import { TableKit } from '@tiptap/extension-table';
import { Placeholder } from '@tiptap/extensions';
import type { Node as PMNode } from '@tiptap/pm/model';
import { NodeSelection } from '@tiptap/pm/state';
import StarterKit from '@tiptap/starter-kit';
import type * as Y from 'yjs';
import { isChromium } from '../engine';
import { BlockShortcuts } from './blockActions';
import { Callout } from './callout';
import { CaretBlock } from './caretBlock';
import { CodeBlock } from './codeBlock';
import { DatabaseView, type RenderDatabase } from './databaseView';
import { DueDate, DueDateSuggestion, type DueDateOptions, type DueDateSuggestionOptions } from './dueDate';
import { Image, IMAGE_TYPES } from './image';
import { PageLink, PageLinkSuggestion, type LinkSuggestionOptions, type PageDirectory } from './pageLink';
import { SlashCommand, type SlashOptions } from './slash';
import { Tags } from './tags';
import { TemplateVars } from './templateVars';

export interface EditorSetup {
  doc: Y.Doc;
  resolveImageUrl: (attachment: string) => string;
  onImageFiles: (editor: Editor, files: File[], pos?: number) => void;
  slash: SlashOptions;
  pages: PageDirectory;
  linkSuggestion: LinkSuggestionOptions;
  onOpenTag: (name: string) => void;
  touch: boolean;
  dragHandle: HTMLElement;
  onHandleNode: (node: PMNode | null, pos: number) => void;
  formatMenu: HTMLElement;
  onFormatMenuHide: () => void;
  tableMenu: HTMLElement;
  tableAnchor: () => HTMLElement | null;
  renderDatabase: RenderDatabase;
  onOpenDueDate: DueDateOptions['onOpen'];
  dueDateSuggestion: DueDateSuggestionOptions;
  isTemplate: () => boolean;
}

export interface SchemaSetup {
  resolveImageUrl?: (attachment: string) => string;
  pages?: PageDirectory | null;
  renderDatabase?: RenderDatabase | null;
  onOpenDueDate?: DueDateOptions['onOpen'];
}

export function schemaExtensions(setup: SchemaSetup = {}): AnyExtension[] {
  return [
    StarterKit.configure({
      heading: { levels: [1, 2, 3] },
      codeBlock: false,
      undoRedo: false,
      link: { openOnClick: false, autolink: true, defaultProtocol: 'https' },
      dropcursor: { color: 'var(--accent)', width: 2 },
    }),
    TaskList,
    TaskItem.configure({ nested: true, HTMLAttributes: { 'data-type': 'taskItem' } }),
    CodeBlock,
    Callout,
    Details.configure({ persist: false, HTMLAttributes: { class: 'toggle' } }),
    DetailsSummary,
    DetailsContent,
    TableKit.configure({ table: { resizable: false } }),
    Image.configure({ resolveUrl: setup.resolveImageUrl ?? (() => '') }),
    PageLink.configure({ pages: setup.pages ?? null }),
    DatabaseView.configure({ render: setup.renderDatabase ?? null }),
    DueDate.configure({ onOpen: setup.onOpenDueDate ?? null }),
  ];
}

export function editorExtensions(setup: EditorSetup): AnyExtension[] {
  return [
    ...schemaExtensions(setup),
    FileHandler.configure({
      allowedMimeTypes: IMAGE_TYPES,
      onPaste: (editor, files) => setup.onImageFiles(editor, files),
      onDrop: (editor, files, pos) => setup.onImageFiles(editor, files, pos),
    }),
    Placeholder.configure({
      includeChildren: true,
      placeholder: ({ node }) => {
        if (node.type.name === 'heading') return `Heading ${node.attrs.level}`;
        if (node.type.name === 'detailsSummary') return 'Toggle';
        return setup.touch ? 'Write, or tap + to add something' : "Type '/' for commands, '[[' to link a page";
      },
    }),
    Collaboration.configure({ document: setup.doc, field: 'content' }),
    ...(setup.touch ? [] : pointerTools(setup)),
    BlockShortcuts,
    ...(isChromium(navigator.userAgent) ? [CaretBlock] : []),
    SlashCommand.configure(setup.slash),
    PageLinkSuggestion.configure(setup.linkSuggestion),
    DueDateSuggestion.configure(setup.dueDateSuggestion),
    Tags.configure({ onOpenTag: setup.onOpenTag, touch: setup.touch }),
    TemplateVars.configure({ enabled: setup.isTemplate }),
  ];
}

function pointerTools(setup: EditorSetup): AnyExtension[] {
  return [
    DragHandle.configure({
      render: () => setup.dragHandle,
      onNodeChange: (data) => {
        const { node, pos } = data as typeof data & { pos: number };
        setup.onHandleNode(node, pos);
      },
    }),
    BubbleMenu.configure({
      pluginKey: 'formatMenu',
      element: setup.formatMenu,
      options: { placement: 'top', offset: 8, flip: true, shift: { padding: 8 }, onHide: setup.onFormatMenuHide },
      shouldShow: ({ editor, state, from, to }) => {
        if (!editor.isEditable || from === to || state.selection instanceof NodeSelection) return false;
        if (editor.isActive('codeBlock') || editor.isActive('image')) return false;
        return state.doc.textBetween(from, to, ' ').trim().length > 0;
      },
    }),
    BubbleMenu.extend({ name: 'tableMenu' }).configure({
      pluginKey: 'tableMenu',
      element: setup.tableMenu,
      options: { placement: 'top-end', offset: 4, flip: true, shift: { padding: 8 } },
      getReferencedVirtualElement: () => setup.tableAnchor(),
      shouldShow: ({ editor, from, to }) => editor.isEditable && from === to && editor.isActive('table'),
    }),
  ];
}
