import { mergeAttributes, Node } from '@tiptap/core';

export const IMAGE_TYPES = ['image/png', 'image/jpeg', 'image/gif', 'image/webp', 'image/avif'];

export interface ImageAttrs {
  attachment: string;
  alt?: string;
}

export interface ImageOptions {
  resolveUrl: (attachment: string) => string;
}

declare module '@tiptap/core' {
  interface Commands<ReturnType> {
    image: {
      insertImages: (images: ImageAttrs[], pos?: number) => ReturnType;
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
      insertImages:
        (images, pos) =>
        ({ commands, state }) =>
          commands.insertContentAt(
            pos ?? state.selection.to,
            images.map((attrs) => ({ type: this.name, attrs })),
          ),
    };
  },
});
