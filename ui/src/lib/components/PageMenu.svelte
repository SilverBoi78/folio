<script lang="ts">
  import {
    ArrowDown,
    ArrowLeftRight,
    ArrowUp,
    AppWindow,
    Database,
    FileCode,
    FileDown,
    FilePlus,
    FileUp,
    IndentDecrease,
    IndentIncrease,
    LayoutTemplate,
    Printer,
    RotateCcw,
    Share2,
    SmilePlus,
    SquarePen,
    Trash,
    Undo2,
  } from '@lucide/svelte';
  import { onMount, type Component } from 'svelte';
  import { placeAt } from '../floating';
  import { sheet } from '../touch/sheet';
  import { getAppUi, READ_ONLY_ACTIONS, type PageAction } from '../ui.svelte';
  import { databaseOf } from '../workspace/pages';
  import Keys from './Keys.svelte';
  import { stepTarget } from './tree';

  interface Props {
    pageId: string;
    anchor: HTMLElement;
    inTree: boolean;
  }

  let { pageId, anchor, inTree }: Props = $props();
  const ui = getAppUi();
  let menu: HTMLDivElement;

  let trashed = $derived(ui.workspace.isTrashed(pageId));
  let directlyTrashed = $derived(ui.workspace.byId.get(pageId)?.trashedAt != null);

  type Item = { action: PageAction; label: string; icon: Component; hint?: string; danger?: boolean };
  let items = $derived.by((): Item[] => all().filter((item) => ui.canEdit || READ_ONLY_ACTIONS.includes(item.action)));

  function all(): Item[] {
    if (trashed) {
      return directlyTrashed
        ? [
            { action: 'restore', label: 'Restore', icon: RotateCcw },
            { action: 'delete-forever', label: 'Delete forever', icon: Trash, danger: true },
          ]
        : [];
    }
    const tree = ui.workspace.tree;
    const can = (step: 'up' | 'down' | 'indent' | 'outdent') => stepTarget(tree, pageId, step) !== null;
    const isDatabase = ui.workspace.byId.get(pageId)?.kind === 'database';
    const list: Item[] = [];
    if (pageId !== ui.shownPage) list.push({ action: 'open-in-new-tab', label: 'Open in new tab', icon: AppWindow, hint: 'Ctrl+Click' });
    list.push({ action: 'add-subpage', label: isDatabase ? 'Add a row' : 'Add a page inside', icon: FilePlus });
    if (!isDatabase) list.push({ action: 'add-database', label: 'Add a database inside', icon: Database });
    if (inTree) list.push({ action: 'rename', label: 'Rename', icon: SquarePen, hint: 'F2' });
    list.push({ action: 'icon', label: 'Change icon', icon: SmilePlus });
    if (inTree) {
      if (can('up')) list.push({ action: 'up', label: 'Move up', icon: ArrowUp, hint: 'Alt+Shift+↑' });
      if (can('down')) list.push({ action: 'down', label: 'Move down', icon: ArrowDown, hint: 'Alt+Shift+↓' });
      if (can('indent')) list.push({ action: 'indent', label: 'Move into page above', icon: IndentIncrease, hint: 'Alt+Shift+→' });
      if (can('outdent')) list.push({ action: 'outdent', label: 'Move out of parent', icon: IndentDecrease, hint: 'Alt+Shift+←' });
    }
    const kind = ui.workspace.byId.get(pageId)?.kind;
    if (kind === 'template') {
      list.push(
        { action: 'use-template', label: 'New page from this template', icon: LayoutTemplate },
        { action: 'unmake-template', label: 'Stop using as template', icon: Undo2 },
      );
    } else if (kind === 'page' && !databaseOf(ui.workspace.byId, pageId) && ui.workspace.journalId !== pageId) {
      list.push({ action: 'make-template', label: 'Use as template', icon: LayoutTemplate });
    }
    if (ui.folio) list.push({ action: 'transfer', label: 'Copy or move to…', icon: ArrowLeftRight });
    if (ui.can.share) {
      list.push({ action: 'share-text', label: 'Share as text…', icon: Share2 }, { action: 'share-file', label: 'Share as a file…', icon: FileUp });
    }
    list.push(
      { action: 'export-markdown', label: 'Export as Markdown', icon: FileDown },
      { action: 'export-html', label: 'Export as HTML', icon: FileCode },
    );
    if (pageId === ui.currentId) list.push({ action: 'print', label: 'Print or save as PDF', icon: Printer, hint: 'Ctrl+P' });
    list.push({ action: 'trash', label: 'Move to trash', icon: Trash, danger: true });
    return list;
  }

  onMount(() => {
    placeAt(anchor, menu);
    menu.querySelector('button')?.focus();
  });

  function close() {
    const returnFocus = anchor;
    ui.menu = null;
    returnFocus.focus();
  }

  function onKeydown(e: KeyboardEvent) {
    if (e.key === 'Escape') {
      e.stopPropagation();
      close();
      return;
    }
    if (e.key !== 'ArrowDown' && e.key !== 'ArrowUp') return;
    e.preventDefault();
    const buttons = [...menu.querySelectorAll('button')];
    const i = buttons.indexOf(document.activeElement as HTMLButtonElement);
    buttons[(i + (e.key === 'ArrowDown' ? 1 : -1) + buttons.length) % buttons.length]?.focus();
  }
</script>

<button class="menu-backdrop" tabindex="-1" aria-label="Close menu" onclick={close}></button>
<!-- svelte-ignore a11y_interactive_supports_focus -->
<div class="menu page-menu" role="menu" aria-label="Page options" use:sheet={close} bind:this={menu} onkeydown={onKeydown}>
  {#each items as item (item.action)}
    <button type="button" role="menuitem" class:danger={item.danger} onclick={() => ui.run(item.action, pageId, anchor)}>
      <item.icon size={15} />{item.label}
      {#if item.hint}<Keys combo={item.hint} />{/if}
    </button>
  {/each}
</div>
