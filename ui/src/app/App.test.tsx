import { screen } from "@testing-library/react";
import { expect, test } from "vitest";
import App from "./App";
import { APP_NAME } from "./constants";
import { renderWithApi } from "../test/render";

// S-GL-3
test("renders the product name", async () => {
  renderWithApi(<App />);
  // the shell appears once the settings have loaded
  expect(await screen.findByText(APP_NAME)).toBeInTheDocument();
});
