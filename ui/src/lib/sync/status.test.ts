import { describe, expect, it } from 'vitest';
import { describeSync, roleLabel } from './status';

describe('sync status lines', () => {
  it('reads like a person wrote it', () => {
    expect(describeSync({ state: 'synced', message: null, retryInMs: null })).toMatchObject({ label: 'Synced', tone: 'ok' });
    expect(describeSync(null)).toMatchObject({ label: 'Connecting…', tone: 'busy' });
    const offline = describeSync({ state: 'offline', message: 'Couldn’t reach the server.', retryInMs: 4000 });
    expect(offline.tone).toBe('off');
    expect(offline.detail).toContain('saved on this device');
    expect(offline.detail).toContain('in 4s');
    expect(describeSync({ state: 'offline', message: null, retryInMs: 120_000 }).detail).toContain('in 2 min');
    expect(describeSync({ state: 'signed-out', message: null, retryInMs: null })).toMatchObject({ label: 'Signed out', tone: 'bad' });
    expect(describeSync({ state: 'error', message: 'No access.', retryInMs: null }).detail).toBe('No access.');
  });

  it('names roles plainly', () => {
    expect(['owner', 'editor', 'viewer'].map((r) => roleLabel(r as 'owner'))).toEqual(['Owner', 'Can edit', 'Can view']);
  });
});
