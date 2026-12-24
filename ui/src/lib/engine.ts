export function isChromium(userAgent: string): boolean {
  return /Chrome\//.test(userAgent);
}
