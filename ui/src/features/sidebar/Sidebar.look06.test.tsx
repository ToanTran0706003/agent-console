import { act, screen, waitFor, within } from "@testing-library/react";
import { afterEach, expect, test, vi } from "vitest";
import App from "../../app/App";
import { FakeApi } from "../../ipc/fake";
import { renderWithApi } from "../../test/render";
import cardsCss from "./cards.css?raw";
import sidebarCss from "./sidebar.css?raw";
import tokens from "../../styles/tokens.css?raw";
import { PROJECT_SWATCHES, projectInk } from "./colors";
import { useUi } from "../../state/ui";
import { mkSession } from "../../test/factories";
import { SessionCard } from "./SessionCard";

afterEach(() => {
  vi.useRealTimers();
  act(() => useUi.getState().setLanguage("vi"));
});

// S-SB-2, S-VI-9: every host shares the compact row; metrics stay readable without colour.
test("host_row_is_one_line_with_two_bars", async () => {
  const view = renderWithApi(<App />);
  const host = await screen.findByRole("button", { name: /^Máy này/ });
  await waitFor(() => expect(host).toHaveAccessibleName(/CPU 11%/));
  expect(host.querySelectorAll(".host-meter")).toHaveLength(2);
  expect(host.querySelectorAll(".host-meter i")).toHaveLength(2);
  expect(host.querySelector(".host-row-usage")).toBeNull();
  expect(sidebarCss).toMatch(/\.nv\.nh\s*\{[^}]*height:\s*28px/);
  expect(sidebarCss).toMatch(/\.host-meter\s*\{[^}]*width:\s*24px[^}]*height:\s*3px/);
  await view.user.click(host);
  expect(host).toHaveAttribute("aria-pressed", "true");
  await view.user.click(host);
  expect(host).toHaveAttribute("aria-pressed", "false");
});

// S-SB-2: hover and screen readers get the same numeric reading as the bars.
test("host_numbers_in_tooltip_and_label", async () => {
  const view = renderWithApi(<App />);
  const host = await screen.findByRole("button", { name: /^Máy này/ });
  await waitFor(() => expect(host).toHaveAccessibleName(/CPU 11%, RAM 38%/));
  await view.user.hover(host);
  expect(await screen.findByRole("tooltip")).toHaveTextContent("CPU 11%, RAM 38%");
});

// S-SB-2: only the host-list flag changes, and it survives an app remount.
test("hosts_section_collapses_and_remembers", async () => {
  const api = new FakeApi();
  const before = { ...api.seed.settings.sidebar };
  const view = renderWithApi(<App />, api);
  const toggle = await screen.findByRole("button", { name: "Máy", expanded: true });
  await view.user.click(toggle);
  await waitFor(() => expect(toggle).toHaveAttribute("aria-expanded", "false"));
  expect(api.seed.settings.sidebar).toEqual({ ...before, hosts_collapsed: true });
  expect(screen.queryByRole("button", { name: /^Máy này/ })).toBeNull();
  expect(toggle).toHaveFocus();
  view.unmount();
  const remounted = renderWithApi(<App />, api);
  const saved = await screen.findByRole("button", { name: "Máy", expanded: false });
  expect(screen.queryByRole("button", { name: /^Máy này/ })).toBeNull();
  await remounted.user.click(saved);
  await waitFor(() => expect(saved).toHaveAttribute("aria-expanded", "true"));
  expect(api.seed.settings.sidebar).toEqual({ ...before, hosts_collapsed: false });
  expect(screen.getByRole("button", { name: /^Máy này/ })).toBeInTheDocument();
});

// S-SB-2: refusing a save keeps the list and all stored choices available.
test("hosts_collapse_save_error_keeps_the_list_and_preferences", async () => {
  const api = new FakeApi();
  const view = renderWithApi(<App />, api);
  const toggle = await screen.findByRole("button", { name: "Máy", expanded: true });
  const before = { ...api.seed.settings.sidebar };
  vi.spyOn(api, "settingsSet").mockRejectedValue(new Error("[io] T06 refused prefs"));
  await view.user.click(toggle);
  await waitFor(() => expect(screen.getByRole("alert")).toHaveTextContent("T06 refused prefs"));
  expect(toggle).toHaveAttribute("aria-expanded", "true");
  expect(api.seed.settings.sidebar).toEqual(before);
  expect(screen.getByRole("button", { name: /^Máy này/ })).toBeInTheDocument();
});

