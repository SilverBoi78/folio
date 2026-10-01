import { describe, expect, it } from 'vitest';
import { canonicalLanguage } from './codeBlock';

describe('canonicalLanguage', () => {
  it('maps common short names to the picker ids', () => {
    expect(canonicalLanguage('js')).toBe('javascript');
    expect(canonicalLanguage('TS')).toBe('typescript');
    expect(canonicalLanguage('yml')).toBe('yaml');
  });

  it('keeps known and unknown names, and treats null as plain text', () => {
    expect(canonicalLanguage('rust')).toBe('rust');
    expect(canonicalLanguage('haskell')).toBe('haskell');
    expect(canonicalLanguage(null)).toBe('');
  });
});
