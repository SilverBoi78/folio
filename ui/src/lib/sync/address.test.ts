import { describe, expect, it } from 'vitest';
import { isPinned, scannedLink, shownServer } from './address';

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

describe('scanned codes', () => {
  const link = `https://192.168.1.20:8443/invite/device42#pin=${'ab'.repeat(32)}`;

  it('takes Folio links, also ones wrapped to open the app', () => {
    expect(scannedLink(` ${link} `)).toBe(link);
    expect(scannedLink(`folio://open?link=${encodeURIComponent(link)}`)).toBe(link);
  });

  it('leaves every other code alone', () => {
    for (const other of ['https://example.com/', 'WIFI:S:home;;', 'folio://open', 'folio://open?link=javascript:alert(1)', 'ftp://x/invite/abc']) {
      expect(scannedLink(other)).toBeNull();
    }
  });
});
