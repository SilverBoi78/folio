import {
  applyAppearance,
  parseAppearance,
  resolveTheme,
  STORAGE_KEY,
  type Accent,
  type Appearance,
  type EditorWidth,
  type ResolvedTheme,
  type Style,
  type TextSize,
  type ThemePreference,
} from './appearance';

const LIGHT_QUERY = '(prefers-color-scheme: light)';

export class AppearanceStore {
  style = $state<Style>('graphite');
  theme = $state<ThemePreference>('dark');
  accent = $state<Accent>('default');
  width = $state<EditorWidth>('narrow');
  textSize = $state<TextSize>('default');
  #systemPrefersLight = $state(false);

  resolved: ResolvedTheme = $derived(resolveTheme(this.theme, this.#systemPrefersLight));

  #onResolvedChange?: (theme: ResolvedTheme) => void;

  constructor(onResolvedChange?: (theme: ResolvedTheme) => void) {
    this.#onResolvedChange = onResolvedChange;
    const saved = parseAppearance(readStorage());
    this.style = saved.style;
    this.theme = saved.theme;
    this.accent = saved.accent;
    this.width = saved.width;
    this.textSize = saved.textSize;

    const media = window.matchMedia?.(LIGHT_QUERY);
    if (media) {
      this.#systemPrefersLight = media.matches;
      media.addEventListener('change', (e) => {
        this.#systemPrefersLight = e.matches;
        this.#apply();
      });
    }
    this.#apply();
  }

  setStyle(style: Style) {
    this.style = style;
    this.#save();
  }

  setTheme(theme: ThemePreference) {
    this.theme = theme;
    this.#save();
  }

  setAccent(accent: Accent) {
    this.accent = accent;
    this.#save();
  }

  setWidth(width: EditorWidth) {
    this.width = width;
    this.#save();
  }

  setTextSize(textSize: TextSize) {
    this.textSize = textSize;
    this.#save();
  }

  #current(): Appearance {
    return { style: this.style, theme: this.theme, accent: this.accent, width: this.width, textSize: this.textSize };
  }

  #save() {
    try {
      localStorage.setItem(STORAGE_KEY, JSON.stringify(this.#current()));
    } catch {}
    this.#apply();
  }

  #apply() {
    applyAppearance(document.documentElement, this.#current(), this.resolved);
    tintBrowser();
    this.#onResolvedChange?.(this.resolved);
  }
}

function tintBrowser() {
  const color = getComputedStyle(document.documentElement).getPropertyValue('--bg').trim();
  if (color) document.querySelector('meta[name="theme-color"]')?.setAttribute('content', color);
}

function readStorage(): string | null {
  try {
    return localStorage.getItem(STORAGE_KEY);
  } catch {
    return null;
  }
}
