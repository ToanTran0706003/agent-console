export function scrollWithin(container: HTMLElement, element: HTMLElement, block: "center" | "start") {
  const viewport = container.getBoundingClientRect();
  const target = element.getBoundingClientRect();
  const offset = target.top - viewport.top - container.clientTop;
  const centerOffset = block === "center" ? (container.clientHeight - target.height) / 2 : 0;
  container.scrollTop = Math.max(0, container.scrollTop + offset - centerOffset);
}
