import "@testing-library/jest-dom/vitest";
import { cleanup } from "@testing-library/react";
import { afterEach } from "vitest";

// `globals: false` turns off Testing Library's automatic cleanup, so do it here.
afterEach(() => cleanup());
