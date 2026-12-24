import type { Node } from '@tiptap/pm/model';

export interface Heading {
  pos: number;
  level: number;
  text: string;
}

export function outlineOf(doc: Node): Heading[] {
  const headings: Heading[] = [];
  doc.forEach((node, pos) => {
    if (node.type.name !== 'heading') return;
    const text = node.textContent.trim();
    if (text) headings.push({ pos, level: node.attrs.level as number, text });
  });
  return headings;
}
