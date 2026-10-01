import * as Y from 'yjs';
import { scanTags } from './tags';

export const LINK_OPEN = '';
export const LINK_CLOSE = '';

export interface LinkRef {
  target: string;
  context: string;
}

export interface TaskRef {
  text: string;
  checked: boolean;
  due: string | null;
}

export interface PageContent {
  body: string;
  links: LinkRef[];
  tags: string[];
  tasks: TaskRef[];
}

const INLINE = new Set(['pageLink', 'dueDate', 'hardBreak']);

interface Line {
  text: string;
  scan: string;
  targets: string[];
  due: string | null;
}

const emptyLine = (): Line => ({ text: '', scan: '', targets: [], due: null });

export function extractPage(doc: Y.Doc): PageContent | null {
  if (!doc.share.has('content')) return null;
  const lines: string[] = [];
  const links: LinkRef[] = [];
  const tags = new Set<string>();
  const tasks: TaskRef[] = [];

  const pushLine = (line: Line) => {
    if (!line.targets.length && !line.text.trim()) return;
    for (const tag of scanTags(line.scan)) tags.add(tag.name);
    const context = line.text.trim();
    for (const target of line.targets) links.push({ target, context });
    const plain = stripLinks(context).trim();
    if (plain) lines.push(plain);
  };

  const node = (child: Y.XmlElement | Y.XmlText | Y.XmlHook, code: boolean) => {
    if (child instanceof Y.XmlText) {
      const line = emptyLine();
      addText(line, child, code);
      pushLine(line);
    } else if (child instanceof Y.XmlElement) {
      element(child, code);
    }
  };

  const element = (el: Y.XmlElement, inCode: boolean) => {
    const code = inCode || el.nodeName === 'codeBlock';
    if (el.nodeName === 'taskItem') {
      const checked = el.getAttribute('checked') as unknown;
      const first = el.toArray()[0];
      const line = first instanceof Y.XmlElement ? inlineLine(first, code) : emptyLine();
      tasks.push({ text: collapseSpaces(line.text), checked: checked === true || checked === 'true', due: line.due });
    }
    let line = emptyLine();
    for (const child of el.toArray()) {
      if (child instanceof Y.XmlText) addText(line, child, code);
      else if (child instanceof Y.XmlElement && INLINE.has(child.nodeName)) addInline(line, child);
      else {
        pushLine(line);
        line = emptyLine();
        node(child, code);
      }
    }
    pushLine(line);
  };

  for (const child of doc.getXmlFragment('content').toArray()) node(child, false);
  return { body: lines.join('\n'), links, tags: [...tags].sort(), tasks };
}

function addText(line: Line, text: Y.XmlText, code: boolean) {
  for (const op of text.toDelta() as { insert: unknown; attributes?: Record<string, unknown> }[]) {
    if (typeof op.insert !== 'string') continue;
    const inCode = code || (op.attributes != null && 'code' in op.attributes);
    line.text += op.insert;
    line.scan += inCode ? ' '.repeat(op.insert.length) : op.insert;
  }
}

function addInline(line: Line, el: Y.XmlElement) {
  if (el.nodeName === 'pageLink') {
    const id = el.getAttribute('pageId') as unknown;
    if (typeof id === 'string') {
      line.text += LINK_OPEN + id + LINK_CLOSE;
      line.targets.push(id);
    }
  } else if (el.nodeName === 'dueDate') {
    const date = el.getAttribute('date') as unknown;
    if (typeof date === 'string') line.due ??= date;
  } else if (el.nodeName === 'hardBreak') {
    line.text += ' ';
  }
  line.scan += ' ';
}

export function taskText(item: Y.XmlElement): string {
  const first = item.toArray()[0];
  return first instanceof Y.XmlElement ? collapseSpaces(inlineLine(first, false).text) : '';
}

function collapseSpaces(text: string): string {
  return text
    .split(' ')
    .filter((w) => w !== '')
    .join(' ');
}

function inlineLine(el: Y.XmlElement, code: boolean): Line {
  const line = emptyLine();
  for (const child of el.toArray()) {
    if (child instanceof Y.XmlText) addText(line, child, code);
    else if (child instanceof Y.XmlElement && INLINE.has(child.nodeName)) addInline(line, child);
  }
  return line;
}

export function stripLinks(text: string): string {
  return text.replace(new RegExp(`${LINK_OPEN}[^${LINK_CLOSE}]*${LINK_CLOSE}`, 'g'), '');
}
