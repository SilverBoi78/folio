<script lang="ts">
  import { computePosition, flip, offset, shift } from '@floating-ui/dom';
  import {
    ArrowDown,
    ArrowUp,
    Bold,
    Code,
    CopyPlus,
    ExternalLink,
    Heading1,
    Heading2,
    Heading3,
    Image as ImageIcon,
    Italic,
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
  } from '@lucide/svelte';
  import { Editor } from '@tiptap/core';
  import type { Node as PMNode } from '@tiptap/pm/model';
  import { Selection } from '@tiptap/pm/state';
  import type { SuggestionProps } from '@tiptap/suggestion';
  import { onDestroy, onMount, type Component } from 'svelte';
  import type { Backend } from '../backend';
  import { blockAt, deleteBlock, duplicateBlock, insertParagraphAfter, moveBlock } from './blockActions';
  import { editorExtensions } from './extensions';
  import { IMAGE_TYPES } from './image';
  import { slashItems, type SlashIcon, type SlashItem } from './slash';
  import type * as Y from 'yjs';
  import './editor.css';

  interface Props {
    doc: Y.Doc;
    backend: Backend;
    editable: boolean;
    /** Called when the cursor leaves the top of the document with ArrowUp. */
    onExitTop?: () => void;
  }

  let { doc, backend, editable, onExitTop }: Props = $props();

  let host: HTMLDivElement;
  let formatMenu: HTMLDivElement;
  let tableMenu: HTMLDivElement;
  let slashMenu = $state<HTMLDivElement>();
  let blockMenu = $state<HTMLDivElement>();
  let fileInput: HTMLInputElement;
  let editor = $state.raw<Editor | null>(null);

  /** Bumped on every editor transaction so toolbar states re-render. */
  let tick = $state(0);
  let notice = $state<string | null>(null);
  let noticeTimer: ReturnType<typeof setTimeout> | undefined;

  // ---- slash menu ----
  let slash = $state<{ items: SlashItem[]; index: number; rect: DOMRect | null; run: (item: SlashItem) => void } | null>(
    null,
  );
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
  };

  // ---- drag handle & block menu ----
  let handleBlock: { node: PMNode; pos: number } | null = null;
  let menuBlockPos = $state<number | null>(null);
  let handleEl: HTMLDivElement;

  // ---- link editing ----
  let linkEditing = $state(false);
  let linkValue = $state('');

  const items = slashItems({ pickImage: () => fileInput.click() });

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
    for (const file of files) {
      if (!IMAGE_TYPES.includes(file.type)) {
        showNotice(`${file.name} isn't a supported image. Use PNG, JPEG, GIF, WebP or AVIF.`);
        continue;
      }
      try {
        const info = await backend.putAttachment(new Uint8Array(await file.arrayBuffer()));
        const at = pos === undefined ? undefined : Math.min(pos, ed.state.doc.content.size);
        ed.chain().focus().insertImage({ attachment: info.id, alt: file.name.replace(/\.[^.]+$/, '') }, at).run();
      } catch (e) {
        showNotice(`Couldn't add ${file.name}: ${e instanceof Error ? e.message : String(e)}`);
      }
    }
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
      // Keep the editor's selection; the grip itself still starts drags.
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

  function slashKeyDown(event: KeyboardEvent): boolean {
    if (!slash) return false;
    const count = slash.items.length;
    if (event.key === 'ArrowDown' || (event.key === 'Tab' && !event.shiftKey)) {
      if (count) slash.index = (slash.index + 1) % count;
      return true;
    }
    if (event.key === 'ArrowUp' || (event.key === 'Tab' && event.shiftKey)) {
      if (count) slash.index = (slash.index - 1 + count) % count;
      return true;
    }
    if (event.key === 'Enter') {
      const item = slash.items[slash.index];
      if (!item) return false;
      slash.run(item);
      return true;
    }
    if (event.key === 'Escape') {
      slash = null;
      return true;
    }
    return false;
  }

  function slashState(props: SuggestionProps<SlashItem>, index = 0) {
    return { items: props.items, index, rect: props.clientRect?.() ?? null, run: (item: SlashItem) => props.command(item) };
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
            onStart: (props) => (slash = slashState(props)),
            onUpdate: (props) => (slash = slashState(props)),
            onKeyDown: ({ event }) => slashKeyDown(event),
            onExit: () => (slash = null),
          }),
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
          backend.openExternal(link.attrs.href).catch(() => showNotice("Couldn't open that link."));
          return true;
        },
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
      onTransaction: () => tick++,
    });
    editor = ed;
  });

  onDestroy(() => {
    clearTimeout(noticeTimer);
    editor?.destroy();
  });

  $effect(() => {
    editor?.setEditable(editable);
  });

  // Position the slash menu under the `/`, flipping above near the bottom of the window.
  $effect(() => {
    if (!slash?.rect || !slashMenu) return;
    const rect = slash.rect;
    const el = slashMenu;
    computePosition({ getBoundingClientRect: () => rect }, el, {
      strategy: 'fixed',
      placement: 'bottom-start',
      middleware: [offset(6), flip({ padding: 8 }), shift({ padding: 8 })],
    }).then(({ x, y }) => Object.assign(el.style, { left: `${x}px`, top: `${y}px` }));
  });

  $effect(() => {
    if (!slash || !slashMenu) return;
    slashMenu.querySelector(`[data-index="${slash.index}"]`)?.scrollIntoView({ block: 'nearest' });
  });

  $effect(() => {
    if (menuBlockPos === null || !blockMenu) return;
    const el = blockMenu;
    computePosition(handleEl, el, {
      strategy: 'fixed',
      placement: 'bottom-start',
      middleware: [offset(4), flip({ padding: 8 }), shift({ padding: 8 })],
    }).then(({ x, y }) => Object.assign(el.style, { left: `${x}px`, top: `${y}px` }));
    el.querySelector<HTMLElement>('button')?.focus();
  });

  /** Moves the cursor to the start of the document. */
  export function focusStart() {
    editor?.chain().focus('start').run();
  }

  function startLinkEdit() {
    linkValue = editor?.getAttributes('link').href ?? '';
    linkEditing = true;
  }

  function applyLink(e: SubmitEvent) {
    e.preventDefault();
    if (!editor) return;
    const href = linkValue.trim();
    const chain = editor.chain().focus().extendMarkRange('link');
    if (href) chain.setLink({ href: /^[a-z][a-z0-9+.-]*:/i.test(href) ? href : `https://${href}` }).run();
    else chain.unsetLink().run();
    linkEditing = false;
  }

  function onLinkKeydown(e: KeyboardEvent) {
    if (e.key === 'Escape') {
      e.preventDefault();
      linkEditing = false;
      editor?.commands.focus();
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

  async function onFilePicked() {
    const files = [...(fileInput.files ?? [])];
    fileInput.value = '';
    if (editor && files.length) await insertImages(editor, files);
  }
</script>

<div class="editor-host" bind:this={host}></div>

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

<!-- Floating format toolbar. The bubble-menu plugin moves and shows this element. -->
<div class="floating-parking">
  <div class="toolbar" bind:this={formatMenu} role="toolbar" aria-label="Text formatting">
    {#if linkEditing}
      <form class="link-form" onsubmit={applyLink}>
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
            onclick={() => linkValue && backend.openExternal(linkValue)}><ExternalLink size={15} /></button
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
      </form>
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
        {#if item.hint}<kbd>{item.hint}</kbd>{/if}
      </button>
    {:else}
      <p class="menu-empty">No matching blocks</p>
    {/each}
  </div>
{/if}

{#if menuBlockPos !== null}
  <button class="menu-backdrop" tabindex="-1" aria-label="Close block menu" onclick={closeBlockMenu}></button>
  <!-- svelte-ignore a11y_interactive_supports_focus -->
  <div class="menu block-menu" role="menu" aria-label="Block options" bind:this={blockMenu} onkeydown={onMenuKeydown}>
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
