<script lang="ts">
  import type { VirtualElement } from '@floating-ui/dom';
  import {
    ArrowDown,
    ArrowUp,
    Bold,
    CalendarDays,
    CalendarX,
    Camera,
    Code,
    CopyPlus,
    Database,
    ExternalLink,
    Heading1,
    Heading2,
    Heading3,
    Image as ImageIcon,
    Italic,
    LayoutTemplate,
    FilePlus,
    FileSymlink,
    FileText,
    Lightbulb,
    Link,
    List,
    ListChecks,
    ListCollapse,
    ListOrdered,
    Minus,
    Quote,
    Strikethrough,
    Table,
    Trash,
    Type,
    Underline,
    Unlink,
    X,
  } from '@lucide/svelte';
  import { Editor, type JSONContent } from '@tiptap/core';
  import type { Node as PMNode } from '@tiptap/pm/model';
  import { Selection, type Transaction } from '@tiptap/pm/state';
  import type { SuggestionProps } from '@tiptap/suggestion';
  import { yCursorPlugin, yCursorPluginKey } from '@tiptap/y-tiptap';
  import { getAllContexts, mount, onDestroy, onMount, unmount, untrack, type Component } from 'svelte';
  import Calendar from '../components/Calendar.svelte';
  import { addDays, today, type DateChoice } from '../dates';
  import DatabaseView from '../database/DatabaseView.svelte';
  import Popover from '../database/Popover.svelte';
  import type { Backend } from '../backend';
  import { message } from '../errors';
  import { inkOn, type Presence } from '../sync/presence.svelte';
  import { blockAt, deleteBlock, duplicateBlock, insertParagraphAfter, moveBlock } from './blockActions';
  import { editorExtensions } from './extensions';
  import { IMAGE_TYPES, type ImageAttrs } from './image';
  import type { LinkItem, PageDirectory } from './pageLink';
  import { highlightIndices } from '../search/fuzzy';
  import { outlineOf, type Heading } from './outline';
  import { slashItems, templateItems, type SlashIcon, type SlashItem, type TemplateRef } from './slash';
  import { templateVarsKey } from './templateVars';
  import { placeAt } from '../floating';
  import { device } from '../touch/device.svelte';
  import { dockIn } from '../touch/dock';
  import { layer } from '../touch/layers';
  import TouchBar from './TouchBar.svelte';
  import type * as Y from 'yjs';
  import './editor.css';

  interface Props {
    doc: Y.Doc;
    backend: Backend;
    pages: PageDirectory;
    linkItems: (query: string) => LinkItem[];
    createPage: (title: string) => string;
    createDatabase: () => Promise<string | null>;
    templates: () => TemplateRef[];
    insertTemplate: (id: string) => Promise<JSONContent[] | null>;
    isTemplate: boolean;
    onOpenTag: (tag: string) => void;
    editable: boolean;
    dock?: HTMLElement | null;
    presence?: Presence | null;
    onExitTop?: () => void;
    onOutline?: (headings: Heading[]) => void;
  }

  let {
    doc,
    backend,
    pages,
    linkItems,
    createPage,
    createDatabase,
    templates,
    insertTemplate,
    isTemplate,
    onOpenTag,
    editable,
    dock = null,
    presence = null,
    onExitTop,
    onOutline,
  }: Props = $props();
  const contexts = getAllContexts();

  type Menu<T> = { items: T[]; index: number; rect: DOMRect | null; run: (item: T) => void };

  const touch = device.touch;
  let writing = $state(false);
  let touchBar = $state<ReturnType<typeof TouchBar>>();
  let host: HTMLDivElement;
  let formatMenu: HTMLDivElement;
  let tableMenu: HTMLDivElement;
  let slashMenu = $state<HTMLDivElement>();
  let linkMenuEl = $state<HTMLDivElement>();
  let blockMenu = $state<HTMLDivElement>();
  let fileInput: HTMLInputElement;
  let cameraInput = $state<HTMLInputElement>()!;
  let editor = $state.raw<Editor | null>(null);

  let tick = $state(0);
  let notice = $state<string | null>(null);
  const OUTLINE_DELAY_MS = 200;
  let outlineTimer: ReturnType<typeof setTimeout> | undefined;
  let noticeTimer: ReturnType<typeof setTimeout> | undefined;

  let slash = $state<Menu<SlashItem> | null>(null);
  let linkMenu = $state<Menu<LinkItem> | null>(null);
  let dueMenu = $state<Menu<DateChoice> | null>(null);
  let dueMenuEl = $state<HTMLDivElement>();
  let dueEdit = $state<{ pos: number; date: string | null } | null>(null);
  const SLASH_ICONS: Record<SlashIcon, Component> = {
    text: Type,
    h1: Heading1,
    h2: Heading2,
    h3: Heading3,
    bullet: List,
    numbered: ListOrdered,
    check: ListChecks,
    quote: Quote,
    code: Code,
    callout: Lightbulb,
    divider: Minus,
    toggle: ListCollapse,
    table: Table,
    image: ImageIcon,
    photo: Camera,
    link: FileSymlink,
    database: Database,
    template: LayoutTemplate,
    due: CalendarDays,
  };

  let handleBlock: { node: PMNode; pos: number } | null = null;
  let menuBlockPos = $state<number | null>(null);
  let handleEl: HTMLDivElement;

  let linkEditing = $state(false);
  let linkValue = $state('');

  const slashContext = {
    pickImage: () => fileInput.click(),
    takePhoto: device.touch ? () => cameraInput.click() : undefined,
    createDatabase: () => createDatabase(),
    templates: () => templates(),
    insertTemplate: (id: string) => insertTemplate(id),
  };
  const blockItems = slashItems(slashContext);
  const items = () => [...blockItems, ...templateItems(slashContext)];

  function isActive(name: string, attrs?: Record<string, unknown>): boolean {
    void tick;
    return editor?.isActive(name, attrs) ?? false;
  }

  function showNotice(message: string) {
    notice = message;
    clearTimeout(noticeTimer);
    noticeTimer = setTimeout(() => (notice = null), 5000);
  }

  async function insertImages(ed: Editor, files: File[], pos?: number) {
    const images: ImageAttrs[] = [];
    const follow = ({ transaction }: { transaction: Transaction }) => {
      if (pos !== undefined) pos = transaction.mapping.map(pos);
    };
    ed.on('transaction', follow);
    for (const file of files) {
      if (!IMAGE_TYPES.includes(file.type)) {
        showNotice(`${file.name} isn't a supported image. Use PNG, JPEG, GIF, WebP or AVIF.`);
        continue;
      }
      try {
        const info = await backend.putAttachment(new Uint8Array(await file.arrayBuffer()));
        images.push({ attachment: info.id, alt: file.name.replace(/\.[^.]+$/, '') });
      } catch (e) {
        showNotice(`Couldn't add ${file.name}: ${message(e)}`);
      }
    }
    ed.off('transaction', follow);
    if (images.length && !ed.isDestroyed) ed.chain().focus().insertImages(images, pos).run();
  }

  function createHandle(): HTMLDivElement {
    const el = document.createElement('div');
    el.className = 'drag-handle';
    el.innerHTML = `
      <button type="button" class="handle-btn" data-action="add" aria-label="Add a block below" title="Add a block below">
        <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"><path d="M5 12h14M12 5v14"/></svg>
      </button>
      <button type="button" class="handle-btn grip" data-action="menu" aria-label="Drag to move, click for options" title="Drag to move, click for options (Alt+Shift+↑/↓ moves too)">
        <svg width="16" height="16" viewBox="0 0 24 24" fill="currentColor"><circle cx="9" cy="6" r="1.6"/><circle cx="15" cy="6" r="1.6"/><circle cx="9" cy="12" r="1.6"/><circle cx="15" cy="12" r="1.6"/><circle cx="9" cy="18" r="1.6"/><circle cx="15" cy="18" r="1.6"/></svg>
      </button>`;
    el.addEventListener('mousedown', (e) => {
      if ((e.target as HTMLElement).closest('[data-action="add"]')) e.preventDefault();
    });
    el.addEventListener('click', (e) => {
      const action = (e.target as HTMLElement).closest<HTMLElement>('[data-action]')?.dataset.action;
      if (!editor || !handleBlock) return;
      if (action === 'add') {
        insertParagraphAfter(editor, blockAt(editor.state, handleBlock.pos), '/');
      } else if (action === 'menu') {
        openBlockMenu(handleBlock.pos);
      }
    });
    return el;
  }

  function openBlockMenu(pos: number) {
    menuBlockPos = pos;
    editor?.commands.lockDragHandle();
  }

  function closeBlockMenu() {
    menuBlockPos = null;
    editor?.commands.unlockDragHandle();
  }

  function blockAction(action: 'up' | 'down' | 'duplicate' | 'delete') {
    if (!editor || menuBlockPos === null) return;
    const block = blockAt(editor.state, menuBlockPos);
    closeBlockMenu();
    if (action === 'up') moveBlock(editor, block, -1);
    else if (action === 'down') moveBlock(editor, block, 1);
    else if (action === 'duplicate') duplicateBlock(editor, block);
    else deleteBlock(editor, block);
    editor.view.focus();
  }

  function menuKeyDown<T>(menu: Menu<T> | null, event: KeyboardEvent, close: () => void): boolean {
    if (!menu) return false;
    const count = menu.items.length;
    if (event.key === 'ArrowDown' || (event.key === 'Tab' && !event.shiftKey)) {
      if (count) menu.index = (menu.index + 1) % count;
      return true;
    }
    if (event.key === 'ArrowUp' || (event.key === 'Tab' && event.shiftKey)) {
      if (count) menu.index = (menu.index - 1 + count) % count;
      return true;
    }
    if (event.key === 'Enter') {
      const item = menu.items[menu.index];
      if (!item) return false;
      menu.run(item);
      return true;
    }
    if (event.key === 'Escape') {
      close();
      return true;
    }
    return false;
  }

  function menuState<T>(props: SuggestionProps<T>): Menu<T> {
    return { items: props.items, index: 0, rect: props.clientRect?.() ?? null, run: (item: T) => props.command(item) };
  }

  function placeMenu(rect: DOMRect | null | undefined, el: HTMLElement | undefined) {
    if (!rect || !el || touch) return;
    placeAt({ getBoundingClientRect: () => rect }, el, 'bottom-start', 6);
  }

  onMount(() => {
    handleEl = createHandle();
    const ed: Editor = new Editor({
      element: host,
      editable,
      extensions: editorExtensions({
        doc,
        resolveImageUrl: (id) => backend.attachmentUrl(id),
        onImageFiles: (ed, files, pos) => void insertImages(ed, files, pos),
        touch,
        dragHandle: handleEl,
        onHandleNode: (node, pos) => (handleBlock = node ? { node, pos } : null),
        formatMenu,
        onFormatMenuHide: () => (linkEditing = false),
        tableMenu,
        tableAnchor: (): HTMLElement | null => {
          const { from } = ed.state.selection;
          const dom: Node = ed.view.domAtPos(from).node;
          return (dom instanceof HTMLElement ? dom : dom.parentElement)?.closest('table') ?? null;
        },
        slash: {
          items,
          render: () => ({
            onStart: (props) => (slash = menuState(props)),
            onUpdate: (props) => (slash = menuState(props)),
            onKeyDown: ({ event }) => menuKeyDown(slash, event, () => (slash = null)),
            onExit: () => (slash = null),
          }),
        },
        pages,
        linkSuggestion: {
          items: (query) => linkItems(query),
          createPage: (title) => createPage(title),
          render: () => ({
            onStart: (props) => (linkMenu = menuState(props)),
            onUpdate: (props) => (linkMenu = menuState(props)),
            onKeyDown: ({ event }) => menuKeyDown(linkMenu, event, () => (linkMenu = null)),
            onExit: () => (linkMenu = null),
          }),
        },
        onOpenTag: (tag) => onOpenTag(tag),
        onOpenDueDate: (pos) => {
          if (!ed.isEditable) return;
          const node = ed.state.doc.nodeAt(pos);
          if (node?.type.name === 'dueDate') dueEdit = { pos, date: node.attrs.date ?? null };
        },
        isTemplate: () => isTemplate,
        dueDateSuggestion: {
          render: () => ({
            onStart: (props) => (dueMenu = menuState(props)),
            onUpdate: (props) => (dueMenu = menuState(props)),
            onKeyDown: ({ event }) => (dueMenu?.items.length ? menuKeyDown(dueMenu, event, () => (dueMenu = null)) : false),
            onExit: () => (dueMenu = null),
          }),
        },
        renderDatabase: (target, attrs) => {
          const view = mount(DatabaseView, {
            target,
            props: {
              databaseId: attrs.databaseId,
              inline: true,
              initialView: attrs.viewId,
              get readonly() {
                return !editable;
              },
            },
            context: contexts,
          });
          return () => void unmount(view);
        },
      }),
      editorProps: {
        attributes: { class: 'prose', 'aria-label': 'Page content', spellcheck: 'true' },
        handleClick: (view, pos, event) => {
          if (!(event.ctrlKey || event.metaKey)) return false;
          const link = view.state.doc
            .resolve(pos)
            .marks()
            .find((m) => m.type.name === 'link');
          if (!link?.attrs.href) return false;
          openLink(link.attrs.href);
          return true;
        },
        ...(touch ? touchProps : {}),
        handleKeyDown: (view, event) => {
          if (event.key !== 'ArrowUp' || !onExitTop) return false;
          const { empty } = view.state.selection;
          const head = view.state.selection.$head;
          const first = Selection.atStart(view.state.doc).$head;
          const atTop = empty && head.start() === first.start() && view.endOfTextblock('up');
          if (!atTop) return false;
          onExitTop();
          return true;
        },
      },
      onTransaction: ({ transaction }) => {
        tick++;
        if (!transaction.docChanged) return;
        clearTimeout(outlineTimer);
        outlineTimer = setTimeout(() => onOutline?.(outlineOf(ed.state.doc)), OUTLINE_DELAY_MS);
      },
    });
    if (touch) {
      ed.on('focus', () => (writing = true));
      ed.on('blur', () => (writing = false));
    }
    editor = ed;
    onOutline?.(outlineOf(ed.state.doc));
    const stopReady = backend.onAttachmentReady((id) => {
      for (const img of host.querySelectorAll<HTMLImageElement>(`img[data-attachment="${CSS.escape(id)}"]`)) {
        img.src = backend.attachmentUrl(id, true);
      }
    });
    return stopReady;
  });

  onDestroy(() => {
    clearTimeout(noticeTimer);
    clearTimeout(outlineTimer);
    editor?.destroy();
  });

  $effect(() => {
    const ed = editor;
    const awareness = presence?.awareness;
    if (!ed || !awareness) return;
    const me = presence!.user.id;
    untrack(() =>
      ed.registerPlugin(
        yCursorPlugin(awareness, {
          cursorBuilder: buildCaret,
          selectionBuilder: buildSelection,
          awarenessStateFilter: (here: number, there: number, state: { user?: { id?: string } } | null) =>
            here !== there && state?.user?.id !== me,
        }),
      ),
    );
    return () => {
      if (!ed.isDestroyed) untrack(() => ed.unregisterPlugin(yCursorPluginKey));
    };
  });

  function buildCaret(user: { name?: string; color?: string }): HTMLElement {
    const caret = document.createElement('span');
    caret.className = 'collab-caret';
    caret.style.setProperty('--who', user.color ?? 'var(--accent)');
    if (user.color) caret.style.setProperty('--who-ink', inkOn(user.color));
    const label = document.createElement('span');
    label.className = 'collab-label';
    label.textContent = user.name ?? '';
    caret.append(label);
    return caret;
  }

  function buildSelection(user: { color?: string }) {
    return { class: 'collab-selection', style: `--who: ${user.color ?? 'var(--accent)'}` };
  }

  $effect(() => {
    editor?.setEditable(editable);
  });

  $effect(() => {
    void isTemplate;
    const ed = editor;
    if (ed && !ed.isDestroyed) untrack(() => ed.view.dispatch(ed.state.tr.setMeta(templateVarsKey, true)));
  });

  $effect(() => placeMenu(slash?.rect, slashMenu));

  $effect(() => placeMenu(linkMenu?.rect, linkMenuEl));

  $effect(() => placeMenu(dueMenu?.rect, dueMenuEl));

  $effect(() => {
    if (!dueMenu || !dueMenuEl) return;
    dueMenuEl.querySelector(`[data-index="${dueMenu.index}"]`)?.scrollIntoView({ block: 'nearest' });
  });

  $effect(() => {
    if (!slash || !slashMenu) return;
    slashMenu.querySelector(`[data-index="${slash.index}"]`)?.scrollIntoView({ block: 'nearest' });
  });

  $effect(() => {
    if (!linkMenu || !linkMenuEl) return;
    linkMenuEl.querySelector(`[data-index="${linkMenu.index}"]`)?.scrollIntoView({ block: 'nearest' });
  });

  $effect(() => {
    if (menuBlockPos === null || !blockMenu) return;
    const el = blockMenu;
    placeAt(handleEl, el);
    el.querySelector<HTMLElement>('button')?.focus();
  });

  export function focusStart(text = '') {
    if (!editor) return;
    editor.view.focus();
    const chain = editor
      .chain()
      .focus()
      .command(({ tr }) => {
        tr.setSelection(Selection.atStart(tr.doc));
        return true;
      });
    if (text) chain.insertContent(text);
    chain.run();
  }

  export function focusEnd() {
    if (!editor || (touch && !editor.isEmpty)) return;
    editor.view.focus();
    editor.commands.focus('end');
  }

  export function elementAt(pos: number): HTMLElement | null {
    if (!editor || editor.isDestroyed || pos >= editor.state.doc.content.size) return null;
    const dom = editor.view.nodeDOM(pos);
    return dom instanceof HTMLElement ? dom : null;
  }

  export function goTo(pos: number) {
    elementAt(pos)?.scrollIntoView({ block: 'start' });
    if (touch) return;
    editor?.commands.setTextSelection(pos + 1);
    editor?.view.focus();
  }

  export function revealTask(position: number) {
    if (!editor) return;
    const items: number[] = [];
    editor.state.doc.descendants((node, pos) => {
      if (node.type.name === 'taskItem') items.push(pos);
      return true;
    });
    const pos = items[position];
    if (pos === undefined) return;
    const dom = editor.view.nodeDOM(pos);
    if (!(dom instanceof HTMLElement)) return;
    dom.scrollIntoView({ block: 'center' });
    dom.classList.add('revealed');
    setTimeout(() => dom.classList.remove('revealed'), 1600);
    if (!touch) editor.chain().focus().setTextSelection(pos + 2).run();
  }

  function nodeAnchor(pos: number): VirtualElement {
    return {
      getBoundingClientRect: () => {
        const dom = editor?.view.nodeDOM(pos);
        return dom instanceof HTMLElement ? dom.getBoundingClientRect() : host.getBoundingClientRect();
      },
      contextElement: host,
    };
  }

  function setDueDate(date: string | null) {
    const edit = dueEdit;
    dueEdit = null;
    if (!editor || !edit) return;
    const node = editor.state.doc.nodeAt(edit.pos);
    if (node?.type.name !== 'dueDate') return;
    if (date) {
      editor
        .chain()
        .command(({ tr }) => {
          tr.setNodeMarkup(edit.pos, undefined, { ...node.attrs, date });
          return true;
        })
        .focus(edit.pos + 1)
        .run();
    } else {
      editor
        .chain()
        .focus()
        .deleteRange({ from: edit.pos, to: edit.pos + node.nodeSize })
        .run();
    }
  }

  const CARET_ROOM = 56;
  const touchProps = {
    scrollMargin: { top: 24, bottom: CARET_ROOM, left: 0, right: 0 },
    scrollThreshold: { top: 24, bottom: CARET_ROOM, left: 0, right: 0 },
    handleDOMEvents: {
      mousedown: (view: Editor['view'], event: MouseEvent) => {
        if (view.hasFocus() || !linkUnder(event)) return false;
        event.preventDefault();
        return true;
      },
      click: (view: Editor['view'], event: MouseEvent) => {
        const found = view.hasFocus() ? null : linkUnder(event);
        if (!found) return false;
        event.preventDefault();
        if (found.dataset.tag) onOpenTag(found.dataset.tag);
        else openLink(found.getAttribute('href') ?? '');
        return true;
      },
    },
  };

  function linkUnder(event: MouseEvent): HTMLElement | null {
    return (event.target as HTMLElement).closest<HTMLElement>('a[href], [data-tag]');
  }

  function openLink(href: string) {
    if (href) backend.openExternal(href).catch(() => showNotice("Couldn't open that link."));
  }

  function checkWithoutKeyboard(e: Event) {
    const box = e.target as HTMLInputElement;
    const item = box.type === 'checkbox' ? box.closest<HTMLElement>('li[data-type="taskItem"]') : null;
    if (!touch || !item || !editor?.isEditable || editor.view.hasFocus()) return;
    e.stopPropagation();
    const pos = editor.view.posAtDOM(item, 0) - 1;
    if (editor.state.doc.nodeAt(pos)?.type.name === 'taskItem') {
      editor.view.dispatch(editor.state.tr.setNodeAttribute(pos, 'checked', box.checked));
    }
  }

  $effect(() => {
    void device.height;
    void linkMenu;
    void slash;
    void dueMenu;
    if (!touch || !untrack(() => writing)) return;
    const frame = requestAnimationFrame(() => {
      const ed = editor;
      if (ed && !ed.isDestroyed) ed.view.dispatch(ed.state.tr.scrollIntoView());
    });
    return () => cancelAnimationFrame(frame);
  });

  $effect(() => {
    if (device.keyboard) return () => untrack(() => writing) && editor?.commands.blur();
  });

  $effect(() => {
    if (slash || linkMenu || dueMenu) touchBar?.closePanel();
  });

  function cancelLink() {
    linkEditing = false;
    editor?.commands.focus();
  }

  function startLinkEdit() {
    linkValue = editor?.getAttributes('link').href ?? '';
    linkEditing = true;
  }

  function applyLink(e: SubmitEvent) {
    e.preventDefault();
    if (!editor) return;
    const href = linkValue.trim();
    const address = /^[a-z][a-z0-9+.-]*:/i.test(href) ? href : `https://${href}`;
    const chain = editor.chain().focus();
    if (!href) chain.extendMarkRange('link').unsetLink().run();
    else if (editor.state.selection.empty && !editor.isActive('link')) {
      chain.insertContent([{ type: 'text', text: href, marks: [{ type: 'link', attrs: { href: address } }] }, { type: 'text', text: ' ' }]).run();
    } else chain.extendMarkRange('link').setLink({ href: address }).run();
    linkEditing = false;
  }

  function onLinkKeydown(e: KeyboardEvent) {
    if (e.key === 'Escape') {
      e.preventDefault();
      cancelLink();
    }
  }

  function onMenuKeydown(e: KeyboardEvent) {
    if (e.key === 'Escape') {
      e.stopPropagation();
      closeBlockMenu();
      editor?.view.focus();
      return;
    }
    if (e.key !== 'ArrowDown' && e.key !== 'ArrowUp') return;
    e.preventDefault();
    const buttons = [...(blockMenu?.querySelectorAll('button') ?? [])];
    const i = buttons.indexOf(document.activeElement as HTMLButtonElement);
    buttons[(i + (e.key === 'ArrowDown' ? 1 : -1) + buttons.length) % buttons.length]?.focus();
  }

  async function onPhotoTaken() {
    const [photo] = cameraInput.files ?? [];
    const named = photo && new File([photo], 'Photo.jpg', { type: photo.type || 'image/jpeg' });
    cameraInput.value = '';
    if (editor && named) await insertImages(editor, [named]);
  }

  async function onFilePicked() {
    const files = [...(fileInput.files ?? [])];
    fileInput.value = '';
    if (editor && files.length) await insertImages(editor, files);
  }
