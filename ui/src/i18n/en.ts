import { APP_NAME } from "../app/constants";

/** English dictionary, and the source of every key: `vi.ts` must have exactly the same ones. */
export const en = {
  "app.name": APP_NAME,
  "titlebar.search": "Search sessions, projects, settings…",
  "titlebar.minimize": "Minimize",
  "titlebar.maximize": "Maximize",
  "titlebar.close": "Close",
  "titlebar.theme": "Theme",
  "sidebar.splitView": "Split view",
  "sidebar.hosts": "Hosts",
  "sidebar.workspaces": "Workspaces",
  "sidebar.settings": "Settings",
  "sidebar.collapse": "Collapse",
  "sidebar.expand": "Expand",
  "sidebar.hiddenProjects": "Show {n} hidden projects",
  "main.empty": "Pick a session on the left or press Ctrl N to create one",
  "common.cancel": "Cancel",
  "common.save": "Save",
  "common.close": "Close",
} as const;
