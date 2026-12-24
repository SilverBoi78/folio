const PIN = /#pin=[0-9a-f]{64}$/i;

export function isPinned(server: string): boolean {
  return PIN.test(server);
}

export function isFolioLink(text: string): boolean {
  return /\/invite\/[A-Za-z0-9]+(#pin=[0-9a-f]{64})?$/i.test(text.trim());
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
