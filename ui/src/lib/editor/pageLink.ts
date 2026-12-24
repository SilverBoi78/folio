import { Extension, InputRule, mergeAttributes, Node, type Editor, type Range } from '@tiptap/core';
import { NodeSelection, PluginKey } from '@tiptap/pm/state';
import Suggestion, { type SuggestionOptions } from '@tiptap/suggestion';

export interface PageRef {
  title: string;
  icon: string;
  missing: boolean;
  trashed: boolean;
}

export interface PageDirectory {
  lookup(id: string): PageRef;
  findByTitle(title: string): string | null;
  subscribe(listener: () => void): () => void;
  open(id: string, newTab?: boolean): void;
}

export interface PageLinkOptions {
  pages: PageDirectory | null;
}

declare module '@tiptap/core' {
  interface Commands<ReturnType> {
    pageLink: {
      insertPageLink: (pageId: string, range?: Range) => ReturnType;
    };
  }
}

const UNKNOWN: PageRef = { title: 'Untitled', icon: '', missing: false, trashed: false };

function refOf(pages: PageDirectory | null, id: string): PageRef {
  return pages?.lookup(id) ?? UNKNOWN;
}

export function linkLabel(ref: PageRef): string {
  return ref.missing ? 'Deleted page' : ref.title.trim() || 'Untitled';
}

export const PageLink = Node.create<PageLinkOptions>({
  name: 'pageLink',
  group: 'inline',
  inline: true,
  atom: true,
  selectable: true,

  addOptions() {
    return { pages: null };
  },

  addAttributes() {
    return {
      pageId: {
        default: null,
        parseHTML: (el) => el.getAttribute('data-page-id'),
        renderHTML: (attrs) => ({ 'data-page-id': attrs.pageId }),
      },
    };
  },

  parseHTML() {
    return [{ tag: 'a[data-page-id]' }];
  },

  renderHTML({ node, HTMLAttributes }) {
    const ref = refOf(this.options.pages, node.attrs.pageId);
    return ['a', mergeAttributes(HTMLAttributes, { class: 'page-link', 'data-type': 'pageLink' }), linkLabel(ref)];
  },

  renderText({ node }) {
    return `[[${linkLabel(refOf(this.options.pages, node.attrs.pageId))}]]`;
  },

  addCommands() {
    return {
      insertPageLink:
        (pageId, range) =>
        ({ chain, state }) =>
          chain()
            .insertContentAt(range ?? { from: state.selection.from, to: state.selection.to }, [
              { type: this.name, attrs: { pageId } },
              { type: 'text', text: ' ' },
            ])
            .run(),
    };
  },

  addInputRules() {
    return [
      new InputRule({
        find: /\[\[([^[\]]+)\]\]$/,
        handler: ({ range, match, chain }) => {
          const id = this.options.pages?.findByTitle(match[1].trim());
          if (!id) return null;
          chain()
            .insertContentAt(range, [{ type: this.name, attrs: { pageId: id } }])
            .run();
        },
      }),
    ];
  },

  addKeyboardShortcuts() {
    return {
      Enter: ({ editor }) => {
        const sel = editor.state.selection;
        if (!(sel instanceof NodeSelection) || sel.node.type.name !== this.name) return false;
        this.options.pages?.open(sel.node.attrs.pageId);
        return true;
      },
    };
  },

  addNodeView() {
    return ({ node }) => {
      const pages = this.options.pages;
      let pageId: string = node.attrs.pageId;
      const dom = document.createElement('a');
      dom.className = 'page-link';
      dom.dataset.type = 'pageLink';
      dom.contentEditable = 'false';
      const icon = document.createElement('span');
      icon.className = 'page-link-icon';
      const label = document.createElement('span');
      label.className = 'page-link-title';
      dom.append(icon, label);

      let shown = '';
      const render = () => {
        const ref = refOf(pages, pageId);
        const state = JSON.stringify([pageId, ref.icon, ref.title, ref.missing, ref.trashed]);
        if (state === shown) return;
        shown = state;
        dom.dataset.pageId = pageId;
        icon.textContent = ref.icon;
        icon.hidden = !ref.icon;
        label.textContent = linkLabel(ref);
        dom.classList.toggle('missing', ref.missing);
        dom.classList.toggle('trashed', ref.trashed);
        dom.title = ref.missing ? 'This page was deleted' : `Open ${linkLabel(ref)}`;
      };
      render();
      const unsubscribe = pages?.subscribe(render);

      dom.addEventListener('mousedown', (e) => e.preventDefault());
      dom.addEventListener('click', (e) => {
        e.preventDefault();
        if (!refOf(pages, pageId).missing) pages?.open(pageId, e.ctrlKey || e.metaKey);
      });

      return {
        dom,
        update(updated) {
          if (updated.type.name !== 'pageLink') return false;
          if (updated.attrs.pageId !== pageId) {
            pageId = updated.attrs.pageId;
            render();
          }
          return true;
        },
        stopEvent: (e) => e.type === 'mousedown' || e.type === 'click',
        ignoreMutation: () => true,
        destroy: () => unsubscribe?.(),
      };
    };
  },
});

export type LinkItem =
  | { kind: 'page'; id: string; title: string; icon: string; path: string; indices: number[] }
  | { kind: 'create'; title: string };

export interface LinkSuggestionOptions {
  items: (query: string) => LinkItem[];
  createPage: (title: string) => string;
  render: SuggestionOptions<LinkItem>['render'];
}

export const linkSuggestionKey = new PluginKey('pageLinkSuggestion');

export function pickLink(editor: Editor, range: Range, item: LinkItem, createPage: (title: string) => string) {
  const id = item.kind === 'page' ? item.id : createPage(item.title);
  editor.chain().focus().insertPageLink(id, range).run();
}

export const PageLinkSuggestion = Extension.create<LinkSuggestionOptions>({
  name: 'pageLinkSuggestion',

  addOptions() {
    return { items: () => [], createPage: () => '', render: undefined };
  },

  addProseMirrorPlugins() {
    return [
      Suggestion<LinkItem>({
        editor: this.editor,
        pluginKey: linkSuggestionKey,
        char: '[[',
        allowSpaces: true,
        allowedPrefixes: null,
        items: ({ query }) => this.options.items(query),
        allow: ({ state, range }) => {
          const $from = state.doc.resolve(range.from);
          if ($from.parent.type.spec.code) return false;
          return !state.doc.textBetween(range.from, range.to).slice(2).includes(']');
        },
        command: ({ editor, range, props }) => pickLink(editor, range, props, this.options.createPage),
        render: this.options.render,
      }),
    ];
  },
});
