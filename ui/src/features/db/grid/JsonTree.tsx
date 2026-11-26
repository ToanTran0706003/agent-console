import { useLayoutEffect, useMemo, useRef, useState, type KeyboardEvent } from "react";
import { useT } from "../../../i18n";
import { composing } from "../../../ui/hotkeys";
import { Icon } from "../../../ui/Icon";

type Node = { label: string; text: string; children: number[]; parent?: number; depth: number; position: number; container: boolean };
// Token values stay verbatim: JSON.parse/stringify would round int8 and discard duplicate keys.
function nodesOf(value: string): Node[] {
  const tokens = [...value.matchAll(/"(?:[^"\\]|\\.)*"|[{}\[\],:]|[^\s{}\[\],:"]+/g)].map(match => match[0]);
  const nodes: Node[] = []; const stack: number[] = []; let key: string | undefined;
  for (let i = 0; i < tokens.length; i++) {
    const token = tokens[i]!;
    if (token === "}" || token === "]") { stack.pop(); continue; }
    if (token === "," || token === ":") continue;
    if (tokens[i + 1] === ":") { key = token; continue; }
    const parent = stack.at(-1); const id = nodes.length;
    const container = token === "{" || token === "[";
    nodes.push({ label: key ?? (parent === undefined ? "$" : String(nodes[parent]!.children.length)),
      text: token === "{" ? "{…}" : token === "[" ? "[…]" : token, children: [], parent, depth: stack.length + 1,
      position: parent === undefined ? 1 : nodes[parent]!.children.length + 1, container });
    key = undefined;
    if (parent !== undefined) nodes[parent]!.children.push(id);
    if (container) stack.push(id);
  }
  return nodes;
}

const HEIGHT = 24;
export function JsonTree({ value }: { value: string }) {
  const t = useT();
  const nodes = useMemo(() => nodesOf(value), [value]);
  const [opened, setOpened] = useState(new Set([0]));
  const [active, setActive] = useState(0);
  const [view, setView] = useState({ top: 0, height: 240 });
  const viewport = useRef<HTMLDivElement>(null);
  const pendingFocus = useRef(false);
  const visible = useMemo(() => {
    const result: number[] = []; const stack = [0];
    while (stack.length) {
      const id = stack.pop()!; result.push(id);
      if (opened.has(id)) for (let i = nodes[id]!.children.length - 1; i >= 0; i--) stack.push(nodes[id]!.children[i]!);
    }
    return result;
  }, [nodes, opened]);
  const start = Math.max(0, Math.floor(view.top / HEIGHT) - 3);
  const end = Math.min(visible.length, Math.ceil((view.top + view.height) / HEIGHT) + 3);
  useLayoutEffect(() => {
    const el = viewport.current!;
    const observer = new ResizeObserver(() => setView({ top: el.scrollTop, height: el.clientHeight || 240 }));
    observer.observe(el); return () => observer.disconnect();
  }, []);
  useLayoutEffect(() => {
    if (pendingFocus.current) {
      pendingFocus.current = false;
      viewport.current?.querySelector<HTMLElement>(`[data-json-node="${active}"]`)?.focus({ preventScroll: true });
    }
  });
  function focus(id: number) {
    const el = viewport.current!; const index = visible.indexOf(id);
    if (index < 0) return;
    if (index * HEIGHT < el.scrollTop) el.scrollTop = index * HEIGHT;
    else if ((index + 1) * HEIGHT > el.scrollTop + el.clientHeight) el.scrollTop = (index + 1) * HEIGHT - el.clientHeight;
    pendingFocus.current = true; setActive(id); setView({ top: el.scrollTop, height: el.clientHeight || 240 });
  }
  const toggle = (id: number) => setOpened(current => { const next = new Set(current); if (next.has(id)) next.delete(id); else next.add(id); return next; });
  function keyDown(event: KeyboardEvent<HTMLDivElement>, id: number, index: number) {
    if (event.target !== event.currentTarget || composing(event) || event.ctrlKey || event.metaKey || event.altKey) return;
    const node = nodes[id]!;
    switch (event.key) {
      case "ArrowDown": if (visible[index + 1] !== undefined) focus(visible[index + 1]!); break;
      case "ArrowUp": if (visible[index - 1] !== undefined) focus(visible[index - 1]!); break;
      case "Home": focus(0); break;
      case "End": focus(visible.at(-1)!); break;
      case "ArrowRight": if (node.children.length) { if (opened.has(id)) focus(node.children[0]!); else toggle(id); } break;
      case "ArrowLeft": if (node.container && opened.has(id)) toggle(id); else if (node.parent !== undefined) focus(node.parent); break;
      case "Enter": case " ": if (node.container) toggle(id); break;
      default: return;
    }
    event.preventDefault(); event.stopPropagation();
  }
  return <div ref={viewport} className="db-json-tree" role="tree" aria-label={t("db.grid.jsonTree")}
    onScroll={event => setView({ top: event.currentTarget.scrollTop, height: event.currentTarget.clientHeight || 240 })}>
    <div role="presentation" style={{ height: visible.length * HEIGHT, position: "relative" }}>
      {visible.slice(start, end).map((id, offset) => {
        const node = nodes[id]!; const siblings = node.parent === undefined ? [0] : nodes[node.parent]!.children;
        return <div key={id} role="treeitem" data-json-node={id} aria-level={node.depth} aria-setsize={siblings.length}
          aria-posinset={node.position} aria-expanded={node.container ? opened.has(id) : undefined}
          tabIndex={id === active ? 0 : -1} className="db-json-node" style={{ top: (start + offset) * HEIGHT, height: HEIGHT, paddingInlineStart: Math.min(node.depth - 1, 20) * 16 + 8 }}
          onFocus={() => setActive(id)} onKeyDown={event => keyDown(event, id, start + offset)}
          onClick={() => { focus(id); if (node.container) toggle(id); }}>
          <span className="db-json-chevron" aria-hidden="true">{node.container && <Icon name={opened.has(id) ? "chevd" : "chevr"} size={12} />}</span>
          <span className="db-json-key">{node.label}:</span> <span>{node.text}</span>
        </div>;
      })}
    </div>
  </div>;
}
