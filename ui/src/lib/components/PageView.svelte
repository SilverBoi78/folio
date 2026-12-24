<script lang="ts">
  import { LayoutTemplate, RotateCcw, SmilePlus, Trash, Undo2 } from '@lucide/svelte';
  import { onMount, tick } from 'svelte';
  import type { Backend } from '../backend';
  import DatabaseView from '../database/DatabaseView.svelte';
  import RowProperties from '../database/RowProperties.svelte';
  import Editor from '../editor/Editor.svelte';
  import type { Heading } from '../editor/outline';
  import type { LinkItem, PageDirectory } from '../editor/pageLink';
  import { message } from '../errors';
  import { rankPages } from '../search/pageSearch';
  import { Presence } from '../sync/presence.svelte';
  import { SyncedDoc, type SaveState } from '../sync/SyncedDoc';
  import { getAppUi } from '../ui.svelte';
  import { dailyNoteDate } from '../workspace/journal';
  import { databaseOf, insideTemplate } from '../workspace/pages';
  import { displayTitle } from '../workspace/workspace.svelte';
  import Backlinks from './Backlinks.svelte';
  import DayBar from './DayBar.svelte';
  import Outline from './Outline.svelte';

  interface Props {
    pageId: string;
    backend: Backend;
    onSaveState: (state: SaveState) => void;
    onDoc: (doc: SyncedDoc | null) => void;
  }

  let { pageId, backend, onSaveState, onDoc }: Props = $props();
  const ui = getAppUi();

  let synced = $state.raw<SyncedDoc | null>(null);
  let presence = $state.raw<Presence | null>(null);
  let loadError = $state<string | null>(null);
  let titleEl = $state<HTMLTextAreaElement>();
  let titleMirror = $state('');
  let iconButton = $state<HTMLButtonElement>();
  let editor = $state<ReturnType<typeof Editor>>();
  let editorFocusPending = $state(false);
  let typedAhead = '';
  let headings = $state.raw<Heading[]>([]);
  let scrollEl = $state<HTMLElement>();
  let headEl = $state<HTMLElement>();
  // svelte-ignore state_referenced_locally
  const returnTo = ui.returning ? ui.scrollTops.get(pageId) : undefined;

  const LINK_ROWS = 8;
  const ws = ui.workspace;

  const pages: PageDirectory = {
    lookup: (id) => {
      const p = ws.byId.get(id);
      return p
        ? { title: p.title, icon: p.icon, missing: false, trashed: ws.isTrashed(id) }
        : { title: '', icon: '', missing: true, trashed: false };
    },
    findByTitle: (title) => ws.findByTitle(title),
    subscribe: (listener) => ws.onChange(listener),
    open: (id, newTab) => ui.open(id, { newTab }),
  };

  function linkItems(query: string): LinkItem[] {
    const live = ws.pages.filter((p) => p.id !== pageId && !ws.isTrashed(p.id));
    const items: LinkItem[] = rankPages(live, query, ui.recent, LINK_ROWS, displayTitle).map(({ page, indices }) => ({
      kind: 'page',
      id: page.id,
      title: displayTitle(page),
      icon: page.icon,
      path: ws.path(page.id),
      indices,
    }));
    const title = query.trim();
    if (title && !ws.findByTitle(title)) items.push({ kind: 'create', title });
    return items;
  }

  let page = $derived(ui.workspace.byId.get(pageId));
  let isDatabase = $derived(page?.kind === 'database');
  let database = $derived(databaseOf(ui.workspace.byId, pageId));
  let isTemplate = $derived(page?.kind === 'template');
  let dailyDate = $derived(dailyNoteDate(ui.workspace.byId, ui.workspace.journalId, pageId));
  let isJournal = $derived(ui.workspace.journalId === pageId);
  let trashed = $derived(ui.workspace.isTrashed(pageId));
  let trashedHere = $derived(page?.trashedAt != null);
  let locked = $derived(trashed || !ws.canEdit);

  onMount(() => {
    let cancelled = false;
    let unsubscribe = () => {};
    const showPresence = async (doc: SyncedDoc) => {
      if (!ws.me) return;
      try {
        const opened = await Presence.open(backend, pageId, doc.doc, ws.me, ws.syncStatus);
        if (cancelled) opened.close();
        else presence = opened;
      } catch (e) {
        console.warn('Folio: presence is unavailable', e);
      }
    };
    SyncedDoc.open(backend, pageId)
      .then((doc) => {
        if (cancelled) {
          void doc.close();
          return;
        }
        synced = doc;
        onDoc(doc);
        unsubscribe = doc.onSaveState((s) => onSaveState(s));
        void showPresence(doc);
      })
      .catch((e) => (loadError = message(e)));
    return () => {
      cancelled = true;
      ui.titleHidden = false;
      unsubscribe();
      onDoc(null);
      onSaveState('saved');
      presence?.close();
      void synced?.close();
    };
  });

  $effect(() => {
    presence?.onStatus(ws.syncStatus);
  });

  $effect(() => {
    if (!headEl || !scrollEl) return;
    const seen = new IntersectionObserver(([entry]) => (ui.titleHidden = !entry.isIntersecting), { root: scrollEl });
    seen.observe(headEl);
    return () => seen.disconnect();
  });

  $effect(() => {
    if (!editor || !returnTo) return;
    tick().then(() => scrollEl?.scrollTo({ top: returnTo }));
  });

  $effect(() => {
    const title = page?.title ?? '';
    if (titleEl && titleEl.value !== title && document.activeElement !== titleEl) {
      titleEl.value = title;
      titleMirror = title;
    }
  });

  $effect(() => {
    if (ui.focusTitleFor === pageId && titleEl) {
      ui.focusTitleFor = null;
      tick().then(() => titleEl?.focus());
    }
  });

  $effect(() => {
    if (!editor) return;
    if (ui.focusBodyFor === pageId) {
      ui.focusBodyFor = null;
      const ed = editor;
      tick().then(() => ed.focusEnd());
    }
    const reveal = ui.revealTask;
    if (reveal?.pageId === pageId) {
      ui.revealTask = null;
      const ed = editor;
      tick().then(() => ed.revealTask(reveal.position));
    }
  });

  function usableTemplates() {
    return ws.templates
      .filter((t) => t.id !== pageId && !ws.ancestors(pageId).some((a) => a.id === t.id))
      .map((t) => ({ id: t.id, title: displayTitle(t) }));
  }

  async function insertTemplate(id: string) {
    try {
      const content = await ws.templateContent(id, pageId);
      if (ws.pages.some((p) => p.parentId === pageId)) ui.expand(pageId);
      return content;
    } catch (e) {
      ui.notify(`Couldn't use that template: ${message(e)}`);
      return null;
    }
  }

  $effect(() => {
    if (editorFocusPending && editor) {
      editorFocusPending = false;
      editor.focusStart(typedAhead);
      typedAhead = '';
    }
  });

  function onTitleInput() {
    if (!titleEl) return;
    if (titleEl.value.includes('\n')) titleEl.value = titleEl.value.replace(/\s*\n\s*/g, ' ');
    ui.workspace.rename(pageId, titleEl.value);
    titleMirror = titleEl.value;
  }

  function onTitleKeydown(e: KeyboardEvent) {
    if (!titleEl) return;
    if (editorFocusPending) {
      if (e.key.length === 1 && !e.ctrlKey && !e.metaKey && !e.altKey) {
        e.preventDefault();
        typedAhead += e.key;
      }
      return;
    }
    const atEnd = titleEl.selectionStart === titleEl.value.length;
    if (e.key === 'Enter' || (e.key === 'ArrowDown' && atEnd)) {
      e.preventDefault();
      if (editor) editor.focusStart();
      else if (!isDatabase) editorFocusPending = true;
    }
  }
