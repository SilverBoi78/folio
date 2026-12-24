interface Layer {
  close: () => void;
  undone: boolean;
}

export interface LayerWatcher {
  opened: () => void;
  closed: () => void;
}

const layers: Layer[] = [];
let watcher: LayerWatcher | null = null;

export function openLayer(close: () => void): () => void {
  const layer: Layer = { close, undone: false };
  layers.push(layer);
  watcher?.opened();
  return () => {
    const at = layers.indexOf(layer);
    if (at < 0) return;
    layers.splice(at, 1);
    if (!layer.undone) watcher?.closed();
  };
}

export function closeTopLayer(): boolean {
  const top = layers.filter((layer) => !layer.undone).at(-1);
  if (!top) return false;
  top.undone = true;
  top.close();
  return true;
}

export function watchLayers(next: LayerWatcher): () => void {
  watcher = next;
  return () => {
    if (watcher === next) watcher = null;
  };
}

export function layer(_node: HTMLElement, close: () => void) {
  let current = close;
  const release = openLayer(() => current());
  return {
    update: (next: () => void) => {
      current = next;
    },
    destroy: release,
  };
}
