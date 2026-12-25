/** Moves a popover to <body>. Inside a transformed row or view, `position: fixed` is relative to
 *  that element and gets clipped by it. */
export function portal(node: HTMLElement) {
  document.body.appendChild(node);
  return { destroy: () => node.remove() };
}
