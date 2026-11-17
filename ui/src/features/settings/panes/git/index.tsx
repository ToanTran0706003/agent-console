import type { SettingsPane } from "../../registry";

/** The pane is only a host: G2 (branch names, worktrees) and G1 (source control) contribute every row. */
export const pane = {
  id: "git", group: "workflows", icon: "branch", order: 0,
  titleKey: "settings.section.git", descKey: "settings.pane.git.description",
  entries: [],
  Component: () => null,
} satisfies SettingsPane;
