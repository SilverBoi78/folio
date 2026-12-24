<script lang="ts">
  import { CalendarDays, Database, FileText, LayoutTemplate } from '@lucide/svelte';
  import { isDate } from '../dates';
  import type { PageMeta } from '../workspace/pages';

  interface Props {
    page: Pick<PageMeta, 'icon' | 'kind' | 'title'> | undefined;
    size?: number;
  }

  let { page, size = 15 }: Props = $props();
</script>

<span class="page-glyph" aria-hidden="true" style:font-size="{size}px"
  >{#if page?.icon}{page.icon}{:else if page?.kind === 'database'}<Database {size} />{:else if page?.kind === 'template'}<LayoutTemplate
      {size}
    />{:else if page && isDate(page.title.trim())}<CalendarDays {size} />{:else}<FileText {size} />{/if}</span
>

<style>
  .page-glyph {
    display: inline-grid;
    flex: none;
    place-items: center;
    width: 18px;
    color: var(--muted);
    font-family: 'Noto Color Emoji', 'Segoe UI Emoji', 'Apple Color Emoji', sans-serif;
    line-height: 1;
  }
</style>