</script>

<div class="editor-host" onchangecapture={checkWithoutKeyboard} bind:this={host}></div>

<input
  class="visually-hidden"
  type="file"
  accept={IMAGE_TYPES.join(',')}
  multiple
  tabindex="-1"
  aria-hidden="true"
  bind:this={fileInput}
  onchange={onFilePicked}
/>
{#if touch}
  <input
    class="visually-hidden"
    type="file"
    accept="image/*"
    capture="environment"
    tabindex="-1"
    aria-hidden="true"
    bind:this={cameraInput}
    onchange={onPhotoTaken}
  />
{/if}

{#snippet linkForm()}
  <form class="link-form" novalidate onsubmit={applyLink}>
    <!-- svelte-ignore a11y_autofocus -->
    <input
      type="url"
      placeholder="Paste or type a link"
      aria-label="Link address"
      bind:value={linkValue}
      onkeydown={onLinkKeydown}
      autofocus
    />
    {#if isActive('link')}
      <button
        type="button"
        title="Open link"
        aria-label="Open link"
        onclick={() => linkValue && openLink(linkValue)}><ExternalLink size={15} /></button
      >
      <button
        type="button"
        title="Remove link"
        aria-label="Remove link"
        onclick={() => {
          editor?.chain().focus().extendMarkRange('link').unsetLink().run();
          linkEditing = false;
        }}><Unlink size={15} /></button
      >
    {/if}
    {#if touch}
      <button type="submit" class="done">Done</button>
      <button type="button" aria-label="Cancel" onclick={cancelLink}><X size={18} /></button>
    {/if}
  </form>
{/snippet}

<div class="floating-parking">
  <div class="toolbar" bind:this={formatMenu} role="toolbar" aria-label="Text formatting">
    {#if linkEditing && !touch}
      {@render linkForm()}
    {:else}
      <button
        type="button"
        aria-pressed={isActive('bold')}
        title="Bold (Ctrl+B)"
        aria-label="Bold"
        onclick={() => editor?.chain().focus().toggleBold().run()}><Bold size={15} /></button
      >
      <button
        type="button"
        aria-pressed={isActive('italic')}
        title="Italic (Ctrl+I)"
        aria-label="Italic"
        onclick={() => editor?.chain().focus().toggleItalic().run()}><Italic size={15} /></button
      >
      <button
        type="button"
        aria-pressed={isActive('underline')}
        title="Underline (Ctrl+U)"
        aria-label="Underline"
        onclick={() => editor?.chain().focus().toggleUnderline().run()}><Underline size={15} /></button
      >
      <button
        type="button"
        aria-pressed={isActive('strike')}
        title="Strikethrough (Ctrl+Shift+S)"
        aria-label="Strikethrough"
        onclick={() => editor?.chain().focus().toggleStrike().run()}><Strikethrough size={15} /></button
      >
      <button
        type="button"
        aria-pressed={isActive('code')}
        title="Inline code (Ctrl+E)"
        aria-label="Inline code"
        onclick={() => editor?.chain().focus().toggleCode().run()}><Code size={15} /></button
      >
      <span class="sep" aria-hidden="true"></span>
      <button type="button" aria-pressed={isActive('link')} title="Link" aria-label="Link" onclick={startLinkEdit}
        ><Link size={15} /></button
      >
    {/if}
  </div>

  <div class="toolbar compact" bind:this={tableMenu} role="toolbar" aria-label="Table">
    <button type="button" title="Add a row below" onclick={() => editor?.chain().focus().addRowAfter().run()}
      >+ Row</button
    >
    <button type="button" title="Add a column to the right" onclick={() => editor?.chain().focus().addColumnAfter().run()}
      >+ Column</button
    >
    <span class="sep" aria-hidden="true"></span>
    <button type="button" title="Delete this row" onclick={() => editor?.chain().focus().deleteRow().run()}
      >− Row</button
    >
    <button type="button" title="Delete this column" onclick={() => editor?.chain().focus().deleteColumn().run()}
      >− Column</button
    >
    <button
      type="button"
      title="Delete table"
      aria-label="Delete table"
      onclick={() => editor?.chain().focus().deleteTable().run()}><Trash size={14} /></button
    >
  </div>
</div>

{#snippet suggestions()}
  {#if slash}
    <div class="menu slash-menu" role="listbox" aria-label="Insert a block" bind:this={slashMenu}>
      {#each slash.items as item, i (item.id)}
        {@const Icon = SLASH_ICONS[item.icon]}
        <button
          type="button"
          role="option"
          aria-selected={i === slash.index}
          data-index={i}
          onmousedown={(e) => e.preventDefault()}
          onmouseenter={() => slash && (slash.index = i)}
          onclick={() => slash?.run(item)}
        >
          <span class="menu-icon"><Icon size={16} /></span>
          <span class="menu-title">{item.title}</span>
          {#if item.icon === 'template'}<small class="menu-hint">{item.hint}</small>{:else if item.hint}<kbd>{item.hint}</kbd>{/if}
        </button>
      {:else}
        <p class="menu-empty">No matching blocks</p>
      {/each}
    </div>
  {/if}

  {#if linkMenu}
    <div class="menu link-menu" role="listbox" aria-label="Link to a page" bind:this={linkMenuEl}>
      {#each linkMenu.items as item, i (item.kind === 'page' ? item.id : 'create')}
        <button
          type="button"
          role="option"
          aria-selected={i === linkMenu.index}
          data-index={i}
          onmousedown={(e) => e.preventDefault()}
          onmouseenter={() => linkMenu && (linkMenu.index = i)}
          onclick={() => linkMenu?.run(item)}
        >
          {#if item.kind === 'page'}
            <span class="menu-icon emo">{#if item.icon}{item.icon}{:else}<FileText size={16} />{/if}</span>
            <span class="menu-title">
              <span class="menu-name"
                >{#each highlightIndices(item.title, item.indices) as part, j (j)}{#if part.hit}<b>{part.text}</b
                    >{:else}{part.text}{/if}{/each}</span
              >
              {#if item.path}<small>{item.path}</small>{/if}
            </span>
          {:else}
            <span class="menu-icon"><FilePlus size={16} /></span>
            <span class="menu-title">
              <span class="menu-name">Create “{item.title}”</span>
              <small>New page inside this one</small>
            </span>
          {/if}
        </button>
      {:else}
        <p class="menu-empty">No other pages yet. Type a name to create one.</p>
      {/each}
    </div>
  {/if}

  {#if dueMenu?.items.length}
    <div class="menu due-menu" role="listbox" aria-label="Pick a due date" bind:this={dueMenuEl}>
      {#each dueMenu.items as item, i (`${item.date}|${item.label}`)}
        <button
          type="button"
          role="option"
          aria-selected={i === dueMenu.index}
          data-index={i}
          onmousedown={(e) => e.preventDefault()}
          onmouseenter={() => dueMenu && (dueMenu.index = i)}
          onclick={() => dueMenu?.run(item)}
        >
          <span class="menu-icon"><CalendarDays size={16} /></span>
          <span class="menu-title">{item.label}</span>
          {#if item.hint !== item.label}<small class="menu-hint">{item.hint}</small>{/if}
        </button>
      {/each}
    </div>
  {/if}
{/snippet}

{#if touch}
  <div
    class="dock-panel"
    role="presentation"
    onmousedown={(e) => !(e.target as HTMLElement).closest('input') && e.preventDefault()}
    use:dockIn={dock}
  >
    {#if editable && (writing || linkEditing)}
      {@render suggestions()}
      {#if linkEditing}
        <div class="toolbar docked" role="toolbar" aria-label="Link">{@render linkForm()}</div>
      {:else if editor}
        <TouchBar
          {editor}
          {tick}
          {items}
          icons={SLASH_ICONS}
          onLink={startLinkEdit}
          onImage={() => fileInput.click()}
          onOpenLink={openLink}
          {onOpenTag}
          bind:this={touchBar}
        />
      {/if}
    {/if}
  </div>
{:else}
  {@render suggestions()}
{/if}

{#if dueEdit}
  {@const now = today()}
  <Popover anchor={nodeAnchor(dueEdit.pos)} label="Due date" width="auto" onClose={() => (dueEdit = null)}>
    <Calendar value={dueEdit.date} label="Due date" onPick={(date) => setDueDate(date)} />
    <div class="due-actions">
      <button type="button" onclick={() => setDueDate(now)}>Today</button>
      <button type="button" onclick={() => setDueDate(addDays(now, 1))}>Tomorrow</button>
      <button type="button" class="danger" onclick={() => setDueDate(null)}><CalendarX size={15} />Remove</button>
    </div>
  </Popover>
{/if}

{#if menuBlockPos !== null}
  <button class="menu-backdrop" tabindex="-1" aria-label="Close block menu" onclick={closeBlockMenu}></button>
  <!-- svelte-ignore a11y_interactive_supports_focus -->
  <div class="menu block-menu" role="menu" aria-label="Block options" use:layer={closeBlockMenu} bind:this={blockMenu} onkeydown={onMenuKeydown}>
    <button type="button" role="menuitem" onclick={() => blockAction('up')}
      ><ArrowUp size={15} />Move up<kbd>Alt+Shift+↑</kbd></button
    >
    <button type="button" role="menuitem" onclick={() => blockAction('down')}
      ><ArrowDown size={15} />Move down<kbd>Alt+Shift+↓</kbd></button
    >
    <button type="button" role="menuitem" onclick={() => blockAction('duplicate')}
      ><CopyPlus size={15} />Duplicate<kbd>Ctrl+Shift+D</kbd></button
    >
    <button type="button" role="menuitem" class="danger" onclick={() => blockAction('delete')}
      ><Trash size={15} />Delete</button
    >
  </div>
{/if}

{#if notice}
  <p class="editor-notice" role="status">{notice}</p>
{/if}
