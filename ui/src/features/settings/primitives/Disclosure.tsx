import { useEffect, useId, useRef, useState, type ReactNode } from "react";
import { Icon } from "../../../ui/Icon";

/** The body stays mounted: a deep-link target can reveal every collapsed ancestor. */
export function Disclosure({ title, children, defaultOpen = false, forceOpen = false, sectionId }: { title: string; children: ReactNode; defaultOpen?: boolean; forceOpen?: boolean; sectionId?: string }) {
  const [open, setOpen] = useState(defaultOpen);
  const root = useRef<HTMLDivElement>(null);
  const id = useId();
  useEffect(() => {
    const el = root.current;
    const reveal = () => setOpen(true);
    el?.addEventListener("settings-target-reveal", reveal);
    return () => el?.removeEventListener("settings-target-reveal", reveal);
  }, []);
  return <div ref={root} className="settings-disclosure" data-settings-section={sectionId} data-settings-search-title={sectionId ? title : undefined}><button className="settings-disclosure-toggle" type="button" aria-expanded={open || forceOpen} aria-controls={id} disabled={forceOpen} onClick={() => setOpen(!open)}><Icon name={open || forceOpen ? "chevd" : "chevr"} size={14} />{title}</button><div id={id} hidden={!(open || forceOpen)} className="settings-disclosure-body">{children}</div></div>;
}
