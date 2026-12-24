import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { BackButton } from './backButton';
import { KeyboardWatch, phoneSized } from './device.svelte';
import { pull } from './hold';
import { closeTopLayer, openLayer, watchLayers } from './layers';

describe('KeyboardWatch', () => {
  it('sees the keyboard when the view gets much shorter', () => {
    const watch = new KeyboardWatch();
    expect(watch.open(360, 700)).toBe(false);
    expect(watch.open(360, 400)).toBe(true);
    expect(watch.open(360, 700)).toBe(false);
  });

  it('ignores the address bar coming and going', () => {
    const watch = new KeyboardWatch();
    watch.open(360, 640);
    expect(watch.open(360, 700)).toBe(false);
    expect(watch.open(360, 640)).toBe(false);
  });

  it('starts over when the phone is turned', () => {
    const watch = new KeyboardWatch();
    watch.open(360, 740);
    expect(watch.open(740, 360)).toBe(false);
    expect(watch.open(740, 160)).toBe(true);
  });

  it('still sees the keyboard when the phone is turned while typing', () => {
    const watch = new KeyboardWatch();
    watch.open(360, 700, 800);
    watch.open(360, 400, 800);
    expect(watch.open(780, 130, 360)).toBe(true);
    expect(watch.open(780, 290, 360)).toBe(false);
  });
});

describe('phoneSized', () => {
  it('counts a phone on its side, but not a tablet or a small window with a mouse', () => {
    expect(phoneSized(true, false, 800, 390)).toBe(true);
    expect(phoneSized(true, false, 1180, 820)).toBe(false);
    expect(phoneSized(false, true, 390, 800)).toBe(false);
  });
});

describe('pull', () => {
  it('scrolls faster the closer a finger is to an edge', () => {
    expect(pull(200, 0, 400)).toBe(0);
    expect(pull(390, 0, 400)).toBeGreaterThan(pull(350, 0, 400));
    expect(pull(10, 0, 400)).toBeLessThan(0);
    expect(pull(900, 0, 400)).toBe(pull(400, 0, 400));
  });
});

describe('layers', () => {
  it('closes the newest first and says when nothing is open', () => {
    const closed: string[] = [];
    const releaseOne = openLayer(() => closed.push('one'));
    const releaseTwo = openLayer(() => closed.push('two'));
    expect(closeTopLayer()).toBe(true);
    expect(closeTopLayer()).toBe(true);
    expect(closeTopLayer()).toBe(false);
    expect(closed).toEqual(['two', 'one']);
    releaseOne();
    releaseTwo();
  });

  it('reports only the layers that close by themselves', () => {
    const watcher = { opened: vi.fn(), closed: vi.fn() };
    const stop = watchLayers(watcher);
    openLayer(() => {})();
    const release = openLayer(() => {});
    closeTopLayer();
    release();
    stop();
    expect(watcher.opened).toHaveBeenCalledTimes(2);
    expect(watcher.closed).toHaveBeenCalledTimes(1);
  });
});

describe('BackButton', () => {
  let stop: () => void;
  let button: BackButton;
  const back = vi.fn(() => true);
  const forward = vi.fn();
  const moved = () => new Promise<void>((done) => window.addEventListener('popstate', () => setTimeout(done), { once: true }));

  beforeEach(() => {
    history.pushState(null, '');
    back.mockReset().mockReturnValue(true);
    forward.mockReset();
    button = new BackButton({ back, forward });
    stop = button.start();
  });

  afterEach(() => stop());

  it('takes one step for every step opened', async () => {
    button.opened();
    button.opened();
    history.back();
    await moved();
    expect(back).toHaveBeenCalledTimes(1);
    history.forward();
    await moved();
    expect(forward).toHaveBeenCalledTimes(1);
  });

  it('uses a step left over by something that closed itself', () => {
    const before = history.length;
    button.opened();
    button.closed();
    button.opened();
    expect(history.length).toBe(before + 1);
  });

  it('keeps going back past steps that lead nowhere', async () => {
    button.opened();
    button.opened();
    back.mockReturnValueOnce(false);
    history.back();
    await moved();
    await vi.waitFor(() => expect(back).toHaveBeenCalledTimes(2));
  });
});
