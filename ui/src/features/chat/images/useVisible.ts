import { useEffect, useState, type RefObject } from "react";

/** One observer for every chat picture; it starts loading 128 px before the picture scrolls into view (S-IMG-2). */
let shared: IntersectionObserver | undefined;
const watchers = new Map<Element, (on: boolean) => void>();

function observer(): IntersectionObserver {
  shared ??= new IntersectionObserver(entries => {
    for (const entry of entries) watchers.get(entry.target)?.(entry.isIntersecting);
  }, { rootMargin: "128px" });
  return shared;
}

/** Whether `ref` is on screen (or near it). Without IntersectionObserver (tests, old webviews) everything counts as on screen. */
export function useVisible(ref: RefObject<Element | null>): boolean {
  const [visible, setVisible] = useState(typeof IntersectionObserver === "undefined");
  useEffect(() => {
    const element = ref.current;
    if (!element || typeof IntersectionObserver === "undefined") return;
    watchers.set(element, setVisible);
    observer().observe(element);
    return () => {
      watchers.delete(element);
      observer().unobserve(element);
    };
  }, [ref]);
  return visible;
}