// S-VI-4: the active session has a non-colour mark in either saved layout.
test.each(["compact", "detailed"] as const)("selected_session_has_the_mark_%s", async layout => {
  const api = new FakeApi();
  api.seed.settings.sidebar.layout = layout;
  api.sessions.find(s => s.id === "s-run")!.ticket = "T06-123";
  api.sessions.find(s => s.id === "s-run")!.updated_at = new Date().toISOString();
  const view = renderWithApi(<App />, api);
  const project = await screen.findByRole("button", { name: /^Project A/ });
  if (project.getAttribute("aria-expanded") === "false") await view.user.click(project);
  let row: HTMLButtonElement;
  await waitFor(() => {
    row = view.container.querySelector<HTMLButtonElement>('[data-session-id="s-run"]')!;
    expect(row).not.toBeNull();
  });
  await view.user.click(row!);
  expect(row!).toHaveAttribute("aria-current", "true");
  const mark = row!.querySelector(".session-selection-mark");
  expect(mark).toHaveTextContent("›");
  expect(mark).toHaveAttribute("aria-hidden", "true");
  expect(cardsCss).toMatch(/\.session-selection-mark\s*\{[^}]*color:\s*var\(--selection-mark\)/);
  const time = row!.querySelector(".w1 time");
  expect(time?.textContent).toMatch(/^\d{2}:\d{2}$/);
  expect(time).toHaveAttribute("dateTime", api.sessions.find(s => s.id === "s-run")!.updated_at);
  expect(row!).toHaveAccessibleDescription(new RegExp(`Cập nhật .*${time!.textContent}`));
  expect(cardsCss).toMatch(/\.session-time\s*\{[^}]*font-family:\s*var\(--font-mono\)/);
  expect(row!.classList.contains("has-meta")).toBe(layout === "detailed");
});

// S-VI-4: project colours affect the letters, never the monogram's fill.
test("monogram_is_neutral_without_colour", async () => {
  const api = new FakeApi();
  api.seed.projects[0]!.color = "";
  renderWithApi(<App />, api);
  const project = await screen.findByRole("button", { name: /^Project A/ });
  expect(project.querySelector(".mono")).toHaveTextContent("PA");
  expect(project.querySelector(".mono")).not.toHaveClass("has-project-color");
  expect(screen.getByRole("button", { name: /^Project B/ }).querySelector(".mono")).toHaveClass("has-project-color");
  expect(sidebarCss).toMatch(/\.sidebar \.mono\s*\{[^}]*background:\s*var\(--hover-fill\)/);
  expect(sidebarCss).toMatch(/\.sidebar \.mono\s*\{[^}]*color:\s*var\(--muted-foreground\)/);
});

