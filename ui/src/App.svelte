<script lang="ts">
  import { onMount } from 'svelte';
  import { AppearanceStore } from './lib/appearance.svelte';
  import { createBackend } from './lib/backend';
  import Shell from './lib/components/Shell.svelte';
  import { welcome } from './lib/workspace/starter';
  import { Workspace } from './lib/workspace/workspace.svelte';

  const backend = createBackend();
  const appearance = new AppearanceStore((theme) => {
    backend.setWindowTheme(theme).catch(() => {});
  });

  let workspace = $state.raw<Workspace | null>(null);
  let error = $state<string | null>(null);

  onMount(() => {
    Workspace.open(backend)
      .then(async (ws) => {
        try {
          await welcome(ws);
        } catch (e) {
          console.error('Folio: the welcome pages could not be added', e);
        }
        workspace = ws;
      })
      .catch((e) => (error = e instanceof Error ? e.message : String(e)));
  });
</script>

{#if workspace}
  <Shell {backend} {appearance} {workspace} />
{:else if error}
  <div class="startup" role="alert">
    <h1>Folio couldn't open your notes</h1>
    <p>{error}</p>
    <p class="hint">Your notes are not lost. Restart Folio to try again.</p>
  </div>
{/if}

<style>
  .startup {
    max-width: 520px;
    margin: 18vh auto 0;
    padding: 0 var(--space-6);
  }

  h1 {
    margin: 0 0 var(--space-3);
    font-size: var(--text-lg);
  }

  p {
    color: var(--muted);
  }

  .hint {
    color: var(--faint);
  }
</style>
