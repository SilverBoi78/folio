<script lang="ts">
  import { SHORTCUTS } from '../shortcuts';
  import Keys from './Keys.svelte';
  import Modal from './Modal.svelte';

  interface Props {
    onClose: () => void;
  }

  let { onClose }: Props = $props();
</script>

<Modal title="Keyboard shortcuts" {onClose} size="large">
  <div class="groups">
    {#each SHORTCUTS as group (group.title)}
      <section aria-label={group.title}>
        <h3>{group.title}</h3>
        <dl>
          {#each group.items as item (item.does + item.keys.join())}
            <div class="row">
              <dt>{item.does}</dt>
              <dd>
                {#each item.keys as combo, i (combo)}
                  {#if i > 0}<span class="or">or</span>{/if}
                  <Keys {combo} />
                {/each}
              </dd>
            </div>
          {/each}
        </dl>
      </section>
    {/each}
  </div>
  <p class="hint">Every command is also in the command list: press <Keys combo="Ctrl+Shift+P" /> and type what you want to do.</p>
</Modal>

<style>
  .groups {
    columns: 2 330px;
    column-gap: 44px;
  }

  section {
    margin-bottom: 26px;
    break-inside: avoid;
  }

  h3 {
    margin: 0 0 6px;
    font-size: var(--text-md);
    font-weight: 600;
  }

  dl {
    margin: 0;
  }

  .row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-3);
    min-height: 31px;
    border-top: 1px solid var(--line);
    color: var(--muted);
    font-size: var(--text-ui);
  }

  dt {
    min-width: 0;
    color: var(--fg);
  }

  dd {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: flex-end;
    gap: 5px;
    margin: 0;
    white-space: nowrap;
  }

  .or {
    font-size: var(--text-xs);
  }
</style>
