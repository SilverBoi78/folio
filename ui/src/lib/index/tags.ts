const TAG_CHAR = /^[\p{Alphabetic}\p{N}_\-/]$/u;
const ALPHABETIC = /\p{Alphabetic}/u;
const SPACE = /^\s$/u;
const PREFIXES = new Set(['(', '[', '{', '"', "'"]);

export interface TagMatch {
  from: number;
  to: number;
  name: string;
}

export function scanTags(text: string): TagMatch[] {
  const found: TagMatch[] = [];
  let i = 0;
  while (i < text.length) {
    const prev = i > 0 ? text[i - 1] : '';
    if (text[i] !== '#' || (i > 0 && !SPACE.test(prev) && !PREFIXES.has(prev))) {
      i++;
      continue;
    }
    let j = i + 1;
    while (j < text.length) {
      const ch = String.fromCodePoint(text.codePointAt(j)!);
      if (!TAG_CHAR.test(ch)) break;
      j += ch.length;
    }
    const name = text.slice(i + 1, j);
    if (ALPHABETIC.test(name)) found.push({ from: i, to: j, name: name.toLowerCase() });
    i = Math.max(j, i + 1);
  }
  return found;
}

export function normalizeTag(name: string): string {
  return name.replace(/^#/, '').toLowerCase();
}
