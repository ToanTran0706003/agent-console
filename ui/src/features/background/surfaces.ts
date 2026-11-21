/** Wallpaper inventory (spec §2.3). Code/data surfaces, including DOM or WebGL terminals, stay opaque. */
export const surfaces = {
  // The title bar, sidebar and status bar are cleared and the plate sits on what carries their text, so the gaps between show the picture.
  shell: [".titlebar > .brand", ".titlebar > .tb-right", ".statusbar > .slot", ".sidebar > .side-scroll", ".sidebar > .side-bottom", ".settings-sidebar"],
  canvas: [".main", ".settings-main"],
  card: [".details"],
  cleared: [".app", ".chat", ".ch", ".composer", ".split", ".vw", ".db-panel", ".changes", ".settings-view-shell", ".titlebar", ".sidebar", ".statusbar"],
  opaque: [
    "body", ".startup-failure", ".compose", ".permcard", ".ask-opt", ".task-card", ".tg-diff",
    ".chg-commit", ".chg-diff", ".db-grid", ".db-grid-row-number", ".db-sql-editor .cm-editor", ".gp",
    ".settings-group-card", ".settings-segment-selected", ".usage-card", ".term-exit", ".btn-outline",
    ".team-strip", ".team-tile",
    ".settings-segment-selected:hover", ".settings-segment-selected:active",
    ".switch-thumb", '.tabs [role="tab"][aria-selected="true"]', ".term",
  ],
} as const;
