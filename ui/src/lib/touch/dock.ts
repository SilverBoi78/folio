export function dockIn(node: HTMLElement, dock: HTMLElement | null) {
  const move = (to: HTMLElement | null) => {
    if (to && node.parentElement !== to) to.append(node);
  };
  move(dock);
  return { update: move, destroy: () => node.remove() };
}
