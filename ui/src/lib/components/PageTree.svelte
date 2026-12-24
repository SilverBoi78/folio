<script lang="ts">
  import { tick } from 'svelte';
  import { device } from '../touch/device.svelte';
  import { hold, type HoldOptions } from '../touch/hold';
  import { getAppUi } from '../ui.svelte';
  import { displayTitle } from '../workspace/workspace.svelte';
  import { rowWindow, treeKey, typeAhead, visibleRows, zoneAt } from './tree';
  import TreeItem from './TreeItem.svelte';

  interface Props {
    scroller: HTMLElement | undefined;
  }

  let { scroller }: Props = $props();
  const ui = getAppUi();

  const ROW = $derived(device.touch ? 44 : 32);
  const OVERSCAN = 12;
  const TYPE_AHEAD_MS = 600;

  let el = $state<HTMLDivElement>();
  let rows = $derived(visibleRows(ui.workspace.tree, ui.expanded));
  let indexOf = $derived(new Map(rows.map((r, i) => [r.node.page.id, i])));
  let focusId = $state<string | null>(null);
  let tabStop = $derived(
    focusId && indexOf.has(focusId) ? focusId : ui.currentId && indexOf.has(ui.currentId) ? ui.currentId : (rows[0]?.node.page.id ?? null),
  );
  let viewTop = $state(0);
  let viewHeight = $state(800);
  let range = $derived(rowWindow(rows.length, ROW, viewTop, viewHeight, OVERSCAN));
  let shown = $derived.by(() => {
    const [first, last] = range;
    const list = rows.slice(first, last).map((row, k) => ({ row, index: first + k }));
    for (const id of [tabStop, ui.renamingId, ui.drag?.id]) {
      const i = id ? indexOf.get(id) : undefined;
      if (i !== undefined && (i < first || i >= last) && !list.some((s) => s.index === i)) list.push({ row: rows[i], index: i });
    }
    return list;
  });
  let typed = '';
  let typedAt = 0;

  const holding: HoldOptions = {
    pick: (target) => (target.closest('button') ? null : target.closest<HTMLElement>('[data-page-id]')),
    hold: (row) => openMenu(row),
    drag: {
      start: (row) => {
        if (!ui.canEdit) return false;
        ui.drag = { id: row.dataset.pageId!, overId: null, zone: null };
        return true;
      },
      move: (x, y) => {
        if (!ui.drag) return;
        const over = document.elementFromPoint(x, y);
        const row = over?.closest<HTMLElement>('[data-page-id]');
        if (row && el?.contains(row)) {
          const rect = row.getBoundingClientRect();
          ui.drag.overId = row.dataset.pageId!;
          ui.drag.zone = zoneAt((y - rect.top) / rect.height);
        } else {
          ui.drag.overId = null;
          ui.drag.zone = over?.closest('[data-root-drop]') ? 'after' : null;
        }
      },
      drop: () => {
        const drag = ui.drag;
        ui.drag = null;
        if (drag?.zone && drag.overId !== drag.id) ui.drop(drag.id, drag.overId, drag.zone);
      },
      cancel: () => (ui.drag = null),
      scroller: () => scroller,
    },
  };

  function openMenu(row: HTMLElement) {
    ui.menu = { pageId: row.dataset.pageId!, anchor: row, inTree: true };
  }

  $effect(() => {
    const box = scroller;
    const tree = el;
    if (!box || !tree) return;
    const measure = () => {
      viewTop = box.scrollTop - offsetIn(tree, box);
      viewHeight = box.clientHeight;
    };
    measure();
    box.addEventListener('scroll', measure, { passive: true });
    const resize = new ResizeObserver(measure);
    resize.observe(box);
    resize.observe(tree);
    return () => {
      box.removeEventListener('scroll', measure);
      resize.disconnect();
    };
  });

  $effect(() => {
    const id = ui.currentId;
    if (id && indexOf.has(id) && document.activeElement?.closest('[role="tree"]') !== el) focusId = id;
  });

  function offsetIn(node: HTMLElement, ancestor: HTMLElement): number {
    return node.getBoundingClientRect().top - ancestor.getBoundingClientRect().top + ancestor.scrollTop;
  }

  async function focusRow(index: number) {
    const row = rows[index];
    if (!row || !el) return;
    focusId = row.node.page.id;
    if (scroller) {
      const top = offsetIn(el, scroller) + index * ROW;
      if (top < scroller.scrollTop) scroller.scrollTop = top;
      else if (top + ROW > scroller.scrollTop + scroller.clientHeight) scroller.scrollTop = top + ROW - scroller.clientHeight;
    }
    await tick();
    document.getElementById(`tree-row-${row.node.page.id}`)?.focus();
  }

  function onKeydown(e: KeyboardEvent) {
    const target = e.target as HTMLElement;
    if (target.getAttribute('role') !== 'treeitem') return;
    const id = target.dataset.pageId;
    const at = id ? (indexOf.get(id) ?? -1) : -1;
    if (at < 0) return;
    const mod = e.ctrlKey || e.metaKey;

    if (e.key === 'Enter' || e.key === ' ') {
      e.preventDefault();
      ui.open(id!);
      return;
    }
    if (e.key === 'F2') {
      e.preventDefault();
      if (ui.guard()) ui.renamingId = id!;
      return;
    }
    if (e.key === 'ContextMenu' || (e.shiftKey && e.key === 'F10')) {
      e.preventDefault();
      ui.menu = { pageId: id!, anchor: target, inTree: true };
      return;
    }
    if (e.key === 'Delete' && !mod && !e.altKey) {
      e.preventDefault();
      if (!ui.guard()) return;
      const next = rows[at + 1]?.node.page.id ?? rows[at - 1]?.node.page.id ?? null;
      void ui.run('trash', id!).then(() => {
        const i = next ? indexOf.get(next) : undefined;
        if (i !== undefined) void focusRow(i);
      });
      return;
    }
    if (e.altKey && e.shiftKey && (e.key === 'ArrowUp' || e.key === 'ArrowDown' || e.key === 'ArrowLeft' || e.key === 'ArrowRight')) {
      e.preventDefault();
      const step = { ArrowUp: 'up', ArrowDown: 'down', ArrowLeft: 'outdent', ArrowRight: 'indent' } as const;
      void ui.run(step[e.key], id!).then(() => {
        const i = indexOf.get(id!);
        if (i !== undefined) void focusRow(i);
      });
      return;
    }
    if (mod || e.altKey) return;

    const move = treeKey(rows, at, e.key, ui.expanded);
    if (move) {
      e.preventDefault();
      if ('focus' in move) void focusRow(move.focus);
      else ui.toggleExpanded('expand' in move ? move.expand : move.collapse);
      return;
    }
    if (e.key.length === 1 && e.key !== ' ') {
      const now = performance.now();
      typed = now - typedAt < TYPE_AHEAD_MS ? typed + e.key : e.key;
      typedAt = now;
      const found = typeAhead(rows, at, typed, (r) => displayTitle(r.node.page));
      if (found !== null) {
        e.preventDefault();
        void focusRow(found);
      }
    }
  }
</script>

{#if rows.length}
  <!-- svelte-ignore a11y_interactive_supports_focus -->
  <div
    class="tree"
    role="tree"
    aria-label="Pages"
    bind:this={el}
    style:height="{rows.length * ROW}px"
    style:--row-height="{ROW}px"
    onkeydown={onKeydown}
    use:hold={holding}
  >
    {#each shown as { row, index } (row.node.page.id)}
      <TreeItem {row} top={index * ROW} focusable={row.node.page.id === tabStop} onFocusRow={() => (focusId = row.node.page.id)} />
    {/each}
  </div>
{/if}

<style>
  .tree {
    position: relative;
    contain: size layout style;
    width: 100%;
  }
</style>