// S-VI-4, S-GL-9: a coloured letter remains readable against the neutral tile in either theme.
test("project_monogram_letters_meet_AA_in_both_themes", () => {
  const rule = /\.sidebar \.mono\.has-project-color\s*\{[^}]*\}/.exec(sidebarCss)?.[0]
    ?? /\.sidebar \.mono\s*\{[^}]*\}/.exec(sidebarCss)![0];
  const mix = /color-mix\(in srgb, var\(--project-color\) (\d+)%, var\(--foreground\)\)/.exec(rule);
  const weight = mix ? Number(mix[1]) / 100 : 1;
  const blocks = [...tokens.matchAll(/([^{}]+)\{([^{}]*)\}/g)];
  const rgb = (hex: string) => [1, 3, 5].map(i => parseInt(hex.slice(i, i + 2), 16));
  const luminance = (c: number[]) => c.map(v => v / 255).map(v => v <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4)
    .reduce((sum, v, i) => sum + v * [0.2126, 0.7152, 0.0722][i]!, 0);
  for (const mode of ["light", "dark"] as const) {
    const palette = Object.assign({}, ...blocks.filter(b => b[1]!.includes(":root") || b[1]!.includes(`data-theme="${mode}"`))
      .map(b => Object.fromEntries([...b[2]!.matchAll(/(--[\w-]+):\s*([^;]+);/g)].map(d => [d[1]!, d[2]!.trim()])))) as Record<string, string>;
    const background = luminance(rgb(palette["--hover-fill"]!));
    // M20-T18: the letter is drawn with a swatch of the new palette (a legacy colour maps to one), never with the stored value.
    for (const color of [...PROJECT_SWATCHES, palette["--muted-foreground"]!]) {
      const text = color === palette["--muted-foreground"] ? rgb(color)
        : rgb(palette[projectInk(color).slice(4, -1)]!).map((v, i) => v * weight + rgb(palette["--foreground"]!)[i]! * (1 - weight));
      const light = luminance(text);
      expect((Math.max(light, background) + 0.05) / (Math.min(light, background) + 0.05), `${mode} ${color}`).toBeGreaterThanOrEqual(4.5);
    }
  }
});

// S-VI-4: the navigation badge is a need count, with the same state shape as the queue.
test("split_view_badge_has_the_needs_glyph", async () => {
  renderWithApi(<App />);
  const badge = await screen.findByTestId("splitview-badge");
  expect(badge.querySelector('svg[data-visual="attention"]')).toBeInTheDocument();
  expect(within(screen.getByRole("navigation")).getByRole("button", { name: "Xem song song" })).toHaveAccessibleDescription(/cần bạn/);
});

// S-SB-2: one warning marker keeps every kind of host issue discoverable.
test("host_health_issues_are_one_marker", async () => {
  const api = new FakeApi();
  api.seed.hosts.push({ ...api.seed.hosts[1]!, id: "ssh:build-box", kind: "ssh", name: "build-box", distro: null });
  const view = renderWithApi(<App />, api);
  const host = await screen.findByRole("button", { name: /^build-box/ });
  await waitFor(() => expect(host).toHaveAccessibleName(/Phiên đã mất · 1.*Cần khởi động lại.*Bản cập nhật · 12.*Dịch vụ lỗi · 1/));
  const markers = host.querySelectorAll(".badge-host");
  expect(markers).toHaveLength(1);
  expect(markers[0]).toHaveTextContent(/^4$/);
  expect(markers[0]!.querySelectorAll("svg")).toHaveLength(1);
  await view.user.hover(host);
  expect(await screen.findByRole("tooltip")).toHaveTextContent(/Phiên đã mất · 1.*Cần khởi động lại.*Bản cập nhật · 12.*Dịch vụ lỗi · 1/);
});

// S-VI-4: old updates cannot look like today's time; assistive text keeps both date and time.
test.each([
  { language: "vi", day: 30, expected: "17:45" },
  { language: "en", day: 30, expected: "17:45" },
  { language: "vi", day: 29, expected: "29/11" },
  { language: "en", day: 29, expected: "Nov 29" },
] as const)("session_update_date $language day $day", ({ language, day, expected }) => {
  vi.useFakeTimers({ toFake: ["Date"] });
  vi.setSystemTime(new Date(2026, 10, 30, 20));
  useUi.getState().setLanguage(language);
  const updatedAt = new Date(2026, 10, day, 17, 45).toISOString();
  const view = renderWithApi(<SessionCard session={mkSession({ updated_at: updatedAt })} layout="detailed" onOpen={vi.fn()} onContextMenu={vi.fn()} />);
  const row = view.container.querySelector<HTMLButtonElement>("[data-session-id]")!;
  expect(row.querySelector("time")).toHaveTextContent(expected);
  expect(row.querySelector("time")).toHaveAttribute("dateTime", updatedAt);
  expect(row).toHaveAccessibleDescription(/2026/);
  expect(row).toHaveAccessibleDescription(/17:45/);
});
