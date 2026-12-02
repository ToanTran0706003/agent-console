/** Wallpaper inventory (spec §2.3). Code/data surfaces, including DOM or WebGL terminals, stay opaque. */
export const surfaces = {
  shell: [".titlebar", ".sidebar", ".statusbar", ".settings-sidebar"],
  // the selected tab of the title bar (M20-T27) is a piece of the canvas: it takes the canvas plate with the window's picture behind it
  canvas: [".main", ".settings-main", ".session-tab.selected", ".session-tab.selected .session-tab-close"],
  card: [".details"],
  cleared: [".app", ".chat", ".ch", ".composer", ".split", ".vw", ".db-panel", ".changes", ".settings-view-shell"],
  opaque: [
    "body", ".startup-failure", ".compose", ".permcard", ".ask-opt", ".task-card", ".task-group", ".tg-diff",
    ".tr-row.mine .bub", ".tg-collapsed-error", ".tr-tools:not(.task-card)",
    ".chg-commit", ".chg-diff", ".db-grid", ".db-grid-row-number", ".db-sql-editor .cm-editor", ".gp",
    ".settings-group-card", ".settings-segment-selected", ".usage-card", ".term-reboot", ".term-line", ".btn-outline",
    ".team-strip", ".team-tile",
    ".input", ".textarea", ".select", ".settings-segmented", ".bg-thumb",
    ".settings-segment-selected:hover", ".settings-segment-selected:active",
    ".switch-thumb", '.tabs [role="tab"][aria-selected="true"]', ".term",
  ],
} as const;
