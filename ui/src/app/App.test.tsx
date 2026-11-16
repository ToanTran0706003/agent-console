import { render, screen } from "@testing-library/react";
import { expect, test } from "vitest";
import App from "./App";
import { APP_NAME } from "./constants";

test("renders the product name", () => {
  render(<App />);
  expect(screen.getByText(APP_NAME)).toBeInTheDocument();
});
