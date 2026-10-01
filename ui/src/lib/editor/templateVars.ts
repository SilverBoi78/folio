import { Extension } from '@tiptap/core';
import type { Node as PMNode } from '@tiptap/pm/model';
import { Plugin, PluginKey } from '@tiptap/pm/state';
import { Decoration, DecorationSet } from '@tiptap/pm/view';
import { variableRanges } from '../workspace/templates';

export interface TemplateVarsOptions {
  enabled: () => boolean;
}

export const templateVarsKey = new PluginKey<DecorationSet>('templateVars');

function decorate(doc: PMNode): DecorationSet {
  const decorations: Decoration[] = [];
  doc.descendants((node, pos) => {
    if (!node.isText || !node.text) return true;
    for (const { from, to } of variableRanges(node.text)) {
      decorations.push(
        Decoration.inline(pos + from, pos + to, { class: 'template-var', title: 'Filled in when this template is used' }),
      );
    }
    return false;
  });
  return DecorationSet.create(doc, decorations);
}

export const TemplateVars = Extension.create<TemplateVarsOptions>({
  name: 'templateVars',

  addOptions() {
    return { enabled: () => false };
  },

  addProseMirrorPlugins() {
    const enabled = () => this.options.enabled();
    return [
      new Plugin<DecorationSet>({
        key: templateVarsKey,
        state: {
          init: (_, state) => (enabled() ? decorate(state.doc) : DecorationSet.empty),
          apply: (tr, set, _old, state) => {
            if (!enabled()) return DecorationSet.empty;
            if (tr.docChanged || tr.getMeta(templateVarsKey) || set === DecorationSet.empty) return decorate(state.doc);
            return set;
          },
        },
        props: {
          decorations: (state) => templateVarsKey.getState(state),
        },
      }),
    ];
  },
});
