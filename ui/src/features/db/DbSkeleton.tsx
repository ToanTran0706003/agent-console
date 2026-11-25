import { useT } from "../../i18n";

/** Also used while the database chunk itself is loading. */
export function DbSkeleton({ region = "view" }: { region?: "view" | "tree" | "tab" }) {
  const t = useT();
  const widths = region === "tree" ? ["64%", "80%", "52%"] : ["40%", "80%", "64%"];
  return (
    <div role="status" aria-label={t("db.loading")} style={{ flex: region === "tree" ? "none" : 1, padding: region === "tree" ? 8 : 16 }}>
      {widths.map(width => <div aria-hidden="true" key={width} style={{
        width, height: region === "tree" ? 16 : 24, marginBottom: 8,
        borderRadius: "var(--radius-sm)", background: "var(--muted)",
      }} />)}
    </div>
  );
}
