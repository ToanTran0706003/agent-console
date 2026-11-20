// S-VM-6
import { act, fireEvent, screen, within } from "@testing-library/react";
import { afterEach, expect, test, vi } from "vitest";
import type { Alert } from "../../bindings/Alert";
import { setLanguage, t } from "../../i18n";
import { FakeApi } from "../../ipc/fake";
import { useHosts } from "../../state/hosts";
import { useProjects } from "../../state/projects";
import { useSettings } from "../../state/settings";
import { useUi } from "../../state/ui";
import { renderWithApi } from "../../test/render";
import { mkSession } from "../../test/factories";
import { MonitorChips } from "../statusbar/MonitorChips";
import { CreateWorktreeDialog } from "./CreateWorktreeDialog";

afterEach(() => { vi.useRealTimers(); vi.restoreAllMocks(); });

async function open(alerts: Alert[] = [], api = new FakeApi(), shared = false) {
  api.seed.monitorSnapshots[0]!.alerts = alerts;
  const create = vi.spyOn(api, "sessionCreate");
  const poll = vi.spyOn(api, "monitorSnapshot");
  const view = renderWithApi(<>{shared && <MonitorChips />}<CreateWorktreeDialog /></>, api);
  await act(async () => {
    await Promise.all([useProjects.getState().load(api), useHosts.getState().load(api)]);
    useSettings.getState().set(await api.settingsGet());
    useUi.getState().openCreate({ projectId: "a" });
  });
  return { ...view, create, poll };
}
const createButton = () => screen.getByRole("button", { name: /^(Tạo|Vẫn tạo|Create|Create anyway)/ });
const warning = () => screen.getAllByRole("status").find(el => el.textContent?.includes(t("monitor.reason.high_cpu")))!;

// S-VM-6
test.each(["vi", "en"] as const)("active alerts show all reasons and two clicks create in %s", async language => {
  setLanguage(language);
  const { user, create } = await open(["high_cpu", "low_ram", "low_disk"]);
  const block = warning();
  expect(block).toBeDefined();
  for (const reason of ["high_cpu", "low_ram", "low_disk"]) {
    expect(within(block).getByText(t(`monitor.reason.${reason}`))).toBeInTheDocument();
  }
  expect(block.querySelector("svg")).toBeInTheDocument();
  await user.click(createButton());
  expect(create).not.toHaveBeenCalled();
  expect(createButton()).toHaveTextContent(language === "vi" ? "Vẫn tạo" : "Create anyway");
  expect(createButton()).toHaveFocus();
  await user.click(createButton());
  expect(create).toHaveBeenCalledTimes(1);
});

// S-VM-6
test.each(["agent", "ctrl"])("Enter through %s requires two presses without moving focus", async key => {
  const { user, create } = await open(["high_cpu"]);
  if (key === "agent") act(() => screen.getByRole("combobox", { name: t("create.agent") }).focus());
  const press = () => user.keyboard(key === "ctrl" ? "{Control>}{Enter}{/Control}" : "{Enter}");
  await press();
  expect(create).not.toHaveBeenCalled();
  expect(warning()).not.toHaveFocus();
  await press();
  expect(create).toHaveBeenCalledTimes(1);
});

