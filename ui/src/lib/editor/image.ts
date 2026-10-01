import { mergeAttributes, Node } from '@tiptap/core';

export const IMAGE_TYPES = ['image/png', 'image/jpeg', 'image/gif', 'image/webp', 'image/avif'];

export interface ImageOptions {
  resolveUrl: (attachment: string) => string;
}

declare module '@tiptap/core' {
  interface Commands<ReturnType> {
    image: {
      insertImage: (attrs: { attachment: string; alt?: string }, pos?: number) => ReturnType;
    };
  }
}

export const Image = Node.create<ImageOptions>({
  name: 'image',
  group: 'block',
  atom: true,
  draggable: true,

  addOptions() {
    return { resolveUrl: () => '' };
  },

  addAttributes() {
    return {
      attachment: {
        default: null,
        parseHTML: (el) => el.getAttribute('data-attachment'),
        renderHTML: (attrs) => ({ 'data-attachment': attrs.attachment }),
      },
      alt: {
        default: '',
        parseHTML: (el) => el.getAttribute('alt') ?? '',
        renderHTML: (attrs) => ({ alt: attrs.alt }),
      },
    };
  },

  parseHTML() {
    return [{ tag: 'img[data-attachment]' }];
  },

  renderHTML({ node, HTMLAttributes }) {
    const src = node.attrs.attachment ? this.options.resolveUrl(node.attrs.attachment) : '';
    return ['figure', { class: 'image' }, ['img', mergeAttributes(HTMLAttributes, { src, draggable: 'false' })]];
  },

  addCommands() {
    return {
      insertImage:
        (attrs, pos) =>
        ({ commands, state }) =>
          commands.insertContentAt(pos ?? state.selection.to, { type: this.name, attrs }),
    };
  },
});
