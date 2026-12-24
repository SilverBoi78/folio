export interface Place {
  page: string | null;
  search: string | null;
  tasks: boolean;
}

export interface Tab {
  id: number;
  from: number | null;
  place: Place;
  back: Place[];
  forward: Place[];
}

type Usable = (place: Place) => boolean;

const HISTORY_LIMIT = 50;
const CLOSED_LIMIT = 20;

export const pagePlace = (page: string | null): Place => ({ page, search: null, tasks: false });

export function samePlace(a: Place, b: Place): boolean {
  return a.page === b.page && a.search === b.search && a.tasks === b.tasks;
}

export class Tabs {
  list = $state.raw<Tab[]>([]);
  activeId = $state(0);
  active = $derived(this.list.find((t) => t.id === this.activeId) ?? this.list[0]);
  place = $derived(this.active.place);
  #closed: Place[] = [];
  #nextId = 1;

  constructor(places: Place[], active = 0) {
    this.list = (places.length ? places : [pagePlace(null)]).map((place) => this.#tab(place));
    this.activeId = (this.list[active] ?? this.list[0]).id;
  }

  go(place: Place): boolean {
    if (samePlace(place, this.place)) return false;
    this.#change((t) => ({ ...t, place, back: [...t.back, t.place].slice(-HISTORY_LIMIT), forward: [] }));
    return true;
  }

  amend(place: Place) {
    this.#change((t) => ({ ...t, place }));
  }

  canGo(direction: 'back' | 'forward', usable: Usable): boolean {
    return this.active[direction].some(usable);
  }

  travel(direction: 'back' | 'forward', usable: Usable): boolean {
    const from = this.active[direction].filter(usable);
    const place = from.pop();
    if (!place) return false;
    const other = direction === 'back' ? 'forward' : 'back';
    this.#change((t) => ({ ...t, place, [direction]: from, [other]: [...t[other], t.place] }));
    return true;
  }

  add(place: Place, select = true) {
    const tab = { ...this.#tab(place), from: select ? this.activeId : null };
    const at = this.#index(this.activeId) + 1;
    this.list = [...this.list.slice(0, at), tab, ...this.list.slice(at)];
    if (select) this.activeId = tab.id;
  }

  select(id: number) {
    if (this.list.some((t) => t.id === id)) this.activeId = id;
  }

  selectAt(index: number) {
    const tab = this.list.at(index);
    if (tab) this.activeId = tab.id;
  }

  step(by: 1 | -1) {
    this.selectAt((this.#index(this.activeId) + by + this.list.length) % this.list.length);
  }

  close(id: number) {
    const at = this.#index(id);
    if (at < 0) return;
    this.#closed = [...this.#closed, this.list[at].place].slice(-CLOSED_LIMIT);
    const rest = this.list.filter((t) => t.id !== id);
    if (!rest.length) rest.push(this.#tab(pagePlace(null)));
    if (id === this.activeId) this.activeId = rest[Math.min(at, rest.length - 1)].id;
    this.list = rest;
  }

  leave(): boolean {
    const { id, from } = this.active;
    if (from === null || !this.list.some((t) => t.id === from)) return false;
    this.close(id);
    this.select(from);
    return true;
  }

  closeOthers(id: number) {
    for (const t of this.list) if (t.id !== id) this.close(t.id);
  }

  reopen(usable: Usable): boolean {
    for (let place = this.#closed.pop(); place; place = this.#closed.pop()) {
      if (!usable(place)) continue;
      this.add(place);
      return true;
    }
    return false;
  }

  move(id: number, to: number) {
    const from = this.#index(id);
    if (from < 0 || from === to) return;
    const list = [...this.list];
    list.splice(to, 0, ...list.splice(from, 1));
    this.list = list;
  }

  prune(usable: Usable) {
    for (const t of this.list) if (t.id !== this.activeId && !usable(t.place)) this.close(t.id);
  }

  #tab(place: Place): Tab {
    return { id: this.#nextId++, from: null, place, back: [], forward: [] };
  }

  #index(id: number): number {
    return this.list.findIndex((t) => t.id === id);
  }

  #change(update: (tab: Tab) => Tab) {
    this.list = this.list.map((t) => (t.id === this.activeId ? update(t) : t));
  }
}
