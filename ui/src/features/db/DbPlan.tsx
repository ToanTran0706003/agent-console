import { useMemo } from "react";
import { useT } from "../../i18n";
import { Icon } from "../../ui/Icon";

type Node = {
  type: string; relation?: string; cost?: number; startCost?: number; rows?: number; time?: number; children: Node[];
};

function readNode(value: unknown): Node | undefined {
  if (typeof value !== "object" || value === null) return;
  const object = value as Record<string, unknown>;
  if (typeof object["Node Type"] !== "string") return;
  const number = (key: string) => typeof object[key] === "number" ? object[key] : undefined;
  const relation = object["Relation Name"];
  const plans = object.Plans;
  return {
    type: object["Node Type"], relation: typeof relation === "string" ? relation : undefined,
    cost: number("Total Cost"), startCost: number("Startup Cost"), rows: number("Plan Rows"), time: number("Actual Total Time"),
    children: Array.isArray(plans) ? plans.flatMap(child => readNode(child) ?? []) : [],
  };
}

function readPlan(plan: string) {
  try {
    const documents: unknown = JSON.parse(plan);
    const roots = (Array.isArray(documents) ? documents : [documents]).flatMap(document =>
      typeof document === "object" && document !== null && "Plan" in document ? readNode(document.Plan) ?? [] : []);
    let max: Node | undefined;
    function visit(nodes: Node[]) {
      for (const node of nodes) {
        if (node.cost !== undefined && node.cost > (max?.cost ?? -Infinity)) max = node;
        visit(node.children);
      }
    }
    visit(roots);
    return { roots, max };
  } catch {
    return null;
  }
}

export function DbPlan({ plan }: { plan: string | null }) {
  const t = useT();
  const parsed = useMemo(() => plan === null ? null : readPlan(plan), [plan]);
  if (!parsed?.roots.length) return <p className="db-query-message db-muted">{t(plan === null ? "db.query.emptyPlan" : "db.query.invalidPlan")}</p>;

  function tree(nodes: Node[]) {
    return <ul className="db-plan-tree">{nodes.map((node, index) => {
      const highest = node === parsed?.max;
      return <li key={index}>
        <details open>
          <summary>
            <strong>{node.type}</strong>
            {node.relation && <code>{node.relation}</code>}
            {node.cost !== undefined && <span>{node.startCost === undefined
              ? t("db.query.cost", { cost: node.cost })
              : t("db.query.costRange", { start: node.startCost, cost: node.cost })}</span>}
            {node.rows !== undefined && <span>{t("db.query.rowCount", { rows: node.rows })}</span>}
            {node.time !== undefined && <span>{t("db.query.actual", { ms: node.time })}</span>}
            {highest && <span className="db-query-warning"><Icon name="alert" size={14} />{t("db.query.expensive")}</span>}
          </summary>
          {node.children.length > 0 && tree(node.children)}
        </details>
      </li>;
    })}</ul>;
  }

  return tree(parsed.roots);
}
