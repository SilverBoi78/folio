import { expect, test } from '@playwright/test';

const STYLES = ['graphite', 'paper', 'soft'];
const THEMES = ['dark', 'light'];
const ACCENTS = ['default', 'blue', 'violet', 'green', 'teal', 'orange', 'rose'];
const SURFACES = ['bg', 'side', 'raised', 'hover', 'side-hover', 'callout'];
const TAGS = ['green', 'amber', 'blue', 'rose'];

type Pair = [fg: string, bg: string, min: number];

const PAIRS: Pair[] = [
  ...['fg', 'muted'].flatMap((fg) => SURFACES.map((bg): Pair => [fg, bg, 4.5])),
  ...SURFACES.map((bg): Pair => ['faint', bg, 3]),
  ['active-fg', 'active-bg', 4.5],
  ['muted', 'active-bg', 4.5],
  ['accent-fg', 'accent', 4.5],
  ['accent', 'bg', 3],
  ['accent', 'side', 3],
  ['accent', 'raised', 3],
  ['accent', 'accent-soft', 3],
  ['fg', 'accent-soft', 4.5],
  ['muted', 'accent-soft', 4.5],
  ['code-fg', 'code-bg', 4.5],
  ['code-dim', 'code-bg', 4.5],
  ['code-hi', 'code-bg', 4.5],
  ...TAGS.map((t): Pair => [`tag-${t}-fg`, `tag-${t}-bg`, 4.5]),
];

test('every style, theme and accent keeps text readable', async ({ page }) => {
  await page.goto('/?blank');
  const failures = await page.evaluate(
    ({ styles, themes, accents, pairs }) => {
      const root = document.documentElement;
      const probe = document.createElement('div');
      document.body.append(probe);
      const canvas = document.createElement('canvas').getContext('2d', { willReadFrequently: true })!;
      const rgb = (token: string): [number, number, number] => {
        probe.style.color = `var(--${token})`;
        canvas.clearRect(0, 0, 1, 1);
        canvas.fillStyle = getComputedStyle(probe).color;
        canvas.fillRect(0, 0, 1, 1);
        const [r, g, b] = canvas.getImageData(0, 0, 1, 1).data;
        return [r, g, b];
      };
      const lum = ([r, g, b]: number[]) => {
        const c = [r, g, b].map((v) => {
          const s = v / 255;
          return s <= 0.03928 ? s / 12.92 : ((s + 0.055) / 1.055) ** 2.4;
        });
        return 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
      };
      const ratio = (a: string, b: string) => {
        const [x, y] = [lum(rgb(a)), lum(rgb(b))].sort((m, n) => n - m);
        return (x + 0.05) / (y + 0.05);
      };
      const out: string[] = [];
      for (const style of styles) {
        for (const theme of themes) {
          for (const accent of accents) {
            root.setAttribute('data-style', style);
            root.setAttribute('data-theme', theme);
            if (accent === 'default') root.removeAttribute('data-accent');
            else root.setAttribute('data-accent', accent);
            for (const [fg, bg, min] of pairs) {
              if (accent !== 'default' && !fg.startsWith('accent') && !bg.startsWith('accent')) continue;
              const r = ratio(fg, bg);
              if (r < min) out.push(`${style} ${theme} ${accent}: --${fg} on --${bg} is ${r.toFixed(2)}:1, needs ${min}:1`);
            }
          }
        }
      }
      return out;
    },
    { styles: STYLES, themes: THEMES, accents: ACCENTS, pairs: PAIRS },
  );
  expect(failures).toEqual([]);
});
