<script lang="ts">
  import { ArrowLeftRight, Check, Cloud, HardDrive, Link2, Plus, ScanQrCode, Server } from '@lucide/svelte';
  import type { WorkspaceInfo } from '../backend';
  import Popover from '../database/Popover.svelte';
  import { hostOf } from '../sync/address';
  import { describeSync, roleLabel } from '../sync/status';
  import { getAppUi } from '../ui.svelte';

  interface Props {
    anchor: HTMLElement;
    onClose: () => void;
  }

  let { anchor, onClose }: Props = $props();
  const ui = getAppUi();

  let local = $derived(ui.workspaces.filter((w) => w.kind === 'local'));
  let servers = $derived.by(() => {
    const groups = new Map<string, { label: string; items: WorkspaceInfo[] }>();
    for (const w of ui.workspaces.filter((w) => w.kind === 'shared')) {
      const key = w.accountId ?? '';
      const label = `${hostOf(w.server)}${w.user ? ` · ${w.user.username}` : ''}`;
      const group = groups.get(key) ?? { label, items: [] };
      group.items.push(w);
      groups.set(key, group);
    }
    for (const g of groups.values()) g.items.sort((a, b) => a.name.localeCompare(b.name));
    return [...groups.values()];
  });

  function pick(id: string) {
    onClose();
    void ui.switchTo(id);
  }

  function scan() {
    onClose();
    ui.dialog = { kind: 'invite', scan: true };
  }

  function dialog(kind: 'sign-in' | 'invite' | 'new-workspace' | 'transfer') {
    onClose();
    ui.dialog = { kind };
  }
</script>

<Popover {anchor} label="Workspaces" width="min(300px, calc(100vw - 16px))" {onClose}>
  {#if local.length}<p class="group">On this device</p>{/if}
  {#each local as w (w.id)}
    <button type="button" aria-current={w.id === ui.workspace.info.id ? 'true' : undefined} onclick={() => pick(w.id)}>
      <HardDrive size={16} />
      <span class="text"><span class="name">{w.name}</span><small>Private · stays here</small></span>
      {#if w.id === ui.workspace.info.id}<Check size={15} />{/if}
    </button>
  {/each}
  {#each servers as group (group.label)}
    <p class="group">{group.label}</p>
    {#each group.items as w (w.id)}
      {@const line = describeSync(w.id === ui.workspace.info.id ? ui.workspace.syncStatus : w.status)}
      <button type="button" aria-current={w.id === ui.workspace.info.id ? 'true' : undefined} onclick={() => pick(w.id)}>
        <Cloud size={16} />
        <span class="text">
          <span class="name">{w.name}</span>
          <small><span class="dot {line.tone}" aria-hidden="true"></span>{line.label} · {roleLabel(w.role)}</small>
        </span>
        {#if w.id === ui.workspace.info.id}<Check size={15} />{/if}
      </button>
    {/each}
  {/each}
  <div class="actions">
    <button type="button" onclick={() => dialog('new-workspace')}><Plus size={16} />New shared workspace</button>
    {#if ui.can.scan}
      <button type="button" onclick={scan}><ScanQrCode size={16} />Scan a code</button>
    {/if}
    <button type="button" onclick={() => dialog('invite')}><Link2 size={16} />Use a link</button>
    {#if ui.can.manyServers}
      <button type="button" onclick={() => dialog('sign-in')}><Server size={16} />Add a server</button>
    {/if}
    <button type="button" onclick={() => dialog('transfer')}><ArrowLeftRight size={16} />Copy or move pages</button>
  </div>
</Popover>

<style>
  .group {
    margin: 0;
    padding: 8px 8px 2px;
    overflow: hidden;
    color: var(--muted);
    font-size: var(--text-sm);
    font-weight: 600;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .text {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-width: 0;
    line-height: 1.25;
  }

  .name {
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
  }

  small {
    display: flex;
    align-items: center;
    gap: 5px;
    color: var(--muted);
    font-size: var(--text-sm);
  }

  [aria-current='true'] .name {
    font-weight: 600;
  }

  .actions {
    display: flex;
    flex-direction: column;
    gap: 1px;
    margin-top: 4px;
    padding-top: 4px;
    border-top: 1px solid var(--line);
  }

  .dot {
    display: inline-block;
    width: 7px;
    height: 7px;
    border-radius: 50%;
    background: var(--faint);
  }

  .dot.ok {
    background: var(--tag-green-fg);
  }

  .dot.busy {
    background: var(--accent);
  }

  .dot.bad {
    background: var(--tag-rose-fg);
  }
</style>
