export interface PlanNode {
  id: number; type: string; relation?: string; index?: string; children: PlanNode[];
  loops: number; planRows: number; actualRows?: number;
  totalCost: number; ownCost: number; totalMs?: number; ownMs?: number; share: number;
  estimate?: { factor: number; direction: "over" | "under" };
  conditions: { label: "filter" | "index_cond" | "recheck" | "hash_cond" | "merge_cond" | "join_filter"; text: string }[];
  removedByFilter?: number; buffers?: { sharedHit: number; sharedRead: number; localHit: number; localRead: number; tempRead: number; tempWritten: number };
}

export function buildPlan(json: string): { roots: PlanNode[]; executionMs?: number; planningMs?: number; hottest?: number } {
  try {
    const parsed: unknown = JSON.parse(json);
    const record = (value: unknown): value is Record<string, unknown> => typeof value === "object" && value !== null && !Array.isArray(value);
    const number = (value: unknown): number | undefined => typeof value === "number" && Number.isFinite(value) && value >= 0 ? value : undefined;
    const documents = (Array.isArray(parsed) ? parsed : [parsed]).filter(record);
    const all: PlanNode[] = [];
    let id = 0;
    const labels = { Filter: "filter", "Index Cond": "index_cond", "Recheck Cond": "recheck", "Hash Cond": "hash_cond", "Merge Cond": "merge_cond", "Join Filter": "join_filter" } as const;
    const auxiliary = (value: unknown) => record(value) && (value["Parent Relationship"] === "InitPlan" || value["Parent Relationship"] === "SubPlan");
    function read(value: unknown, divisor = 1): PlanNode[] {
      if (!record(value) || typeof value["Node Type"] !== "string") return [];
      const nodeId = id++;
      const loops = number(value["Actual Loops"]) ?? 1;
      const plans = Array.isArray(value.Plans) ? value.Plans : [];
      let childDivisor = divisor;
      if (value["Node Type"] === "Gather" || value["Node Type"] === "Gather Merge") {
        // Instrumentation averages across participating processes; do not add their concurrent work as wall time.
        const parallelChild = plans.find(child => record(child) && !auxiliary(child));
        const observed = record(parallelChild) ? number(parallelChild["Actual Loops"]) : undefined;
        childDivisor *= Math.max(1, observed && loops ? observed / loops : (number(value["Workers Launched"]) ?? 0) + 1);
      }
      const children: PlanNode[] = [];
      let childMs = 0;
      for (const child of plans) {
        const cte = record(child) && child["Parent Relationship"] === "InitPlan" && typeof child["Subplan Name"] === "string" && child["Subplan Name"].startsWith("CTE ");
        for (const node of read(child, auxiliary(child) ? divisor : childDivisor)) {
          children.push(node);
          // shortcut: CTE setup time stays in the first CTE Scan; revisit when modeling overlapping execution explicitly.
          if (!cte) childMs += node.totalMs ?? 0;
        }
      }
      const totalCost = number(value["Total Cost"]) ?? 0;
      const time = number(value["Actual Total Time"]);
      const totalMs = time === undefined ? undefined : time * loops / divisor;
      const planRows = number(value["Plan Rows"]) ?? 0;
      const actualRows = number(value["Actual Rows"]);
      const factor = actualRows === undefined || loops === 0 ? 0 : Math.max(actualRows, planRows) / Math.max(1, Math.min(actualRows, planRows));
      const bufferKeys = ["Shared Hit Blocks", "Shared Read Blocks", "Local Hit Blocks", "Local Read Blocks", "Temp Read Blocks", "Temp Written Blocks"];
      const node: PlanNode = {
        id: nodeId, type: value["Node Type"], relation: typeof value["Relation Name"] === "string" ? value["Relation Name"] : undefined,
        index: typeof value["Index Name"] === "string" ? value["Index Name"] : undefined, children, loops, planRows, actualRows,
        totalCost, ownCost: Math.max(0, totalCost - children.reduce((sum, child) => sum + child.totalCost, 0)), totalMs,
        ownMs: totalMs === undefined ? undefined : Math.max(0, totalMs - childMs), share: 0,
        estimate: factor >= 10 ? { factor, direction: actualRows! > planRows ? "under" : "over" } : undefined,
        conditions: Object.entries(labels).flatMap(([key, label]) => typeof value[key] === "string" ? [{ label, text: value[key] }] : []),
        removedByFilter: number(value["Rows Removed by Filter"]),
        buffers: bufferKeys.some(key => number(value[key]) !== undefined) ? { sharedHit: number(value[bufferKeys[0]!]) ?? 0,
          sharedRead: number(value[bufferKeys[1]!]) ?? 0, localHit: number(value[bufferKeys[2]!]) ?? 0, localRead: number(value[bufferKeys[3]!]) ?? 0,
          tempRead: number(value[bufferKeys[4]!]) ?? 0, tempWritten: number(value[bufferKeys[5]!]) ?? 0 } : undefined,
      };
      all.push(node);
      return [node];
    }
    const roots = documents.flatMap(item => read(item.Plan));
    const sum = (key: string) => documents.some(item => number(item[key]) !== undefined) ? documents.reduce((total, item) => total + (number(item[key]) ?? 0), 0) : undefined;
    const executionMs = sum("Execution Time"), planningMs = sum("Planning Time");
    const timed = all.some(node => node.ownMs !== undefined);
    const denominator = timed ? executionMs ?? roots.reduce((total, node) => total + (node.totalMs ?? 0), 0) : roots.reduce((total, node) => total + node.totalCost, 0);
    let hottest: PlanNode | undefined;
    const own = (node: PlanNode) => timed ? node.ownMs ?? 0 : node.ownCost;
    for (const node of all) {
      node.share = denominator > 0 ? own(node) / denominator : 0;
      if (own(node) > 0 && (!hottest || own(node) > own(hottest))) hottest = node;
    }
    return { roots, executionMs, planningMs, hottest: hottest?.id };
  } catch { return { roots: [] }; }
}
