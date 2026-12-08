import { act, fireEvent, screen, within } from "@testing-library/react";
import { expect, test } from "vitest";
import { setLanguage } from "../../i18n";
import { FakeApi } from "../../ipc/fake";
import { useSessions } from "../../state/sessions";
import { useTranscript } from "../../state/transcript";
import { renderWithApi } from "../../test/render";
import { GridPane } from "../grid/GridPane";
import { HintLine } from "./HintLine";
import { Transcript } from "./Transcript";

const ENGLISH = /\b(the|is|was|its|it's|could|not|has|have|been|this|that|with|from|your|you|please|failed|stopped|lost|reported|reached|usage|limit|connection|error)\b/i;
const CLI_MISSING = "Không tìm thấy CLI của agent. Hãy cài, hoặc chọn đường dẫn trong Cài đặt > Agent.";

async function renderErrors(message: string) {
  const api = new FakeApi();
  const session = api.sessions.find(s => s.id === "s-a2")!;
  session.state = "error";
  api.seed.transcripts[session.id] = [{ seq: 1, at: "t", event: { type: "error", message } }];
  const peek = await api.sessionPeek(session.id);
  const view = renderWithApi(<>
    <section data-testid="chat-errors"><Transcript sessionId={session.id} /><HintLine sessionId={session.id} /></section>
    <GridPane session={session} peek={peek} selected={false} inputRef={null} onSelect={() => {}} onOpen={() => {}} onAnswer={() => {}} />
  </>, api);
  act(() => {
    useSessions.getState().upsert(session);
    useTranscript.getState().load(session.id, api.seed.transcripts[session.id]!);
  });
  return view;
}

function expectVietnameseProse() {
  const prose = document.body.cloneNode(true) as HTMLElement;
  prose.querySelectorAll('[translate="no"]').forEach(detail => detail.remove());
  expect(prose.textContent).not.toMatch(ENGLISH);
}

// S-CH-8, S-SV-3: C5 keeps CLI/OS output apart from translated UI prose on every agent-error surface.
test.each([
  "API Error: Connection error.",
  'API Error: 529 {"type":"error","error":{"type":"overloaded_error","message":"Overloaded"}}',
  "Claude AI usage limit reached|1760000000",
  "error_during_execution",
  "stream disconnected before completion: error sending request for url (https://chatgpt.com/backend-api/codex/responses)",
  "git: fatal: not a git repository (or any of the parent directories): .git",
  "could not start claude: program not found",
  "notice.cli_missing",
])("vi agent error separates title and machine detail: %s", async message => {
  setLanguage("vi");
  const { container } = await renderErrors(message);
  const title = message === "notice.cli_missing" ? CLI_MISSING : "Agent gặp lỗi";
  const transcript = screen.getByTestId("transcript");
  expect(within(transcript).getByText(title, { exact: true })).toBeInTheDocument();
  expect(container.querySelector(".cstate")).toHaveTextContent(`${title} · Gửi tin nhắn để thử lại`);
  const line = screen.getByRole("group", { name: "Báo cáo doanh thu" }).querySelector(".gp-err")!;
  expect(line.textContent).toBe(title);

  if (message === "notice.cli_missing") {
    expect(transcript.querySelector('[translate="no"]')).toBeNull();
    fireEvent.pointerEnter(line.parentElement!);
    expect(screen.queryByRole("tooltip")).toBeNull();
  } else {
    const detail = within(transcript).getByText(message, { exact: true });
    expect(detail).toHaveAttribute("translate", "no");
    expect(detail).toHaveClass("raw-detail");
    expect(container.querySelector(".cstate")).not.toHaveTextContent(message);
    expectVietnameseProse();
    fireEvent.pointerEnter(line.parentElement!);
    const tooltip = await screen.findByRole("tooltip");
    const raw = within(tooltip).getByText(message, { exact: true });
    expect(raw).toHaveAttribute("translate", "no");
    expect(raw).toHaveClass("raw-detail");
    for (const match of screen.getAllByText(message, { exact: true })) {
      expect(match.closest('[translate="no"]')).not.toBeNull();
    }
  }
  expectVietnameseProse();
});

// S-CH-8, S-SV-3
test.each(["", " \r\n\t "])("empty raw agent error has a title without a detail: %j", async message => {
  setLanguage("vi");
  const { container } = await renderErrors(message);
  expect(within(screen.getByTestId("transcript")).getByText("Agent gặp lỗi")).toBeInTheDocument();
  expect(container.querySelector(".cstate")).toHaveTextContent("Agent gặp lỗi · Gửi tin nhắn để thử lại");
  expect(screen.getByRole("group").querySelector(".gp-err")).toHaveTextContent("Agent gặp lỗi");
  expect(container.querySelector('[translate="no"]')).toBeNull();
  expectVietnameseProse();
});

// S-CH-8
test("raw agent details are trimmed without changing their contents", async () => {
  setLanguage("vi");
  await renderErrors(" \r\nAPI Error: Connection error.\n\t");
  expect(screen.getByTestId("transcript").querySelector('[translate="no"]')?.textContent).toBe("API Error: Connection error.");
});

// S-CH-8
test("en agent error uses the translated retry hint", async () => {
  setLanguage("en");
  const { container } = await renderErrors("API Error: Connection error.");
  expect(container.querySelector(".cstate")).toHaveTextContent("The agent hit an error · Send a message to retry");
});