test("resource live region exists empty before alerts and stays after all fields", async () => {
  vi.useFakeTimers();
  const { api } = await open();
  fireEvent.click(screen.getByRole("button", { name: t("create.advanced") }));
  const footer = createButton().closest(".cw-foot")!;
  const region = within(footer as HTMLElement).getByRole("status");
  expect(region).toBeEmptyDOMElement();
  const fields = Array.from(screen.getByRole("dialog").querySelectorAll("input, select, textarea"));
  expect(fields.at(-1)!.compareDocumentPosition(region) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
  api.seed.monitorSnapshots[0]!.alerts = ["high_cpu"];
  await act(async () => { await vi.advanceTimersByTimeAsync(5000); });
  expect(warning()).toBe(region);
  expect(Array.from(screen.getByRole("dialog").querySelectorAll("input, select, textarea"))).toEqual(fields);
  expect(fields.at(-1)!.compareDocumentPosition(region) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
});

test.each(["agent", "ctrl", "button"])("repeated Enter through %s cannot arm or create", async key => {
  const { user, create } = await open(["high_cpu"]);
  const target = key === "agent" ? screen.getByRole("combobox", { name: t("create.agent") }) : createButton();
  const repeat = () => fireEvent.keyDown(target, { key: "Enter", ctrlKey: key === "ctrl", repeat: true });
  expect(repeat()).toBe(false); // suppress native button activation too
  expect(createButton()).toHaveTextContent(t("create.submit"));
  expect(create).not.toHaveBeenCalled();
  await user.click(createButton());
  expect(createButton()).toHaveTextContent(t("vm11.createAnyway"));
  expect(repeat()).toBe(false);
  expect(create).not.toHaveBeenCalled();
});

test("first Create press keeps button focus and changes its label to Vẫn tạo", async () => {
  setLanguage("vi");
  const { user, create } = await open(["high_cpu"]);
  const button = createButton();
  await user.click(button);
  expect(document.activeElement).toBe(button);
  expect(button).toHaveTextContent("Vẫn tạo");
  expect(create).not.toHaveBeenCalled();
});

test("armed Enter plus click while sessionCreate is pending creates exactly once", async () => {
  const { user, create } = await open(["high_cpu"]);
  const session = mkSession();
  let resolve!: (value: typeof session) => void;
  create.mockImplementation(() => new Promise(done => { resolve = done; }));
  await user.click(createButton());
  const button = createButton();
  act(() => {
    fireEvent.keyDown(screen.getByRole("combobox", { name: t("create.agent") }), { key: "Enter" });
    fireEvent.click(button);
  });
  expect(create).toHaveBeenCalledTimes(1);
  expect(button).toBeDisabled();
  await act(async () => { resolve(session); });
  expect(create).toHaveBeenCalledTimes(1);
});

test("Nhóm checked with two presses creates with team true", async () => {
  const { user, create } = await open(["high_cpu"]);
  await user.click(screen.getByRole("checkbox", { name: t("create.team") }));
  await user.click(createButton());
  expect(create).not.toHaveBeenCalled();
  await user.click(createButton());
  expect(create).toHaveBeenCalledTimes(1);
  expect(create).toHaveBeenCalledWith(expect.objectContaining({ team: true }));
});

test("no alert creates in one press", async () => {
  const { user, create } = await open();
  await user.click(createButton());
  expect(create).toHaveBeenCalledTimes(1);
});

test("no snapshot yet creates in one press", async () => {
  const api = new FakeApi();
  vi.spyOn(api, "monitorSnapshot").mockReturnValue(new Promise(() => {}));
  const { user, create } = await open([], api);
  await user.click(createButton());
  expect(create).toHaveBeenCalledTimes(1);
});

test("changing an input keeps confirmation armed", async () => {
  const { user, create } = await open(["high_cpu"]);
  await user.click(createButton());
  expect(create).not.toHaveBeenCalled();
  await user.selectOptions(screen.getByRole("combobox", { name: t("create.agent") }), "codex");
  await user.click(createButton());
  expect(create).toHaveBeenCalledTimes(1);
  expect(create.mock.calls[0]![0].agent).toBe("codex");
});

test("clearing alerts disarms; returning alerts require confirmation again", async () => {
  vi.useFakeTimers();
  const { api, create } = await open(["high_cpu"]);
  fireEvent.click(createButton());
  expect(create).not.toHaveBeenCalled();
  api.seed.monitorSnapshots[0]!.alerts = [];
  await act(async () => { await vi.advanceTimersByTimeAsync(5000); });
  expect(createButton()).toHaveTextContent(t("create.submit"));
  api.seed.monitorSnapshots[0]!.alerts = ["high_cpu"];
  await act(async () => { await vi.advanceTimersByTimeAsync(5000); });
  fireEvent.click(createButton());
  expect(create).not.toHaveBeenCalled();
  api.seed.monitorSnapshots[0]!.alerts = [];
  await act(async () => { await vi.advanceTimersByTimeAsync(5000); });
  await act(async () => { fireEvent.click(createButton()); });
  expect(create).toHaveBeenCalledTimes(1);
});

test("reopening the dialog requires confirmation again", async () => {
  const { user, create } = await open(["high_cpu"]);
  await user.click(createButton());
  expect(create).not.toHaveBeenCalled();
  act(() => useUi.getState().closeCreate());
  await act(async () => useUi.getState().openCreate({ projectId: "a" }));
  await user.click(createButton());
  expect(create).not.toHaveBeenCalled();
});

test.each(["document", "window"])("hidden %s pauses the shared poller; closing dialog leaves only the chip consumer", async kind => {
  vi.useFakeTimers();
  const hidden = vi.spyOn(document, "hidden", "get").mockReturnValue(false);
  const { api, poll, unmount } = await open([], new FakeApi(), true);
  expect(poll).toHaveBeenCalledTimes(1);
  if (kind === "document") {
    hidden.mockReturnValue(true);
    fireEvent(document, new Event("visibilitychange"));
  } else act(() => api.emit("window-visible", false));
  poll.mockClear();
  await act(async () => { await vi.advanceTimersByTimeAsync(15000); });
  expect(poll).not.toHaveBeenCalled();
  if (kind === "document") {
    hidden.mockReturnValue(false);
    fireEvent(document, new Event("visibilitychange"));
  } else act(() => api.emit("window-visible", true));
  await act(async () => {});
  expect(poll).toHaveBeenCalledTimes(1);
  act(() => useUi.getState().closeCreate());
  await act(async () => { await vi.advanceTimersByTimeAsync(5000); });
  expect(poll).toHaveBeenCalledTimes(2);
  unmount();
  await act(async () => { await vi.advanceTimersByTimeAsync(10000); });
  expect(poll).toHaveBeenCalledTimes(2);
});
