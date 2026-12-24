import { Extension } from '@tiptap/core';
import type { Node as PMNode } from '@tiptap/pm/model';
import { Plugin, PluginKey } from '@tiptap/pm/state';
import { Decoration, DecorationSet } from '@tiptap/pm/view';
import { scanTags } from '../index/tags';

export interface TagOptions {
  onOpenTag: (name: string) => void;
  touch: boolean;
}

export const tagPluginKey = new PluginKey<DecorationSet>('tags');

function blockDecorations(block: PMNode, start: number, touch: boolean): Decoration[] {
  if (block.type.spec.code) return [];
  let scan = '';
  block.forEach((child) => {
    if (child.isText && !child.marks.some((m) => m.type.spec.code)) scan += child.text;
    else scan += ' '.repeat(child.nodeSize);
  });
  return scanTags(scan).map((tag) =>
    Decoration.inline(start + tag.from, start + tag.to, {
      class: 'tag',
      'data-tag': tag.name,
      ...(touch ? {} : { title: `Ctrl+click to see every page tagged #${tag.name}` }),
    }),
  );
}

export function tagDecorations(doc: PMNode, touch = false): DecorationSet {
  const decorations: Decoration[] = [];
  doc.descendants((node, pos) => {
    if (!node.isTextblock) return true;
    decorations.push(...blockDecorations(node, pos + 1, touch));
    return false;
  });
  return DecorationSet.create(doc, decorations);
}

export const Tags = Extension.create<TagOptions>({
  name: 'tags',

  addOptions() {
    return { onOpenTag: () => {}, touch: false };
  },

  addProseMirrorPlugins() {
    const options = this.options;
    return [
      new Plugin<DecorationSet>({
        key: tagPluginKey,
        state: {
          init: (_, state) => tagDecorations(state.doc, options.touch),
          apply(tr, set) {
            if (!tr.docChanged) return set;
            let next = set.map(tr.mapping, tr.doc);
            const touched = new Set<number>();
            tr.mapping.maps.forEach((map, i) => {
              map.forEach((_from, _to, newFrom, newTo) => {
                const rest = tr.mapping.slice(i + 1);
                const from = Math.min(rest.map(newFrom, -1), tr.doc.content.size);
                const to = Math.min(rest.map(newTo, 1), tr.doc.content.size);
                tr.doc.nodesBetween(from, to, (node, pos) => {
                  if (!node.isTextblock) return true;
                  touched.add(pos);
                  return false;
                });
              });
            });
            for (const pos of touched) {
              const block = tr.doc.nodeAt(pos);
              if (!block) continue;
              const end = pos + block.nodeSize;
              next = next.remove(next.find(pos, end)).add(tr.doc, blockDecorations(block, pos + 1, options.touch));
            }
            return next;
          },
        },
        props: {
          decorations: (state) => tagPluginKey.getState(state),
          handleClick: (view, _pos, event) => {
            if (!(event.ctrlKey || event.metaKey)) return false;
            const tag = (event.target as HTMLElement | null)?.closest<HTMLElement>('[data-tag]')?.dataset.tag;
            if (!tag) return false;
            options.onOpenTag(tag);
            return true;
          },
        },
      }),
    ];
  },
});
