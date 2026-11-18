import { screen, within } from "@testing-library/react";
import { expect, it, vi } from "vitest";
import { setLanguage } from "../i18n";
import { renderWithApi } from "../test/render";
import { ErrorState } from "./ErrorState";
import { Flash } from "./flash";

it("S-GL-12 shows the title and raw diagnostics, and copies them with confirmation", async () => {
  setLanguage("vi");
  const title = "Không tải được danh sách tệp";
  const detail = "Access denied\n  cause: path not found";
  const { user } = renderWithApi(<><ErrorState title={title} detail={detail} /><Flash /></>);
  const copy = vi.spyOn(navigator.clipboard, "writeText").mockResolvedValue();
  const alert = within(screen.getByRole("alert"));
  expect(alert.getByRole("heading", { name: title })).toBeInTheDocument();
  const raw = alert.getByText(/Access denied/);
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
  const { user } = renderWithApi(<ErrorState title="Could not load changes" onRetry={onRetry} />);
  const copy = vi.spyOn(navigator.clipboard, "writeText").mockResolvedValue();
  await user.click(screen.getByRole("button", { name: "Try again" }));
  expect(onRetry).toHaveBeenCalledOnce();
  await user.click(screen.getByRole("button", { name: "Copy details" }));
  expect(copy).toHaveBeenCalledWith("Could not load changes");
});
