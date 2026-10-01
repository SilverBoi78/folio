import { mergeAttributes, Node } from '@tiptap/core';

export interface DatabaseViewAttrs {
  databaseId: string;
  viewId: string | null;
}

export type RenderDatabase = (target: HTMLElement, attrs: DatabaseViewAttrs, editable: boolean) => () => void;

export interface DatabaseViewOptions {
  render: RenderDatabase | null;
}

declare module '@tiptap/core' {
  interface Commands<ReturnType> {
    databaseView: {
      insertDatabaseView: (attrs: { databaseId: string; viewId?: string | null }) => ReturnType;
    };
  }
}

export const DatabaseView = Node.create<DatabaseViewOptions>({
  name: 'databaseView',
  group: 'block',
  atom: true,
  draggable: true,
  selectable: true,

  addOptions() {
    return { render: null };
  },

  addAttributes() {
    return {
      databaseId: {
        default: null,
        parseHTML: (el) => el.getAttribute('data-database-id'),
        renderHTML: (attrs) => ({ 'data-database-id': attrs.databaseId }),
      },
      viewId: {
        default: null,
        parseHTML: (el) => el.getAttribute('data-view-id'),
        renderHTML: (attrs) => (attrs.viewId ? { 'data-view-id': attrs.viewId } : {}),
      },
    };
  },

  parseHTML() {
    return [{ tag: 'div[data-type="databaseView"]' }];
  },

  renderHTML({ HTMLAttributes }) {
    return ['div', mergeAttributes(HTMLAttributes, { 'data-type': 'databaseView', class: 'database-block' })];
  },

  addCommands() {
    return {
      insertDatabaseView:
        (attrs) =>
        ({ commands, state }) =>
          commands.insertContentAt(state.selection.to, {
            type: this.name,
            attrs: { databaseId: attrs.databaseId, viewId: attrs.viewId ?? null },
          }),
    };
  },

  addNodeView() {
    return ({ node, editor }) => {
      const dom = document.createElement('div');
      dom.className = 'database-block';
      dom.dataset.type = 'databaseView';
      dom.contentEditable = 'false';
      const render = this.options.render;
      const attrs = node.attrs as DatabaseViewAttrs;
      const destroy = render && attrs.databaseId ? render(dom, attrs, editor.isEditable) : () => {};
      return {
        dom,
        update: (updated) =>
          updated.type.name === 'databaseView' && updated.attrs.databaseId === attrs.databaseId,
        stopEvent: (event) => !(event.type === 'dragstart' && (event.target as HTMLElement) === dom),
        ignoreMutation: () => true,
        destroy,
      };
    };
  },
});