</script>

<div
  class="scroll"
  class:fill={isDatabase}
  bind:this={scrollEl}
  onscroll={(e) => ui.scrollTops.set(pageId, e.currentTarget.scrollTop)}
>
  {#if trashed}
    <div class="banner" role="status">
      {#if trashedHere}
        <span>This page is in the trash.</span>
        {#if ws.canEdit}
          <button onclick={() => ui.run('restore', pageId)}><RotateCcw size={14} />Restore</button>
          <button class="danger" onclick={() => ui.run('delete-forever', pageId)}><Trash size={14} />Delete forever</button>
        {/if}
      {:else}
        <span>This page is in the trash with the page it's inside.</span>
      {/if}
    </div>
  {:else if isTemplate}
    <div class="banner template" role="note">
      <span
        ><LayoutTemplate size={15} />This page is a template. <code>{'{{date}}'}</code>, <code>{'{{time}}'}</code> and
        <code>{'{{title}}'}</code> are filled in when you use it.</span
      >
      {#if ws.canEdit}
        <button onclick={() => ui.run('use-template', pageId)}>New page from this template</button>
        <button onclick={() => ui.run('unmake-template', pageId)}><Undo2 size={14} />Stop using as template</button>
      {/if}
    </div>
  {:else if !isTemplate && insideTemplate(ws.byId, pageId)}
    <div class="banner template" role="note">
      <span><LayoutTemplate size={15} />This page is part of a template. It's copied along with it.</span>
    </div>
  {/if}

  <article class="page" class:database={isDatabase}>
    {#if (dailyDate || isJournal) && !trashed}
      <DayBar date={dailyDate} />
    {/if}
    <div class="head" bind:this={headEl}>
      {#if page?.icon}
        <button
          class="page-icon"
          aria-label="Change icon"
          title="Change icon"
          disabled={locked}
          bind:this={iconButton}
          onclick={() => iconButton && (ui.iconPicker = { pageId, anchor: iconButton })}>{page.icon}</button
        >
      {:else if !locked}
        <button
          class="add-icon"
          bind:this={iconButton}
          onclick={() => iconButton && (ui.iconPicker = { pageId, anchor: iconButton })}
          ><SmilePlus size={15} />Add icon</button
        >
      {/if}
      <h1 class="title-wrap" data-value="{titleMirror} " aria-label={titleMirror.trim() || 'Untitled'}>
        <textarea
          class="title"
          rows="1"
          enterkeyhint="next"
          autocapitalize="sentences"
          placeholder="Untitled"
          aria-label="Page title"
          readonly={locked}
          bind:this={titleEl}
          oninput={onTitleInput}
          onkeydown={onTitleKeydown}
          onblur={() => {
            editorFocusPending = false;
            typedAhead = '';
          }}
        ></textarea>
      </h1>
    </div>

    {#if loadError}
      <p class="error" role="alert">This page couldn't be opened: {loadError}</p>
    {:else if synced && isDatabase}
      <DatabaseView databaseId={pageId} readonly={locked} {synced} />
    {:else if synced}
      {#if database}
        <RowProperties databaseId={database} {pageId} {synced} readonly={locked} />
      {/if}
      <Editor
        bind:this={editor}
        doc={synced.doc}
        {backend}
        {pages}
        {linkItems}
        createPage={(title) => ui.createTitled(title, pageId)}
        createDatabase={() => ui.newDatabase(pageId, false)}
        templates={usableTemplates}
        {insertTemplate}
        isTemplate={isTemplate || insideTemplate(ws.byId, pageId)}
        onOpenTag={(tag) => ui.filterByTag(tag)}
        editable={!locked}
        dock={ui.dock}
        {presence}
        onExitTop={() => titleEl?.focus()}
        onOutline={(found) => (headings = found)}
      />
      <Backlinks {pageId} />
    {/if}
  </article>
</div>

{#if headings.length > 1 && scrollEl && editor}
  {@const ed = editor}
  <Outline {headings} scroller={scrollEl} elementAt={(pos) => ed.elementAt(pos)} onPick={(pos) => ed.goTo(pos)} />
{/if}

<style>
  .scroll {
    flex: 1;
    min-height: 0;
    overflow: auto;
  }

  .page {
    max-width: var(--page-width);
    margin-inline: auto;
    padding: var(--space-6) var(--space-16) var(--space-16);
  }

  .scroll.fill {
    display: flex;
    flex-direction: column;
    overflow: hidden;
  }

  .page.database {
    display: flex;
    flex: 1;
    flex-direction: column;
    width: 100%;
    min-height: 0;
    max-width: none;
    padding-bottom: 0;
  }

  .head {
    margin-bottom: var(--space-5);
  }

  .page-icon {
    display: block;
    margin: 0 0 10px -6px;
    padding: 2px 6px;
    border: 0;
    border-radius: var(--radius);
    background: none;
    font-family: 'Noto Color Emoji', 'Segoe UI Emoji', 'Apple Color Emoji', sans-serif;
    font-size: 44px;
    line-height: 1.1;
  }

  .page-icon:hover:not(:disabled) {
    background: var(--hover);
  }

  .add-icon {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    min-height: 28px;
    margin: 0 0 6px -8px;
    padding: 0 8px;
    border: 0;
    border-radius: var(--radius-sm);
    background: none;
    color: var(--muted);
    font-size: var(--text-sm);
    opacity: 0;
    transition: opacity var(--dur-fast) var(--ease);
  }

  .head:hover .add-icon,
  .head:focus-within .add-icon,
  .add-icon:focus-visible {
    opacity: 1;
  }

  @media (hover: none) {
    .add-icon {
      opacity: 1;
    }
  }

  :global([data-phone]) .page {
    padding: var(--space-3) var(--space-5) var(--space-12);
  }

  :global([data-touch]) .title {
    min-height: 44px;
  }

  :global([data-phone]) .add-icon {
    min-height: 40px;
    margin-bottom: 0;
  }

  .add-icon:hover {
    background: var(--hover);
    color: var(--muted);
  }

  .title-wrap {
    display: grid;
    margin: 0;
    font: inherit;
  }

  .title-wrap::after {
    content: attr(data-value);
    visibility: hidden;
    white-space: pre-wrap;
  }

  .title-wrap::after,
  .title {
    grid-area: 1 / 1;
    min-width: 0;
    margin: 0;
    padding: 0 0 0.08em;
    overflow-wrap: anywhere;
    font-family: var(--font-title);
    font-size: var(--title-size);
    font-stretch: var(--title-stretch);
    font-weight: var(--title-weight);
    letter-spacing: var(--title-track);
    line-height: 1.14;
  }

  .title {
    overflow: hidden;
    border: 0;
    outline: none;
    resize: none;
    background: none;
  }

  .title::placeholder {
    color: var(--faint);
  }

  .banner {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: center;
    gap: var(--space-2) var(--space-3);
    margin: 0 var(--space-3);
    padding: 6px 14px;
    border-radius: var(--radius);
    background: var(--tag-rose-bg);
    color: var(--tag-rose-fg);
    font-size: var(--text-ui);
  }

  .banner button {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    min-height: 28px;
    padding: 0 10px;
    border: 1px solid currentColor;
    border-radius: var(--radius-sm);
    background: none;
    color: inherit;
  }

  .banner button:hover {
    background: color-mix(in srgb, currentColor 12%, transparent);
  }

  .banner.template {
    background: var(--tag-blue-bg);
    color: var(--tag-blue-fg);
  }

  .banner span {
    display: inline-flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0 6px;
  }

  .banner code {
    font-family: var(--font-mono);
    font-size: 0.92em;
  }

  .error {
    color: var(--tag-rose-fg);
  }

  .page:has(:global(.backlinks)) :global(.prose) {
    min-height: 0;
  }

  @media (max-width: 760px) {
    .page {
      padding: var(--space-8) var(--space-5) var(--space-12) calc(var(--space-5) + 44px);
    }

    .title-wrap::after,
    .title {
      font-size: calc(var(--title-size) * 0.8);
    }
  }
</style>
