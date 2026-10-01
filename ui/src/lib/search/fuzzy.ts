export interface FuzzyMatch {
  score: number;
  indices: number[];
}

export function fold(text: string): string {
  return text.normalize('NFD').replace(/\p{M}/gu, '').toLowerCase();
}

export function fuzzyMatch(query: string, text: string): FuzzyMatch | null {
  const q = fold(query.trim());
  if (!q) return { score: 0, indices: [] };
  const t = fold(text);
  if (t.length !== text.length) return fuzzyMatchFolded(q, t, false);
  return fuzzyMatchFolded(q, t, true);
}

function fuzzyMatchFolded(q: string, t: string, exactIndices: boolean): FuzzyMatch | null {
  const substring = t.indexOf(q);
  if (substring >= 0) {
    const wordStart = substring === 0 || /[\s\-_/.(]/.test(t[substring - 1]);
    const score = 1000 - substring + (substring === 0 ? 500 : 0) + (wordStart ? 200 : 0) + (q.length === t.length ? 300 : 0);
    return { score, indices: exactIndices ? range(substring, substring + q.length) : [] };
  }
  const indices: number[] = [];
  let score = 0;
  let ti = 0;
  let prev = -2;
  for (const ch of q) {
    if (ch === ' ') continue;
    const at = t.indexOf(ch, ti);
    if (at < 0) return null;
    const wordStart = at === 0 || /[\s\-_/.(]/.test(t[at - 1]);
    score += (at === prev + 1 ? 15 : 0) + (wordStart ? 10 : 0) - Math.min(at - ti, 10);
    indices.push(at);
    prev = at;
    ti = at + 1;
  }
  return { score, indices: exactIndices ? indices : [] };
}

function range(from: number, to: number): number[] {
  return Array.from({ length: to - from }, (_, i) => from + i);
}

export function highlightIndices(text: string, indices: number[]): { text: string; hit: boolean }[] {
  const set = new Set(indices);
  const parts: { text: string; hit: boolean }[] = [];
  for (let i = 0; i < text.length; i++) {
    const hit = set.has(i);
    const last = parts[parts.length - 1];
    if (last && last.hit === hit) last.text += text[i];
    else parts.push({ text: text[i], hit });
  }
  return parts;
}

export function highlightTerms(text: string, query: string): { text: string; hit: boolean }[] {
  const terms = fold(query)
    .split(/[^\p{L}\p{N}]+/u)
    .filter(Boolean);
  const folded = fold(text);
  if (!terms.length || folded.length !== text.length) return [{ text, hit: false }];
  const indices: number[] = [];
  const word = /[\p{L}\p{N}]+/gu;
  for (const m of folded.matchAll(word)) {
    const term = terms.find((t) => m[0].startsWith(t));
    if (term) indices.push(...range(m.index, m.index + term.length));
  }
  return highlightIndices(text, indices);
}
