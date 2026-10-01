import { describe, expect, it } from 'vitest';
import { applyAppearance, DEFAULT_APPEARANCE, parseAppearance, resolveTheme } from './appearance';

describe('parseAppearance', () => {
  it('defaults to Graphite dark with the style accent, narrow width and default text', () => {
    expect(parseAppearance(null)).toEqual({
      style: 'graphite',
      theme: 'dark',
      accent: 'default',
      width: 'narrow',
      textSize: 'default',
    });
    expect(DEFAULT_APPEARANCE).toEqual(parseAppearance(null));
  });

  it('keeps valid saved choices', () => {
    const saved = { style: 'paper', theme: 'system', accent: 'rose', width: 'wide', textSize: 'large' };
    expect(parseAppearance(JSON.stringify(saved))).toEqual(saved);
  });

  it('reads settings saved before accents and editor options existed', () => {
    expect(parseAppearance('{"style":"soft","theme":"light"}')).toEqual({
      ...DEFAULT_APPEARANCE,
      style: 'soft',
      theme: 'light',
    });
  });

  it('replaces unknown or corrupt values with defaults', () => {
    expect(parseAppearance('{"style":"neon","theme":"light","accent":"plaid","width":9}')).toEqual({
      ...DEFAULT_APPEARANCE,
      theme: 'light',
    });
    expect(parseAppearance('not json')).toEqual(DEFAULT_APPEARANCE);
    expect(parseAppearance('null')).toEqual(DEFAULT_APPEARANCE);
  });
});

describe('resolveTheme', () => {
  it('uses explicit choices as-is', () => {
    expect(resolveTheme('dark', true)).toBe('dark');
    expect(resolveTheme('light', false)).toBe('light');
  });

  it('follows the OS for "system", staying dark without a light preference', () => {
    expect(resolveTheme('system', true)).toBe('light');
    expect(resolveTheme('system', false)).toBe('dark');
  });
});

describe('applyAppearance', () => {
  it('writes the attributes on the root element', () => {
    const root = document.createElement('html');
    applyAppearance(root, { style: 'soft', accent: 'teal', width: 'wide', textSize: 'small' }, 'light');
    expect(root.getAttribute('data-style')).toBe('soft');
    expect(root.getAttribute('data-theme')).toBe('light');
    expect(root.getAttribute('data-accent')).toBe('teal');
    expect(root.getAttribute('data-width')).toBe('wide');
    expect(root.getAttribute('data-text')).toBe('small');
  });

  it('removes attributes for default choices', () => {
    const root = document.createElement('html');
    applyAppearance(root, { style: 'soft', accent: 'teal', width: 'wide', textSize: 'small' }, 'light');
    applyAppearance(root, DEFAULT_APPEARANCE, 'dark');
    expect(root.hasAttribute('data-accent')).toBe(false);
    expect(root.hasAttribute('data-width')).toBe(false);
    expect(root.hasAttribute('data-text')).toBe(false);
  });
});
