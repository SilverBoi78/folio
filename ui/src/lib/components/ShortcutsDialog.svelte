<script lang="ts">
  import { keyParts, SHORTCUTS } from '../shortcuts';
  import Modal from './Modal.svelte';

  interface Props {
    onClose: () => void;
  }

  let { onClose }: Props = $props();
</script>

<Modal title="Keyboard shortcuts" {onClose} wide>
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
                  <span class="combo">
                    {#each keyParts(combo) as part, j (j)}{#if j > 0}<span class="plus" aria-hidden="true">+</span>{/if}<kbd
                        >{part.trim() || part}</kbd
                      >{/each}
                  </span>
                {/each}
              </dd>
            </div>
          {/each}
        </dl>
      </section>
    {/each}
  </div>
  <p class="hint">Every command is also in the command list: press <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>P</kbd> and type what you want to do.</p>
</Modal>

<style>
  .groups {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(270px, 1fr));
    gap: var(--space-4) var(--space-6);
  }

  h3 {
    margin: 0 0 var(--space-2);
    color: var(--muted);
    font-size: var(--text-sm);
    font-weight: 600;
    letter-spacing: 0.02em;
  }

  dl {
    margin: 0;
  }

  .row {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: var(--space-3);
    padding: 5px 0;
    border-bottom: 1px solid var(--line);
  }

  dt {
    min-width: 0;
  }

  dd {
    display: flex;
    flex-wrap: wrap;
    justify-content: flex-end;
    gap: 4px;
    margin: 0;
    white-space: nowrap;
  }

  .combo {
    display: inline-flex;
    align-items: baseline;
    gap: 2px;
  }

  .plus,
  .or {
    color: var(--muted);
    font-size: var(--text-xs);
  }

  kbd {
    white-space: pre;
  }
</style>
