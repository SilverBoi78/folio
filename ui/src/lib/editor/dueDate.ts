import { Extension, mergeAttributes, Node, type Editor, type Range } from '@tiptap/core';
import type { EditorState } from '@tiptap/pm/state';
import { PluginKey } from '@tiptap/pm/state';
import Suggestion, { type SuggestionOptions } from '@tiptap/suggestion';
import { dateChoices, dueLabel, dueState, isDate, longDate, today, type DateChoice } from '../dates';

export interface DueDateOptions {
  onOpen: ((pos: number, anchor: HTMLElement) => void) | null;
}

declare module '@tiptap/core' {
  interface Commands<ReturnType> {
    dueDate: {
      insertDueDate: (date: string, range?: Range) => ReturnType;
    };
  }
}

export const DueDate = Node.create<DueDateOptions>({
  name: 'dueDate',
  group: 'inline',
  inline: true,
  atom: true,
  selectable: true,

  addOptions() {
    return { onOpen: null };
  },

  addAttributes() {
    return {
      date: {
        default: null,
        parseHTML: (el) => el.getAttribute('datetime'),
        renderHTML: (attrs) => ({ datetime: attrs.date }),
      },
    };
  },

  parseHTML() {
    return [{ tag: 'time[data-type="dueDate"]' }];
  },

  renderHTML({ node, HTMLAttributes }) {
    return ['time', mergeAttributes(HTMLAttributes, { 'data-type': 'dueDate', class: 'due' }), node.attrs.date ?? ''];
  },

  renderText({ node }) {
    return `@${node.attrs.date ?? ''}`;
  },

  addCommands() {
    return {
      insertDueDate:
        (date, range) =>
        ({ chain, state }) =>
          chain()
            .insertContentAt(range ?? { from: state.selection.from, to: state.selection.to }, [
              { type: this.name, attrs: { date } },
              { type: 'text', text: ' ' },
            ])
            .run(),
    };
  },

  addNodeView() {
    return ({ node, getPos }) => {
      const onOpen = this.options.onOpen;
      const dom = document.createElement('time');
      dom.className = 'due';
      dom.dataset.type = 'dueDate';
      dom.contentEditable = 'false';
      const render = (date: string) => {
        const now = today();
        const valid = isDate(date);
        dom.dateTime = date;
        dom.textContent = valid ? dueLabel(date, now) : date;
        dom.dataset.state = valid ? dueState(date, now) : 'later';
        dom.title = valid ? `Due ${longDate(date)}. Press to change.` : 'Press to pick a date';
      };
      let date: string = node.attrs.date ?? '';
      render(date);
      dom.addEventListener('mousedown', (e) => e.preventDefault());
      dom.addEventListener('click', (e) => {
        e.preventDefault();
        const pos = typeof getPos === 'function' ? getPos() : undefined;
        if (typeof pos === 'number') onOpen?.(pos, dom);
      });
      return {
        dom,
        update(updated) {
          if (updated.type.name !== 'dueDate') return false;
          if (updated.attrs.date !== date) {
            date = updated.attrs.date ?? '';
            render(date);
          }
          return true;
        },
        stopEvent: (e) => e.type === 'mousedown' || e.type === 'click',
        ignoreMutation: () => true,
      };
    };
  },
});

export function inTaskText(state: EditorState, pos: number): boolean {
  const $pos = state.doc.resolve(pos);
  if ($pos.parent.type.name !== 'paragraph' || $pos.depth < 2) return false;
  return $pos.node($pos.depth - 1).type.name === 'taskItem' && $pos.index($pos.depth - 1) === 0;
}

export interface DueDateSuggestionOptions {
  render: SuggestionOptions<DateChoice>['render'];
}

export const dueDateSuggestionKey = new PluginKey('dueDateSuggestion');

export function pickDueDate(editor: Editor, range: Range, choice: DateChoice) {
  editor.chain().focus().insertDueDate(choice.date, range).run();
}

export const DueDateSuggestion = Extension.create<DueDateSuggestionOptions>({
  name: 'dueDateSuggestion',

  addOptions() {
    return { render: undefined };
  },

  addProseMirrorPlugins() {
    return [
      Suggestion<DateChoice>({
        editor: this.editor,
        pluginKey: dueDateSuggestionKey,
        char: '@',
        allowSpaces: true,
        items: ({ query }) => (query.length > 24 ? [] : dateChoices(query, today())),
        allow: ({ state, range }) => inTaskText(state, range.from),
        command: ({ editor, range, props }) => pickDueDate(editor, range, props),
        render: this.options.render,
      }),
    ];
  },
});
