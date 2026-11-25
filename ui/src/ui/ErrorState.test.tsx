import { act, screen, within } from "@testing-library/react";
import { expect, it, vi } from "vitest";
import { setLanguage } from "../i18n";
import { renderWithApi } from "../test/render";
import { ErrorMessage, ErrorState } from "./ErrorState";
import { flash, Flash } from "./flash";

// S-GL-13
it.each(["inline", "toast"])("copies the title, code and detail from the %s error", async target => {
  setLanguage("en");
  const error = { code: "project_name_taken", title: "Project name taken", detail: "Example" } as const;
  const { user } = renderWithApi(target === "inline" ? <ErrorMessage error={error} /> : <Flash />);
  if (target === "toast") act(() => flash(error, { kind: "error" }));
  await user.click(screen.getByRole("button", { name: "Copy details" }));
  expect(await navigator.clipboard.readText()).toBe("Project name taken\n\n[project_name_taken] Example");
});

it("S-GL-12 shows the title and raw diagnostics, and copies them with confirmation", async () => {
  setLanguage("vi");
  const title = "Không tải được danh sách tệp";
  const detail = "Access denied\n  cause: path not found";
  const { user } = renderWithApi(<><ErrorState error={{ code: null, title, detail }} /><Flash /></>);
  const copy = vi.spyOn(navigator.clipboard, "writeText").mockResolvedValue();
  const alert = within(screen.getByRole("alert"));
  expect(alert.getByRole("heading", { name: title })).toBeInTheDocument();
  await user.click(alert.getByText("Chi tiết", { selector: "summary" }));
  const raw = alert.getByText(/Access denied/);
  expect(raw).toBeVisible();
  expect(raw).toHaveClass("raw-detail");
  expect(raw).toHaveAttribute("translate", "no");
  expect(raw.textContent).toBe(detail);
  expect(alert.queryByRole("button", { name: "Thử lại" })).toBeNull();
  await user.click(alert.getByRole("button", { name: "Sao chép chi tiết" }));
  expect(copy).toHaveBeenCalledWith(`${title}\n\n${detail}`);
  expect(await screen.findByRole("status")).toHaveTextContent("Đã sao chép chi tiết");
});

it("S-GL-12 retries and can copy a title without diagnostics", async () => {
  setLanguage("en");
  const onRetry = vi.fn();
  const { user } = renderWithApi(<ErrorState error={{ code: null, title: "Could not load changes", detail: "" }} onRetry={onRetry} />);
  const copy = vi.spyOn(navigator.clipboard, "writeText").mockResolvedValue();
  await user.click(screen.getByRole("button", { name: "Try again" }));
  expect(onRetry).toHaveBeenCalledOnce();
  await user.click(screen.getByRole("button", { name: "Copy details" }));
  expect(copy).toHaveBeenCalledWith("Could not load changes");
});
