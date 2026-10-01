import { CodeBlockLowlight } from '@tiptap/extension-code-block-lowlight';
import { common, createLowlight } from 'lowlight';

const lowlight = createLowlight(common);

/** Languages offered in the picker. Ids are highlight.js names; '' is plain text. */
export const LANGUAGES: { id: string; label: string }[] = [
  { id: '', label: 'Plain text' },
  { id: 'bash', label: 'Bash' },
  { id: 'c', label: 'C' },
  { id: 'cpp', label: 'C++' },
  { id: 'csharp', label: 'C#' },
  { id: 'css', label: 'CSS' },
  { id: 'diff', label: 'Diff' },
  { id: 'go', label: 'Go' },
  { id: 'xml', label: 'HTML / XML' },
  { id: 'ini', label: 'INI / TOML' },
  { id: 'java', label: 'Java' },
  { id: 'javascript', label: 'JavaScript' },
  { id: 'json', label: 'JSON' },
  { id: 'kotlin', label: 'Kotlin' },
  { id: 'lua', label: 'Lua' },
  { id: 'makefile', label: 'Makefile' },
  { id: 'markdown', label: 'Markdown' },
  { id: 'php', label: 'PHP' },
  { id: 'python', label: 'Python' },
  { id: 'ruby', label: 'Ruby' },
  { id: 'rust', label: 'Rust' },
  { id: 'scss', label: 'SCSS' },
  { id: 'sql', label: 'SQL' },
  { id: 'swift', label: 'Swift' },
  { id: 'typescript', label: 'TypeScript' },
  { id: 'yaml', label: 'YAML' },
];

/** Short names people type after ``` mapped to the picker's ids. */
const ALIASES: Record<string, string> = {
  js: 'javascript',
  jsx: 'javascript',
  ts: 'typescript',
  tsx: 'typescript',
  sh: 'bash',
  shell: 'bash',
  zsh: 'bash',
  py: 'python',
  rs: 'rust',
  rb: 'ruby',
  yml: 'yaml',
  html: 'xml',
  svg: 'xml',
  toml: 'ini',
  md: 'markdown',
  'c#': 'csharp',
  cs: 'csharp',
  kt: 'kotlin',
};

/** The picker id for a stored language, so `js` shows as JavaScript. */
export function canonicalLanguage(language: string | null): string {
  const id = (language ?? '').toLowerCase();
  return ALIASES[id] ?? id;
}

const COPY_ICON =
  '<svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect width="14" height="14" x="8" y="8" rx="2"/><path d="M4 16c-1.1 0-2-.9-2-2V4c0-1.1.9-2 2-2h10c1.1 0 2 .9 2 2"/></svg>';

/**
 * Code block with syntax highlighting: `codeBlock { language }`.
 * The header holds a language picker and a copy button.
 */
export const CodeBlock = CodeBlockLowlight.extend({
  addNodeView() {
    return ({ node, getPos, editor }) => {
      const dom = document.createElement('div');
      dom.className = 'code-block';

      const head = document.createElement('div');
      head.className = 'code-head';
      head.contentEditable = 'false';

      const select = document.createElement('select');
      select.setAttribute('aria-label', 'Code language');
      for (const lang of LANGUAGES) select.add(new Option(lang.label, lang.id));
      const setLanguage = (language: string | null) => {
        const id = canonicalLanguage(language);
        if (id && !LANGUAGES.some((l) => l.id === id) && ![...select.options].some((o) => o.value === id)) {
          select.add(new Option(id, id));
        }
        select.value = id;
      };
      setLanguage(node.attrs.language);
      select.addEventListener('change', () => {
        const pos = getPos();
        if (typeof pos !== 'number') return;
        editor.view.dispatch(editor.state.tr.setNodeAttribute(pos, 'language', select.value || null));
      });

      const copy = document.createElement('button');
      copy.type = 'button';
      copy.innerHTML = `${COPY_ICON}<span>Copy</span>`;
      copy.addEventListener('mousedown', (e) => e.preventDefault());
      copy.addEventListener('click', async () => {
        const pos = getPos();
        const text = typeof pos === 'number' ? (editor.state.doc.nodeAt(pos)?.textContent ?? '') : '';
        try {
          await navigator.clipboard.writeText(text);
          copy.lastElementChild!.textContent = 'Copied';
          setTimeout(() => (copy.lastElementChild!.textContent = 'Copy'), 1200);
        } catch {
          copy.lastElementChild!.textContent = 'Copy failed';
        }
      });

      head.append(select, copy);
      const pre = document.createElement('pre');
      const code = document.createElement('code');
      pre.append(code);
      dom.append(head, pre);

      return {
        dom,
        contentDOM: code,
        update(updated) {
          if (updated.type.name !== 'codeBlock') return false;
          setLanguage(updated.attrs.language);
          select.disabled = !editor.isEditable;
          return true;
        },
        ignoreMutation: (m) => head.contains(m.target),
        stopEvent: (e) => head.contains(e.target as Node),
      };
    };
  },
}).configure({ lowlight, defaultLanguage: null, enableTabIndentation: true });
