import * as Y from 'yjs';
import type { Segment, TaskEntry } from '../backend';
import { LINK_CLOSE, LINK_OPEN, taskText } from '../index/extract';
import type { PageMeta } from '../workspace/pages';
import { displayTitle } from '../workspace/workspace.svelte';

export type TaskFilter = 'open' | 'done';

export interface TaskGroup {
  page: PageMeta;
  tasks: TaskEntry[];
}

export function taskItems(doc: Y.Doc): Y.XmlElement[] {
  const out: Y.XmlElement[] = [];
  const visit = (el: Y.XmlElement | Y.XmlFragment) => {
    for (const child of el.toArray()) {
      if (!(child instanceof Y.XmlElement)) continue;
      if (child.nodeName === 'taskItem') out.push(child);
      visit(child);
    }
  };
  visit(doc.getXmlFragment('content'));
  return out;
}

export function rawText(segments: Segment[]): string {
  return segments.map((s) => ('link' in s ? LINK_OPEN + s.link + LINK_CLOSE : 'hit' in s ? s.hit : s.text)).join('');
}

export function isChecked(item: Y.XmlElement): boolean {
  const checked = item.getAttribute('checked') as unknown;
  return checked === true || checked === 'true';
}

export function findTask(doc: Y.Doc, task: Pick<TaskEntry, 'position' | 'text'>): Y.XmlElement | null {
  const items = taskItems(doc);
  const text = rawText(task.text);
  const at = items[task.position];
  if (at && taskText(at) === text) return at;
  const same = items.filter((item) => taskText(item) === text);
  return same.length === 1 ? same[0] : null;
}

export function setTaskChecked(doc: Y.Doc, task: Pick<TaskEntry, 'position' | 'text'>, checked: boolean): boolean {
  const item = findTask(doc, task);
  if (!item) return false;
  if (isChecked(item) !== checked) doc.transact(() => item.setAttribute('checked', checked as unknown as string));
  return true;
}

export function groupTasks(tasks: TaskEntry[], byId: Map<string, PageMeta>, filter: TaskFilter): TaskGroup[] {
  const groups = new Map<string, TaskGroup>();
  for (const task of tasks) {
    if (task.checked !== (filter === 'done')) continue;
    const page = byId.get(task.pageId);
    if (!page) continue;
    let group = groups.get(task.pageId);
    if (!group) groups.set(task.pageId, (group = { page, tasks: [] }));
    group.tasks.push(task);
  }
  const earliest = (g: TaskGroup) =>
    g.tasks.reduce<string | null>((min, t) => (t.due && (min === null || t.due < min) ? t.due : min), null);
  const title = (g: TaskGroup) => displayTitle(g.page).toLocaleLowerCase();
  return [...groups.values()].sort((a, b) => {
    if (filter === 'open') {
      const [da, db] = [earliest(a), earliest(b)];
      if (da !== db) return da === null ? 1 : db === null ? -1 : da < db ? -1 : 1;
    }
    const [ta, tb] = [title(a), title(b)];
    if (ta !== tb) return ta < tb ? -1 : 1;
    return a.page.id < b.page.id ? -1 : 1;
  });
}
