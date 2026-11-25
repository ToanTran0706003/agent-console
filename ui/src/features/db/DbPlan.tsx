import { useEffect, useMemo, useRef, useState, type KeyboardEvent } from "react";
import { locales, useT } from "../../i18n";
import { useUi } from "../../state/ui";
import { composing } from "../../ui/hotkeys";
import { Icon } from "../../ui/Icon";
import { buildPlan, type PlanNode } from "./plan/planModel";

export function DbPlan({ plan }: { plan: string | null }) {
  const t = useT();
  const parsed = useMemo(() => plan === null ? null : buildPlan(plan), [plan]);
  if (!parsed?.roots.length) return <p className="db-query-message db-muted">{t(plan === null ? "db.query.emptyPlan" : "db.query.invalidPlan")}</p>;
  return <PlanTree key={plan} plan={plan!} parsed={parsed} />;
}

function PlanTree({ plan, parsed }: { plan: string; parsed: ReturnType<typeof buildPlan> }) {
  const t = useT();
  const [raw, setRaw] = useState(false);
  const [closed, setClosed] = useState(new Set<number>());
  const [active, setActive] = useState(parsed.hottest ?? parsed.roots[0]?.id);
  const language = useUi(state => state.language);
  const percentFormat = useMemo(() => new Intl.NumberFormat(locales[language], { minimumFractionDigits: 1, maximumFractionDigits: 1 }), [language]);
  const elements = useRef(new Map<number, HTMLDivElement>());
  const toggleButton = useRef<HTMLButtonElement>(null);
  const rows: { node: PlanNode; depth: number; parent?: number; position: number; siblings: number }[] = [];
  function visit(nodes: PlanNode[], depth: number, parent?: number) {
    nodes.forEach((node, index) => {
      rows.push({ node, depth, parent, position: index + 1, siblings: nodes.length });
      if (!closed.has(node.id)) visit(node.children, depth + 1, node.id);
    });
  }
  visit(parsed.roots, 1);
  const timed = parsed.roots.some(node => node.totalMs !== undefined);
  const hasParallel = (nodes: PlanNode[]): boolean => nodes.some(node => node.type === "Gather" || node.type === "Gather Merge" || hasParallel(node.children));
  const parallel = hasParallel(parsed.roots);
  useEffect(() => {
    if (raw) { toggleButton.current?.focus(); return; }
    const row = elements.current.get(active ?? parsed.hottest ?? -1);
    row?.focus();
    row?.scrollIntoView?.({ block: "nearest" });
  }, [active, parsed.hottest, raw]);
  const toggle = (id: number) => setClosed(current => {
    const next = new Set(current); if (next.has(id)) next.delete(id); else next.add(id); return next;
  });
  function keyDown(event: KeyboardEvent<HTMLDivElement>, index: number) {
    if (event.target !== event.currentTarget || event.ctrlKey || event.altKey || event.metaKey || composing(event)) return;
    const row = rows[index]!;
    const expanded = row.node.children.length > 0 && !closed.has(row.node.id);
    const focus = (id?: number) => { if (id !== undefined) elements.current.get(id)?.focus(); };
    switch (event.key) {
      case "ArrowDown": focus(rows[index + 1]?.node.id); break;
      case "ArrowUp": focus(rows[index - 1]?.node.id); break;
      case "Home": focus(rows[0]?.node.id); break;
      case "End": focus(rows.at(-1)?.node.id); break;
      case "ArrowLeft": if (expanded) toggle(row.node.id); else focus(row.parent); break;
      case "ArrowRight": if (row.node.children.length) { if (expanded) focus(row.node.children[0]?.id); else toggle(row.node.id); } break;
      case "Enter":
      case " ": if (row.node.children.length) toggle(row.node.id); break;
      default: return;
    }
    event.preventDefault();
  }
  const rounded = (value: number) => Number(value.toFixed(3));
  return <section className="db-plan" aria-label={t("db.plan.title")}>
    <div className="db-query-toolbar">
      {parsed.executionMs !== undefined && <span>{t("db.plan.execution", { ms: rounded(parsed.executionMs) })}</span>}
      {parsed.planningMs !== undefined && <span className="db-muted">{t("db.plan.planning", { ms: rounded(parsed.planningMs) })}</span>}
      <button ref={toggleButton} type="button" className="btn btn-outline btn-sm" aria-pressed={raw} onClick={() => setRaw(value => !value)}>{t(raw ? "db.plan.showTree" : "db.plan.showRaw")}</button>
    </div>
    {!timed && <p className="db-query-message db-muted">{t("db.plan.needsAnalyze")}</p>}
    {parallel && <p className="db-query-message db-muted">{t("db.plan.parallel")}</p>}
    {raw ? <pre className="db-plan-raw" role="region" aria-label={t("db.plan.raw")} tabIndex={0}>{plan}</pre>
      : <div className="db-plan-tree" role="tree" aria-label={t("db.plan.title")}>
        {rows.map(({ node, depth, position, siblings }, index) => {
          const hottest = node.id === parsed.hottest;
          const expanded = node.children.length ? !closed.has(node.id) : undefined;
          const buffers = Object.entries(node.buffers ?? {}).filter(([, count]) => count > 0).map(([key, count]) => t(`db.plan.buffer.${key}`, { count })).join(" · ");
          return <div key={node.id} role="treeitem" aria-level={depth} aria-posinset={position} aria-setsize={siblings} aria-expanded={expanded}
            tabIndex={node.id === active ? 0 : -1} ref={element => { if (element) elements.current.set(node.id, element); else elements.current.delete(node.id); }}
            className={`db-plan-node${hottest ? " db-plan-hottest" : ""}`} style={{ marginInlineStart: (depth - 1) * 16 }}
            onFocus={() => setActive(node.id)} onKeyDown={event => keyDown(event, index)}
            onClick={event => { const selecting = !!window.getSelection()?.toString(); event.currentTarget.focus(); if (node.children.length && !selecting) toggle(node.id); }}>
            <div className="db-plan-heading">
              {expanded === undefined ? <span className="db-plan-gap" /> : <Icon name={expanded ? "chevd" : "chevr"} size={12} />}
              <strong>{node.type}</strong>{node.relation && <code>{node.relation}</code>}{node.index && <code>{node.index}</code>}
              {hottest && <span className="db-query-warning"><Icon name="alert" size={12} />{t(timed ? "db.plan.hottestTime" : "db.plan.hottestCost")}</span>}
            </div>
            <div className="db-plan-metrics">
              <span>{t(node.ownMs === undefined ? "db.plan.ownCost" : "db.plan.ownTime", { cost: rounded(node.ownCost), ms: rounded(node.ownMs ?? 0) })}</span>
              <span className="db-plan-share" aria-hidden="true"><span style={{ width: `${Math.min(100, Math.max(0, node.share * 100))}%` }} /></span>
              <span>{t("db.plan.share", { percent: percentFormat.format(node.share * 100) })}</span>
              <span>{t("db.plan.rows", { rows: node.planRows })}</span>
              {node.actualRows !== undefined && <span>{t(node.loops > 1 ? "db.plan.actualRowsPerLoop" : "db.plan.actualRows", { rows: node.actualRows })}</span>}
              {node.estimate && <span className="db-query-warning">{t(`db.plan.${node.estimate.direction}`, { factor: rounded(node.estimate.factor) })}</span>}
              <span>{t(node.loops === 0 ? "db.plan.neverExecuted" : "db.plan.loops", { count: node.loops })}</span>
              {node.removedByFilter !== undefined && <span>{t(node.loops > 1 ? "db.plan.removedPerLoop" : "db.plan.removed", { rows: node.removedByFilter })}</span>}
            </div>
            {buffers && <div className="db-plan-detail db-muted">{t("db.plan.buffers", { parts: buffers })}</div>}
            {node.conditions.map(condition => <div className="db-plan-detail" key={condition.label}><span className="db-muted">{t(`db.plan.condition.${condition.label}`)}: </span><code>{condition.text}</code></div>)}
          </div>;
        })}
      </div>}
  </section>;
}
