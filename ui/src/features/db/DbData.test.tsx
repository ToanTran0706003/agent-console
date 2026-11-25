import { fireEvent, screen, waitFor, within } from "@testing-library/react";
import { expect, test } from "vitest";
import { renderWithApi } from "../../test/render";
import { FakeApi } from "../../ipc/fake";
import { DbData } from "./DbData";

// S-DB-12
test("exports_applied_filter_and_sort_without_unapplied_draft", async () => {
  const api = new FakeApi();
  const location = { database: "banhang", schema: "public", object: { name: "don_hang", kind: "table" as const, signature: null, row_estimate: null } };
  renderWithApi(<DbData tabId="data-export" connectionId="db-production" location={location} label="don_hang" active />, api);
  await screen.findByRole("grid");
  const filter = screen.getByRole("textbox", { name: "Bộ lọc WHERE" });
  fireEvent.change(filter, { target: { value: "id > 10" } });
  fireEvent.keyDown(filter, { key: "Enter" });
  await waitFor(() => expect(api.calls.filter(call => call.name === "dbRun").at(-1)?.args[3]).toContain("WHERE id > 10"));
  const sort = within(screen.getByRole("grid")).getByRole("button", { name: /id/ });
  await waitFor(() => expect(sort).toBeEnabled()); fireEvent.click(sort);
  await waitFor(() => expect(api.calls.filter(call => call.name === "dbRun").at(-1)?.args[3]).toContain('ORDER BY "id" ASC'));
  fireEvent.change(filter, { target: { value: "id > 999" } });
  const button = await screen.findByRole("button", { name: "Xuất…" });
  await waitFor(() => expect(button).toBeEnabled()); fireEvent.click(button);
  api.nextPickedSavePath = "C:\\rows.csv";
  fireEvent.click(screen.getByRole("button", { name: "Chọn nơi lưu và xuất" }));
  await waitFor(() => expect(api.calls.find(call => call.name === "dbExport")?.args).toEqual([
    "data-export", "db-production", "banhang", 'SELECT * FROM "public"."don_hang" WHERE id > 10\nORDER BY "id" ASC', "csv", "C:\\rows.csv",
  ]));
});
