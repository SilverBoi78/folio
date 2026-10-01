import { mergeAttributes, Node } from '@tiptap/core';

/** Icons a callout cycles through when its icon is clicked. */
export const CALLOUT_ICONS = ['💡', '⚠️', '✅', '❗', '📌', 'ℹ️'];

declare module '@tiptap/core' {
  interface Commands<ReturnType> {
    callout: {
      /** Wraps the current block in a callout. */
      setCallout: (attrs?: { icon?: string }) => ReturnType;
    };
  }
}

/** A highlighted box with an icon: `callout { icon }`, content `block+`. */
export const Callout = Node.create({
  name: 'callout',
  group: 'block',
  content: 'block+',
  defining: true,

  addAttributes() {
    return {
      icon: {
        default: CALLOUT_ICONS[0],
        parseHTML: (el) => el.getAttribute('data-icon') || CALLOUT_ICONS[0],
        renderHTML: (attrs) => ({ 'data-icon': attrs.icon }),
      },
    };
  },

  parseHTML() {
    return [{ tag: 'div[data-type="callout"]' }];
  },

  renderHTML({ HTMLAttributes }) {
    return ['div', mergeAttributes(HTMLAttributes, { 'data-type': 'callout', class: 'callout' }), 0];
  },

  addCommands() {
    return {
      setCallout:
        (attrs) =>
        ({ commands }) =>
          commands.wrapIn(this.name, attrs),
    };
  },

  addNodeView() {
    return ({ node, getPos, editor }) => {
      const dom = document.createElement('div');
      dom.className = 'callout';
      dom.dataset.type = 'callout';

      const icon = document.createElement('button');
      icon.type = 'button';
      icon.className = 'callout-icon';
      icon.contentEditable = 'false';
      icon.title = 'Change icon';
      icon.setAttribute('aria-label', 'Change callout icon');
      icon.textContent = node.attrs.icon;
      icon.addEventListener('mousedown', (e) => e.preventDefault());
      icon.addEventListener('click', () => {
        const pos = getPos();
        if (typeof pos !== 'number' || !editor.isEditable) return;
        const current = editor.state.doc.nodeAt(pos)?.attrs.icon;
        const next = CALLOUT_ICONS[(CALLOUT_ICONS.indexOf(current) + 1) % CALLOUT_ICONS.length];
        editor.view.dispatch(editor.state.tr.setNodeAttribute(pos, 'icon', next));
      });

      const content = document.createElement('div');
      content.className = 'callout-content';

      dom.append(icon, content);
      return {
        dom,
        contentDOM: content,
        update(updated) {
          if (updated.type.name !== 'callout') return false;
          icon.textContent = updated.attrs.icon;
          return true;
        },
        ignoreMutation: (m) => icon.contains(m.target),
        stopEvent: (e) => icon.contains(e.target as globalThis.Node),
      };
    };
  },
});
