// Appearance: which built-in style is used, dark or light, the accent color
// and the editor's width and text size. public/appearance-init.js mirrors
// parseAppearance/resolveTheme/applyAppearance to apply the saved choice
// before first paint; keep the two in sync.

export const STYLES = ['graphite', 'paper', 'soft'] as const;
export const THEMES = ['dark', 'light', 'system'] as const;
/** 'default' keeps each style's own accent. */
export const ACCENTS = ['default', 'blue', 'violet', 'green', 'teal', 'orange', 'rose'] as const;
export const WIDTHS = ['narrow', 'wide'] as const;
export const TEXT_SIZES = ['small', 'default', 'large'] as const;

export type Style = (typeof STYLES)[number];
export type ThemePreference = (typeof THEMES)[number];
export type ResolvedTheme = 'dark' | 'light';
export type Accent = (typeof ACCENTS)[number];
export type EditorWidth = (typeof WIDTHS)[number];
export type TextSize = (typeof TEXT_SIZES)[number];

export interface Appearance {
  style: Style;
  theme: ThemePreference;
  accent: Accent;
  width: EditorWidth;
  textSize: TextSize;
}

export const STORAGE_KEY = 'folio.appearance';
export const DEFAULT_APPEARANCE: Appearance = {
  style: 'graphite',
  theme: 'dark',
  accent: 'default',
  width: 'narrow',
  textSize: 'default',
};

/** Reads a saved appearance, falling back to the defaults for anything missing or unknown. */
export function parseAppearance(raw: string | null): Appearance {
  let saved: Partial<Record<keyof Appearance, unknown>> = {};
  try {
    const parsed: unknown = JSON.parse(raw ?? '{}');
    if (parsed && typeof parsed === 'object') saved = parsed;
  } catch {
    // Corrupt value: use the defaults.
  }
  const pick = <T extends string>(options: readonly T[], value: unknown, fallback: T): T =>
    options.includes(value as T) ? (value as T) : fallback;
  return {
    style: pick(STYLES, saved.style, DEFAULT_APPEARANCE.style),
    theme: pick(THEMES, saved.theme, DEFAULT_APPEARANCE.theme),
    accent: pick(ACCENTS, saved.accent, DEFAULT_APPEARANCE.accent),
    width: pick(WIDTHS, saved.width, DEFAULT_APPEARANCE.width),
    textSize: pick(TEXT_SIZES, saved.textSize, DEFAULT_APPEARANCE.textSize),
  };
}

/** "System" follows the OS; when the OS states no preference Folio stays dark. */
export function resolveTheme(preference: ThemePreference, systemPrefersLight: boolean): ResolvedTheme {
  if (preference === 'system') return systemPrefersLight ? 'light' : 'dark';
  return preference;
}

/** Writes the data attributes tokens.css keys off. Defaults are left off the element. */
export function applyAppearance(root: HTMLElement, a: Omit<Appearance, 'theme'>, theme: ResolvedTheme): void {
  root.setAttribute('data-style', a.style);
  root.setAttribute('data-theme', theme);
  setOrRemove(root, 'data-accent', a.accent === 'default' ? null : a.accent);
  setOrRemove(root, 'data-width', a.width === 'narrow' ? null : a.width);
  setOrRemove(root, 'data-text', a.textSize === 'default' ? null : a.textSize);
}

function setOrRemove(root: HTMLElement, name: string, value: string | null) {
  if (value === null) root.removeAttribute(name);
  else root.setAttribute(name, value);
}
