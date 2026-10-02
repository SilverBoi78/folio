import { describe, expect, it } from 'vitest';
import { isPinned, shownServer } from './address';

const PIN = '03d66dd08835c1ca3f128cceacd1f31ac94163096b20f445ae84285bc0832d72';

describe('server addresses', () => {
  it('show without the certificate fingerprint', () => {
    expect(shownServer(`https://192.168.1.20:8443#pin=${PIN}`)).toBe('https://192.168.1.20:8443');
    expect(shownServer('https://notes.example.com')).toBe('https://notes.example.com');
  });

  it('know when they carry a fingerprint', () => {
    expect(isPinned(`https://192.168.1.20:8443#pin=${PIN}`)).toBe(true);
    expect(isPinned('https://192.168.1.20:8443#pin=short')).toBe(false);
    expect(isPinned('https://notes.example.com')).toBe(false);
  });
});
