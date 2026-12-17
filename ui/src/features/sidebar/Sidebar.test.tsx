import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, test } from "vitest";
import App from "../../app/App";
import { FakeApi } from "../../ipc/fake";
import { defaultSeed } from "../../ipc/seed";
import { useUi } from "../../state/ui";
import { renderWithApi } from "../../test/render";
import { ProjectRow } from "./ProjectRow";

// S-SB-8
test("project rows and colour change", async () => {
  const { api } = renderWithApi(<App />);
  const row = await screen.findByRole("button", { name: /^Project B/ });
  expect(row).toHaveAttribute("aria-expanded", "false");
  await userEvent.click(row);
  expect(row).toHaveAttribute("aria-expanded", "true");
  await userEvent.click(screen.getByRole("button", { name: "Tuỳ chọn cho Project B" }));
  const menu = screen.getByRole("menu");
  // M20-T18: the fourth swatch is the indigo of the new palette (the old fourth was #7c3aed).
  await userEvent.click(within(menu).getByRole("button", { name: "Màu 4" }));
  expect(api.calls).toContainEqual({ name: "projectUpdate", args: [expect.any(String), { color: "#6f56b3" }] });
});

// S-SB-8
test("hide then show hidden projects", async () => {
  renderWithApi(<App />);
  await userEvent.click(await screen.findByRole("button", { name: "Tuỳ chọn cho Project C" }));
  await userEvent.click(screen.getByRole("menuitem", { name: "Ẩn khỏi thanh bên" }));
  expect(await screen.findByRole("button", { name: "Hiện 1 dự án đã ẩn" })).toBeInTheDocument();
  expect(screen.queryByRole("button", { name: /^Project C/ })).not.toBeInTheDocument();
  await userEvent.click(screen.getByRole("button", { name: "Hiện 1 dự án đã ẩn" }));
  expect(await screen.findByRole("button", { name: /^Project C/ })).toBeInTheDocument();
});

// S-GL-5
test("remove needs two clicks", async () => {
  const { api } = renderWithApi(<App />);
  await userEvent.click(await screen.findByRole("button", { name: "Tuỳ chọn cho Project A" }));
  await userEvent.click(screen.getByRole("menuitem", { name: "Gỡ dự án" }));
  expect(api.calls.some(c => c.name === "projectRemove")).toBe(false);
  await userEvent.click(screen.getByRole("menuitem", { name: /Bấm lần nữa để gỡ/ }));
  await waitFor(() => expect(api.calls.some(c => c.name === "projectRemove")).toBe(true));
});

// S-SB-2
test("host filter toggles and labels the header", async () => {
  const api = new FakeApi();
  api.seed.hosts.find(host => host.id === "wsl:Ubuntu")!.enabled = false;
  renderWithApi(<App />, api);
  const local = await screen.findByRole("button", { name: /Máy này/ });
  await userEvent.click(local);
  expect(local).toHaveAttribute("aria-pressed", "true");
  expect(screen.getByText(/trên DESKTOP-DEMO/)).toBeInTheDocument();
  expect(screen.queryByRole("button", { name: /Ubuntu/ })).not.toBeInTheDocument();
});

// Extras beyond the plan.
// S-GL-6
test("Tab goes row, then ⋯, then +; Enter opens the menu and Esc closes it with focus back on ⋯", async () => {
  const { user } = renderWithApi(<App />);
  const row = await screen.findByRole("button", { name: /^Project A/ });
  row.focus();
  await user.tab();
  const more = screen.getByRole("button", { name: "Tuỳ chọn cho Project A" });
  expect(more).toHaveFocus();
  await user.tab();
  expect(screen.getByRole("button", { name: "Tạo phiên mới cho Project A" })).toHaveFocus();
  more.focus();
  await user.keyboard("{Enter}");
  expect(screen.getByRole("menu")).toBeInTheDocument();
  expect(more).toHaveAttribute("aria-expanded", "true");
  await user.keyboard("{Escape}");
  expect(screen.queryByRole("menu")).not.toBeInTheDocument();
  expect(more).toHaveFocus();
});

