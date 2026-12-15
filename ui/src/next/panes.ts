export type Leaf = { key: string; ids: string[]; active: string | null };
export type Axis = "right" | "down";
export type Branch = { key: string; axis: Axis; fraction: number; first: Node; second: Node };
export type Node = Leaf | Branch;
export type Layout = { tree: Node; focus: string };

export function leaves(node: Node): Leaf[] {
  return "ids" in node ? [node] : [...leaves(node.first), ...leaves(node.second)];
}

function update(node: Node, key: string, change: (node: Node) => Node): Node {
  if (node.key === key) return change(node);
  if ("ids" in node) return node;
  return { ...node, first: update(node.first, key, change), second: update(node.second, key, change) };
}

function leaf(key: string, ids: string[], active: string | null): Leaf {
  return { key, ids, active: active && ids.includes(active) ? active : ids[0] ?? null };
}

// Empty targets created by splitting the last tab stay available until a real tab closes or moves.
function mapLeaves(node: Node, change: (item: Leaf) => Leaf | null): Node | null {
  if ("ids" in node) return change(node);
  const first = mapLeaves(node.first, change);
  const second = mapLeaves(node.second, change);
  return first && second ? { ...node, first, second } : first ?? second;
}

export function reconcile(layout: Layout | undefined, ids: string[], active: string | null): Layout {
  if (!layout || !ids.length) return { tree: leaf("root", ids, active), focus: "root" };
  const previous = leaves(layout.tree);
  const known = new Set(previous.flatMap(item => item.ids));
  const tree = mapLeaves(layout.tree, item => {
    const kept = ids.filter(id => item.ids.includes(id) || (layout.focus === item.key && !known.has(id)));
    if (!kept.length && item.ids.length) return null;
    return leaf(item.key, kept, active && kept.includes(active) ? active : item.active);
  }) ?? leaf("root", ids, active);
  const items = leaves(tree);
  const focused = items.find(item => active && item.ids.includes(active))
    ?? items.find(item => item.key === layout.focus) ?? items[0]!;
  return { tree, focus: focused.key };
}

export function split(layout: Layout, key: string, axis: Axis): Layout {
  const item = leaves(layout.tree).find(l => l.key === key);
  if (!item?.active) return layout;
  const keys = new Set<string>();
  function collect(node: Node) {
    keys.add(node.key);
    if ("first" in node) { collect(node.first); collect(node.second); }
  }
  collect(layout.tree);
  let index = 1;
  while (keys.has("pane-" + index) || keys.has("split-pane-" + index)) index++;
  const second = leaf("pane-" + index, [item.active], item.active);
  const remaining = item.ids.filter(id => id !== item.active);
  const first = leaf(key, remaining, remaining.at(-1) ?? null);
  const tree = update(layout.tree, key, () => ({
    key: "split-" + second.key, axis, fraction: .5, first, second,
  }));
  return { tree, focus: second.key };
}

export function move(layout: Layout, id: string, target: string): Layout {
  const items = leaves(layout.tree);
  const source = items.find(item => item.ids.includes(id));
  if (!source || source.key === target || !items.some(l => l.key === target)) return layout;
  const tree = mapLeaves(layout.tree, item => {
    if (item.key === target) return leaf(target, [...item.ids, id], id);
    if (item !== source) return item;
    return item.ids.length === 1 ? null : leaf(item.key, item.ids.filter(tab => tab !== id), item.active);
  })!;
  return { tree, focus: target };
}

export function resize(layout: Layout, key: string, fraction: number): Layout {
  return { ...layout, tree: update(layout.tree, key, node => "ids" in node ? node
    : { ...node, fraction: Math.max(.15, Math.min(.85, fraction)) }) };
}
