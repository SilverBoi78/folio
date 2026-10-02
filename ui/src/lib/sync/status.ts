import type { Role, SyncStatus } from '../backend';

export type Tone = 'ok' | 'busy' | 'off' | 'bad';

export interface StatusLine {
  label: string;
  detail: string;
  tone: Tone;
}

export function describeSync(status: SyncStatus | null): StatusLine {
  switch (status?.state) {
    case 'synced':
      return { label: 'Synced', detail: 'Everything is saved on this device and on the server.', tone: 'ok' };
    case 'syncing':
      return { label: 'Syncing…', detail: 'Sending and receiving changes.', tone: 'busy' };
    case 'offline': {
      const retry = status.retryInMs ? ` Trying again ${retryIn(status.retryInMs)}.` : '';
      return {
        label: 'Offline',
        detail: `Changes are saved on this device and sync when the server is back.${retry}${status.message ? ` (${status.message})` : ''}`,
        tone: 'off',
      };
    }
    case 'signed-out':
      return { label: 'Signed out', detail: status.message ?? 'Sign in again to keep syncing.', tone: 'bad' };
    case 'error':
      return { label: "Can't sync", detail: status.message ?? 'Something went wrong while syncing.', tone: 'bad' };
    default:
      return { label: 'Connecting…', detail: 'Reaching the server.', tone: 'busy' };
  }
}

export function roleLabel(role: Role): string {
  return role === 'owner' ? 'Owner' : role === 'editor' ? 'Can edit' : 'Can view';
}

function retryIn(ms: number): string {
  const s = Math.max(1, Math.round(ms / 1000));
  return s < 60 ? `in ${s}s` : `in ${Math.round(s / 60)} min`;
}
