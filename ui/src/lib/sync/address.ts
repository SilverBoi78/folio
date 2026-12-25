const PIN = /#pin=[0-9a-f]{64}$/i;

export function isPinned(server: string): boolean {
  return PIN.test(server);
}

export function isFolioLink(text: string): boolean {
  return /\/invite\/[A-Za-z0-9]+(#pin=[0-9a-f]{64})?$/i.test(text.trim());
}

export function scannedLink(text: string): string | null {
  const trimmed = text.trim();
  let link: string | null = trimmed;
  if (/^folio:/i.test(trimmed)) {
    try {
      link = new URL(trimmed).searchParams.get('link');
    } catch {
      link = null;
    }
  }
  return link && /^https?:\/\//i.test(link) && isFolioLink(link) ? link : null;
}

export function hostOf(server: string | null): string {
  if (!server) return 'Server';
  try {
    return new URL(server).host;
  } catch {
    return server;
  }
}

export function shownServer(server: string): string {
  return server.split('#')[0];
}
