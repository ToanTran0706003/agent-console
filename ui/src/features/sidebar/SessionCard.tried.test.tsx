import { act, screen } from "@testing-library/react";
import { beforeEach, expect, it, vi } from "vitest";
import { setLanguage } from "../../i18n";
import { useLedger } from "../../state/ledger";
import { mkSession } from "../../test/factories";
import { renderWithApi } from "../../test/render";
import { SessionCard } from "./SessionCard";

beforeEach(() => setLanguage("en"));
// S-LG-6
it("shows the tried N chip only when N > 0 and only in detailed layout", () => {
  const props = { session: mkSession({ id: "s1", ticket: "TICKET-12" }), onOpen: vi.fn(), onContextMenu: vi.fn() };
  const { rerender } = renderWithApi(<SessionCard {...props} layout="detailed" />);
  expect(screen.queryByText(/^tried /)).not.toBeInTheDocument();
  act(() => useLedger.setState({ badges: { s1: { session_id: "s1", logged: false, not_logged: false, tried: 2 } } }));
  expect(screen.getByText("tried 2")).toBeInTheDocument();
  rerender(<SessionCard {...props} layout="compact" />);
  expect(screen.queryByText("tried 2")).not.toBeInTheDocument();
  rerender(<SessionCard {...props} layout="detailed" />);
  act(() => useLedger.setState({ badges: { s1: { session_id: "s1", logged: false, not_logged: false, tried: 0 } } }));
  expect(screen.queryByText(/^tried /)).not.toBeInTheDocument();
});
