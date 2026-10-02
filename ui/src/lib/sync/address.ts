const PIN = /#pin=[0-9a-f]{64}$/i;

export function isPinned(server: string): boolean {
  return PIN.test(server);
}

export function shownServer(server: string): string {
  return server.split('#')[0];
}
