import type { CSSProperties } from "react";
import type { Project } from "../../bindings/Project";
import type { ProjectPatch } from "../../bindings/ProjectPatch";
import { useT } from "../../i18n";
import { useApi } from "../../ipc/context";
import { describeError } from "../../ipc/errorText";
import { useUi } from "../../state/ui";
import { flash } from "../../ui/flash";
import { Icon } from "../../ui/Icon";
import { Menu, type MenuItem } from "../../ui/Menu";
import { PROJECT_COLOR_CHOICES, projectDisplayColor, projectInk } from "./colors";

/** The ⋯ menu of a project row (S-SB-8): settings, icon colour, show/hide finished sessions, hide, remove. */
export function ProjectMenu(props: { project: Project; anchor?: HTMLElement; onClose: () => void }) {
  const { project, anchor, onClose } = props;
  const t = useT();
  const api = useApi();
  const showDone = useUi(s => s.showDoneProjects.has(project.id));
  /** The pressed choice is the one the row is drawn with: an old stored colour shows as its swatch and stays stored until a choice is made. */
  const current = projectDisplayColor(project.color);
  const failed = (e: unknown) => flash(describeError(e));
  const update = (patch: ProjectPatch) => void api.projectUpdate(project.id, patch).catch(failed);

  const items: MenuItem[] = [
    { kind: "item", label: t("project.settings"), icon: "sliders", onSelect: () => useUi.getState().openSettings("projects") },
    {
      kind: "custom",
      node: (
        <div className="pmcol" role="group" aria-label={t("project.iconColor")}>
          <Icon name="image" />
          <span>{t("project.iconColor")}</span>
          <span className="pcs">
            {PROJECT_COLOR_CHOICES.map((color, i) => (
              <button
                key={color || "none"}
                type="button"
                className={`pc${color ? "" : " pc-none"}`}
                style={color ? { "--c": projectInk(color) } as CSSProperties : undefined}
                aria-label={color ? t("project.color", { n: i }) : t("settings.look18.noColor")}
                aria-pressed={color === current}
                onClick={() => {
                  update({ color });
                  onClose();
                  anchor?.focus();
                }}
              />
            ))}
          </span>
        </div>
      ),
    },
    {
      kind: "item",
      label: showDone ? t("project.hideDone") : t("project.showDone"),
      icon: showDone ? "eyeoff" : "eye",
      onSelect: () => useUi.getState().toggleShowDone(project.id),
    },
    { kind: "sep" },
    { kind: "item", label: t("project.hide"), icon: "eyeoff", onSelect: () => update({ hidden: true }) },
    {
      kind: "item",
      label: t("project.remove"),
      icon: "trash",
      danger: true,
      confirmLabel: t("project.removeConfirm"),
      onSelect: () => void api.projectRemovePreview(project.id)
        .then(preview => api.projectRemove(project.id, preview.token)).catch(failed),
    },
  ];

  return <Menu label={t("sidebar.projectOptions", { name: project.name })} items={items} anchor={anchor} onClose={onClose} />;
}
