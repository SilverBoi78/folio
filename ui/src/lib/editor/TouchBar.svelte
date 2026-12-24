<script lang="ts">
  import {
    ArrowDown,
    ArrowUp,
    Bold,
    Code,
    CopyPlus,
    Ellipsis,
    ExternalLink,
    Hash,
    Image as ImageIcon,
    IndentDecrease,
    IndentIncrease,
    Italic,
    KeyboardOff,
    Link,
    List,
    ListChecks,
    Plus,
    Redo2,
    Strikethrough,
    Trash,
    Type,
    Underline,
    Undo2,
  } from '@lucide/svelte';
  import type { Editor } from '@tiptap/core';
  import type { Component } from 'svelte';
  import { blockAtSelection, deleteBlock, duplicateBlock, moveBlock } from './blockActions';
  import type { SlashIcon, SlashItem } from './slash';
  import { applyStyle, insertable, insertBlock, listItemName, shortUrl, styles, underCaret } from './touchBlocks';

  interface Props {
    editor: Editor;
    tick: number;
    items: () => SlashItem[];
    icons: Record<SlashIcon, Component>;
    onLink: () => void;
    onImage: () => void;
    onOpenLink: (href: string) => void;
    onOpenTag: (tag: string) => void;
  }

  type Panel = 'insert' | 'style' | 'block';
  type Action = { label: string; icon: Component; on?: boolean; off?: boolean; panel?: Panel; run: () => void };

  let { editor, tick, items, icons, onLink, onImage, onOpenLink, onOpenTag }: Props = $props();
  let panel = $state<Panel | null>(null);
  let row = $state<HTMLElement>();

  const live = <T,>(read: () => T): T => {
    void tick;
    return read();
  };
  const run = () => editor.chain().focus();

  let selecting = $derived(live(() => !editor.state.selection.empty && editor.state.selection.$from.parent.isTextblock));
  let list = $derived(live(() => listItemName(editor)));
  let inTable = $derived(live(() => editor.isActive('table')));
  let under = $derived(live(() => underCaret(editor)));

  let format = $derived<Action[]>(
    live(() => [
      { label: 'Bold', icon: Bold, on: editor.isActive('bold'), run: () => run().toggleBold().run() },
      { label: 'Italic', icon: Italic, on: editor.isActive('italic'), run: () => run().toggleItalic().run() },
      { label: 'Underline', icon: Underline, on: editor.isActive('underline'), run: () => run().toggleUnderline().run() },
      { label: 'Strikethrough', icon: Strikethrough, on: editor.isActive('strike'), run: () => run().toggleStrike().run() },
      { label: 'Inline code', icon: Code, on: editor.isActive('code'), run: () => run().toggleCode().run() },
      { label: 'Link', icon: Link, on: editor.isActive('link'), run: onLink },
    ]),
  );

  let actions = $derived.by<Action[]>(() =>
    live(() => {
      const style: Action = { label: 'Text style', icon: Type, panel: 'style', run: () => toggle('style') };
      const more: Action = { label: 'Move, duplicate or delete', icon: Ellipsis, panel: 'block', run: () => toggle('block') };
      const past: Action[] = [
        { label: 'Undo', icon: Undo2, off: !editor.can().undo(), run: () => run().undo().run() },
        { label: 'Redo', icon: Redo2, off: !editor.can().redo(), run: () => run().redo().run() },
      ];
      if (selecting) return [...format, style, ...past];
      const steps: Action[] = list
        ? [
            { label: 'Indent', icon: IndentIncrease, off: !editor.can().sinkListItem(list), run: () => run().sinkListItem(list!).run() },
            { label: 'Outdent', icon: IndentDecrease, run: () => run().liftListItem(list!).run() },
          ]
        : [];
      const [bold, italic, , , , link] = format;
      return [
        { label: 'Add a block', icon: Plus, panel: 'insert', run: () => toggle('insert') },
        { label: 'Checklist', icon: ListChecks, on: editor.isActive('taskList'), run: () => run().toggleTaskList().run() },
        ...steps,
        style,
        { label: 'Bulleted list', icon: List, on: editor.isActive('bulletList'), run: () => run().toggleBulletList().run() },
        bold,
        italic,
        link,
        { label: 'Image', icon: ImageIcon, run: onImage },
        ...past,
        more,
      ];
    }),
  );

  $effect(() => {
    void selecting;
    row?.scrollTo?.({ left: 0 });
    panel = null;
  });

  export function closePanel() {
    panel = null;
  }

  function toggle(next: Panel) {
    panel = panel === next ? null : next;
  }

  function pick(item: SlashItem) {
    if (panel === 'insert') insertBlock(editor, item);
    else applyStyle(editor, item);
    panel = null;
  }

  function block(change: (editor: Editor, block: ReturnType<typeof blockAtSelection>) => boolean, stay = false) {
    change(editor, blockAtSelection(editor.state));
    if (!stay) panel = null;
    editor.view.focus();
  }
</script>

