import { useT } from "../i18n";
import "./statusbar.css";

/** The 24 px bar at the bottom. M7 fills the two slots (usage on the left, keep awake and counts on the right). */
export function StatusBar() {
  const t = useT();
  return (
    <footer className="statusbar" aria-label={t("statusbar.label")}>
      <div className="slot" data-slot="left" />
      <div className="sp" />
      <div className="slot" data-slot="right" />
    </footer>
  );
}
