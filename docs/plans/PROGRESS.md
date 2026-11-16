# Tiến độ triển khai — bàn giao để làm tiếp

Cập nhật 16/11/2026, tối. Trạng thái: **tạm dừng theo lệnh user**. Mọi thứ đã nằm trên `main` và đã push.

## Đã xong (đã review, CEO chạy lại `npm run check` trên `main`: exit 0)

| Task | Ai làm | Ghi chú |
|---|---|---|
| M0-T01..T08 | Sonnet 5.5 (max) | Xem các dòng `> DEVIATION` dưới từng task trong `M0-foundation.md`. Quan trọng: `ui/src/ui/flash.tsx` là MỘT file (không có `Flash.tsx`); import `"../ui/flash"`. `useUi.reset()` giữ theme/ngôn ngữ. |
| M1-T01..T02 | Codex gpt-6.1-sol (high) | git module, quét thư mục |
| M2-T01..T03 | Codex | tên/slug, worktree, máy trạng thái phiên, `AgentEvent`. `BranchPrefix` đã có sẵn (M1-T03 đừng thêm lại) |
| M3-T01 | Codex | `PtyManager` (portable-pty 0.9) |
| M4-T01 | Sonnet | 8 fixture mới + `tools/record-fixture.mjs`. Các mâu thuẫn với plan được ghi `> NOTE` dưới M4-T03, M4-T06, M5-T01 — đọc trước khi làm các task đó |

## Làm tiếp theo thứ tự này

1. **M1-T03..T08** (đụng `ui/src/ipc/*`, `src-tauri`): làm tuần tự, một người. Sau đó M2-T04..T09.
2. **M4-T03 + M5-T01** (bộ phân tích giao thức, lõi thuần): giao Codex được ngay, song song với bước 1 — phiếu sẵn ở hồ sơ CEO `briefs/parsers.md` (lần trước BLOCKED đúng vì thiếu fixture, nay đã có).
3. Rồi M3-T02.. (sau M2-T04), M4, M6 theo `ROADMAP.md`.

## Cách chạy (đã kiểm trên máy này)

- Codex: `python ~/.claude/skills/engineering-org/scripts/codex_worker.py --repo <worktree> --brief <phiếu> --out-dir <hồ sơ>/work --role dev --model gpt-6.1-sol --effort high --win-sandbox unelevated --allow <file,...>`.
  - Bắt buộc `--win-sandbox unelevated` (elevated hỏng ở thư mục mới).
  - Sandbox không có mạng: thêm/fetch dependency trước (`cargo add` + `cargo fetch`).
  - Test git clone / taskkill fail trong sandbox — chạy lại ngoài sandbox rồi commit thay Codex (sandbox không commit được).
- Sonnet: task cần mạng, giao diện (chụp màn hình), CLI thật.
- Song song theo file: lõi Rust ở worktree `../agent-console-wt/m1-core` (nhánh `m1/core`), UI ở repo chính.
- Hồ sơ CEO: `~/.claude/dossiers/agent-console/2026-11-16-implement/` (`status.md`, `briefs/`, `work/`).