{#if panel === 'insert' || panel === 'style'}
  <div class="grid" role="group" aria-label={panel === 'insert' ? 'Add a block' : 'Text style'}>
    {#each panel === 'insert' ? insertable(items(), editor) : styles(items()) as item (item.id)}
      {@const Icon = icons[item.icon]}
      <button type="button" onclick={() => pick(item)}><Icon size={18} /><span>{item.title}</span></button>
    {/each}
  </div>
{:else if panel === 'block'}
  <div class="grid" role="group" aria-label="This block">
    <button type="button" onclick={() => block((e, b) => moveBlock(e, b, -1), true)}><ArrowUp size={18} /><span>Move up</span></button>
    <button type="button" onclick={() => block((e, b) => moveBlock(e, b, 1), true)}><ArrowDown size={18} /><span>Move down</span></button>
    <button type="button" onclick={() => block(duplicateBlock)}><CopyPlus size={18} /><span>Duplicate</span></button>
    <button type="button" class="danger" onclick={() => block(deleteBlock)}><Trash size={18} /><span>Delete</span></button>
  </div>
{/if}

{#if under && !panel}
  <div class="line">
    {#if under.kind === 'link'}
      {@const href = under.target}
      <button type="button" class="wide" onclick={() => onOpenLink(href)}><ExternalLink size={16} /><span>Open {shortUrl(href)}</span></button>
      <button type="button" class="wide edit" onclick={onLink}>Edit</button>
    {:else}
      {@const tag = under.target}
      <button type="button" class="wide" onclick={() => onOpenTag(tag)}><Hash size={16} /><span>Pages tagged {tag}</span></button>
    {/if}
  </div>
{/if}

{#if inTable && !panel && !selecting}
  <div class="line" role="toolbar" aria-label="Table">
    <button type="button" class="wide" aria-label="Add a row below" onclick={() => run().addRowAfter().run()}>+ Row</button>
    <button type="button" class="wide" aria-label="Add a column to the right" onclick={() => run().addColumnAfter().run()}>+ Column</button>
    <button type="button" class="wide" aria-label="Delete this row" onclick={() => run().deleteRow().run()}>− Row</button>
    <button type="button" class="wide" aria-label="Delete this column" onclick={() => run().deleteColumn().run()}>− Column</button>
    <button type="button" class="wide" aria-label="Delete table" onclick={() => run().deleteTable().run()}><Trash size={16} /></button>
  </div>
{/if}

<div class="bar" role="toolbar" aria-label="Writing">
  <div class="scroll" bind:this={row}>
    {#each actions as action (action.label)}
      <button
        type="button"
        aria-label={action.label}
        aria-pressed={action.on}
        aria-expanded={action.panel ? panel === action.panel : undefined}
        disabled={action.off}
        onclick={action.run}><action.icon size={20} /></button
      >
    {/each}
  </div>
  <button type="button" class="hide" aria-label="Hide the keyboard" onclick={() => editor.commands.blur()}><KeyboardOff size={20} /></button>
</div>

<style>
  .bar,
  .line {
    display: flex;
    align-items: center;
    border-top: 1px solid var(--line);
    background: var(--raised);
  }

  .scroll {
    display: flex;
    flex: 1;
    min-width: 0;
    padding: 2px 4px;
    overflow-x: auto;
    overscroll-behavior: contain;
    scrollbar-width: none;
  }

  button {
    display: grid;
    flex: none;
    place-items: center;
    width: 44px;
    height: 44px;
    padding: 0;
    border: 0;
    border-radius: var(--radius);
    background: none;
    color: var(--fg);
  }

  button:active {
    background: var(--hover);
  }

  button:disabled {
    color: var(--faint);
    opacity: 0.55;
  }

  button[aria-pressed='true'],
  button[aria-expanded='true'] {
    background: var(--accent-soft);
    color: var(--accent);
  }

  .hide {
    width: 50px;
    border-left: 1px solid var(--line);
    border-radius: 0;
    color: var(--muted);
  }

  .line {
    gap: 2px;
    padding: 0 4px;
    overflow-x: auto;
    scrollbar-width: none;
  }

  .wide {
    display: flex;
    gap: 8px;
    align-items: center;
    width: auto;
    min-width: 0;
    padding: 0 12px;
    font-size: var(--text-ui);
    font-weight: 560;
    white-space: nowrap;
  }

  .wide:first-child:has(span) {
    flex: 0 1 auto;
    color: var(--accent);
  }

  .wide span {
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .edit {
    margin-left: auto;
    color: var(--muted);
  }

  .grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(150px, 1fr));
    gap: 0 4px;
    max-height: min(224px, 42vh);
    padding: 6px;
    overflow-y: auto;
    overscroll-behavior: contain;
    border-top: 1px solid var(--line);
    background: var(--raised);
  }

  .grid button {
    display: flex;
    align-items: center;
    gap: 12px;
    width: auto;
    padding: 0 10px;
    font-size: var(--text-ui);
    text-align: left;
  }

  .grid :global(svg) {
    flex: none;
    color: var(--accent);
  }

  .grid span {
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
  }

  .danger {
    color: var(--tag-rose-fg);
  }

  .danger :global(svg) {
    color: inherit;
  }
</style>