// S-CW-1
test("the + opens Create worktree for its project; Add host and Project settings open Settings", async () => {
  const { user } = renderWithApi(<App />);
  await user.click(await screen.findByRole("button", { name: "Tạo phiên mới cho Project B" }));
  expect(useUi.getState().createDialog).toEqual({ open: true, projectId: "b" });
  await user.keyboard("{Escape}");
  await user.click(screen.getByRole("button", { name: "Tuỳ chọn danh sách" }));
  await user.click(screen.getByRole("menuitem", { name: "Thêm máy" }));
  expect(useUi.getState()).toMatchObject({ view: "settings", settingsSection: "hosts" });
  await user.click(screen.getByRole("button", { name: "Quay lại ứng dụng" }));
  await user.click(screen.getByRole("button", { name: "Tuỳ chọn cho Project A" }));
  await user.click(screen.getByRole("menuitem", { name: "Cài đặt dự án" }));
  expect(useUi.getState().settingsSection).toBe("projects");
});

// S-SB-3
test("Add project in the Workspaces header opens the dialog", async () => {
  const { user } = renderWithApi(<App />);
  await user.click(await screen.findByRole("button", { name: "Thêm dự án" }));
  expect(useUi.getState().dialog).toEqual({ kind: "addProject" });
});

test("show or hide finished sessions flips per project; the current colour is the pressed swatch", async () => {
  const { user } = renderWithApi(<App />);
  await user.click(await screen.findByRole("button", { name: "Tuỳ chọn cho Project A" }));
  // M20-T18: Project A stores the legacy amber; the pressed swatch is the one it is drawn with (the mauve, sixth).
  expect(screen.getByRole("button", { name: "Màu 6" })).toHaveAttribute("aria-pressed", "true");
  expect(screen.getByRole("button", { name: "Màu 1" })).toHaveAttribute("aria-pressed", "false");
  await user.click(screen.getByRole("menuitem", { name: "Hiện phiên đã xong" }));
  expect(useUi.getState().showDoneProjects.has("a")).toBe(true);
  await user.click(screen.getByRole("button", { name: "Tuỳ chọn cho Project A" }));
  expect(screen.getByRole("menuitem", { name: "Ẩn phiên đã xong" })).toBeInTheDocument();
});

test("a failed menu action is flashed, and the hidden link says 1 or n in English", async () => {
  const api = new FakeApi();
  api.seed.settings.language = "en"; // App applies the saved language on start
  const { user } = renderWithApi(<App />, api);
  const update = api.projectUpdate.bind(api);
  api.projectUpdate = () => Promise.reject("database is locked");
  await user.click(await screen.findByRole("button", { name: "Options for Project A" }));
  await user.click(screen.getByRole("menuitem", { name: "Hide from sidebar" }));
  expect(await screen.findByRole("status")).toHaveTextContent("database is locked");
  api.projectUpdate = update;
  await user.click(screen.getByRole("button", { name: "Options for Project A" }));
  await user.click(screen.getByRole("menuitem", { name: "Hide from sidebar" }));
  expect(await screen.findByRole("button", { name: "Show 1 hidden project" })).toBeInTheDocument();
  await user.click(screen.getByRole("button", { name: "Options for Project B" }));
  await user.click(screen.getByRole("menuitem", { name: "Hide from sidebar" }));
  expect(await screen.findByRole("button", { name: "Show 2 hidden projects" })).toBeInTheDocument();
});

test("the row badge shows the needs-you count, nothing at 0, and the monogram uses the first two words", () => {
  const [first] = defaultSeed().projects;
  const project = { ...first!, name: "đồ án" };
  const { rerender } = renderWithApi(<ProjectRow project={project} needsYou={2} />);
  expect(screen.getByLabelText("2 cần bạn")).toHaveTextContent("2");
  expect(screen.getByText("ĐÁ")).toBeInTheDocument();
  rerender(<ProjectRow project={{ ...project, name: "###" }} />);
  expect(screen.queryByLabelText(/cần bạn/)).not.toBeInTheDocument();
  expect(screen.getByText("P")).toBeInTheDocument();
});
