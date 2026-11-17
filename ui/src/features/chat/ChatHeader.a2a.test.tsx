import { screen } from "@testing-library/react";
import { expect, test } from "vitest";
import { renderWithApi } from "../../test/render";
import { mkSession } from "../../test/factories";
import { ChatHeader } from "./ChatHeader";

// S-CH-1
test.each(["error", "exited", "sleeping"] as const)("%s uses its own label and preserves wake", async state => {
  const { api, user } = renderWithApi(<ChatHeader session={mkSession({ id: "s-run", state })} />);
  const action = screen.getByRole("button", { name: state === "sleeping" ? "Đánh thức" : "Khởi động lại" });
  expect(action.querySelector("svg g")?.innerHTML).toContain(state === "sleeping" ? "M6 3l14 9-14 9z" : "M3 12a9");
  await user.click(action);
  expect(api.calls).toContainEqual({ name: "sessionWake", args: ["s-run"] });
});
