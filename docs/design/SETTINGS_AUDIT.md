# Settings consistency audit (18/11/2026)

Every Settings pane checked against the consistency contract C1–C10 (`DESIGN_SYSTEM.md` §0.1) and against the other panes. The checks covered row anatomy, control widths, descriptions, units, disclosure style, empty states, buttons, read-only values, and vi/en copy. Each pane was checked in light and dark, at 1440×900 and 960×600.

## Method

- Main is at `5eea991`, running in the browser shell with the fake API (`npm run dev`, port 5311).
- **Measurements.** Two Playwright probes walked every nav item, opened every collapsed disclosure, and measured:
  - each `[data-settings-row]`: label, description, control-column width, and each control's tag, class and box;
  - descriptions cut by `text-overflow`;
  - empty states, buttons outside rows, disclosures and badges;
  - the computed font, colour and padding of each empty state and disclosure.
- **Copy.** The probe read the rendered copy in vi and en and checked it for English words in vi, missing final periods, and punctuation on labels.
- **Screenshots.** There is one full-height shot per pane: `audit/before-sa-NN-<pane>-<theme>-<width>.png`, covering 18 panes × light/dark × 1440/960. Every disclosure is open in these shots. Projects B and C have the same layout as Project A and are not shot.

## Per pane

`ok` = no finding. A number refers to a finding below.

| Pane | Rows (with description) | C1 | C2 one shape | C4 one edge | C5 language | C7 one component | Findings |
|---|---|---|---|---|---|---|---|
| Bắt đầu (setup guide) | own layout (wide checklist, as the reference app) | ok | ok | ok | ok | ok | – |
| Agent | 17 (17) | ok | 8 | ok | ok | ok | 1, 2, 8 |
| Tài khoản | 2 (2) + account cards | ok | ok | ok | 13 | ok | 13 |
| Chung | 4 (4) | ok | ok | ok | 12 | ok | 12 |
| Dọn dẹp worktree | 6 (5) | ok | 6 | ok | ok | ok | 6 |
| Git | 15 (15) | ok | ok | 4 | ok | ok | 4 |
| Lệnh nhanh | 3 (3) | ok | 6 | ok | ok | 6 | 1, 6, 9 |
| Tìm kiếm phiên agent | 3 (3) | ok | ok | 4 | ok | ok | 4 |
| Terminal | 50 (28; the 22 colour rows have none) | ok | 3, 6 | 3 | ok | 4 | 1, 2, 3, 4, 6 |
| Giao diện | 10 (10) | ok | ok | ok | ok | ok | 1, 14 |
| Trò chuyện | 9 (9) | ok | ok | ok | ok | ok | – |
| Thông báo | 5 (5) | ok | 5 | ok | ok | ok | 5, 9 |
| Phím tắt | 1 (1) + tables | ok | ok | 10 | ok | ok | 10 |
| Thống kê và sử dụng | 2 (2) | ok | 6 | ok | ok | 6 | 6 |
| Nâng cao | 2 (2) | ok | ok | ok | ok | ok | 1, 2 |
| Máy chủ | 2 (0) | ok | 5 | ok | 13 | 11 | 5, 11, 13 |
| Giới thiệu | 7 (0) | ok | 5, 7 | 7 | ok | ok | 5, 7 |
| Project A/B/C | 14 (14) | ok | 5 | ok | ok | ok | 1, 5 |

C3 holds everywhere: `scale.test.ts` passes, and every stylesheet carries the marker. C6 holds: no control shows "—" or "?" as a value. C8 holds: the destructive actions, such as removing an account or clearing search data, use the same shape with a danger icon. C9 was swept in UI_AUDIT_2 and not re-run. C10 is covered by the shots listed above.

## Findings, ranked

1. **The control column has two widths at 960 (C2, C4).**
   - At 1440, every pane uses a 280 px control column.
   - At 960, the primitive's media query narrows it to 240 px. But Terminal, Giao diện, Lệnh nhanh, the project panes, the launch-environment rows of Agent and the Network rows of Nâng cao still measure 280. Their pane CSS declares `.settings-control { width: 280px }` again: `terminal-settings.css`, `appearance.css`, `projects.css`, `quick-commands.css`.
   - As a result, the label column wraps at a different x on each pane.
   - **Fix:** delete those overrides. `settings.css` owns the width.
2. **Descriptions are cut off with an ellipsis and no tooltip (C4, information loss).**
   - At 1440, 4 rows lose their text; at 960, 16 rows do. For example, "Mỗi dòng một KEY=VALUE; Shift+Enter để xuống dòng. Áp dụng t…" and "Giới hạn terminal chạy đồng thời. Áp dụng từ lần mở terminal tiếp t…".
   - The affected rows are on Terminal, Agent (Môi trường khởi chạy) and Nâng cao. Every other pane wraps its descriptions.
   - **Cause:** `terminal-settings.css` sets the descriptions to `white-space: nowrap; text-overflow: ellipsis`.
   - **Fix:** delete that rule.
3. **The colour fields are 255 px bars (C2, C3).**
   - `.settings-color { width: 40px }` never applies. `base.css` re-imports `primitives.css` after the feature sheets, so `.input { width: 100% }` wins at equal specificity.
   - Each of the 22 Terminal colour overrides renders as a full-width swatch bar above its hex field, in a stacked label-above layout. The colour block is about 1,500 px tall.
   - The reference app's ColorField is a swatch and a hex field on one line.
   - **Fix:**
     - make the selector specific enough to win;
     - make each colour cell a normal row: name on the left, swatch and hex field on the right, two columns.
   - `.settings-number { width: 96px }` is dead code for the same reason. Number fields fill the column on every pane, which is consistent, so the width stays as it is.
4. **There are two disclosure patterns, and the shared one is off the label edge (C4, C7).**
   - The Disclosure primitive ("Nâng cao" on Git and Tìm kiếm phiên agent) is a padded ghost button 36 px high. Its title text sits 37 px inside the row-label edge, at x 554 against 517.
   - Terminal's "Màu tuỳ chỉnh" uses a different disclosure: a ghost `btn-sm` "Chỉnh màu" inside the control column, x 915, left-aligned there.
   - The reference app's SettingsGroupDisclosure puts the chevron on the label edge, has a taller hit area and uses semibold text.
   - **Fix:**
     - restyle the primitive to that anatomy;
     - build the Terminal colours on the primitive.
5. **Row actions come in two sizes (C2).**
   - Most row and heading actions are `btn-outline btn-sm`, 32 px high: Đặt lại, Dò lại, Thêm tài khoản, Xem lại worktree, Thêm lệnh, Mở bảng lệnh, Xoá, Lưu.
   - These are `btn-outline` at 36 px: Thông báo "Gửi thông báo thử", Máy chủ "Phát hiện", Giới thiệu "Mở thư mục" and "Mở thư mục nhật ký", and the project "Đặt lại mẫu mặc định" button (Project C, ledger on).
   - **Fix:** give them `btn-sm`. Dialog footers keep 36 px.
6. **There are five empty-state treatments (C2, C7).**

   | Pane | Treatment |
   |---|---|
   | Chung (apps) | muted 12/16 line inside its row |
   | Dọn dẹp worktree (history) | its own card, muted line, 16 px padding |
   | Lệnh nhanh | its own card, but the line is in **monospace**, because `.quick-list .settings-description` styles every description in the list, including the empty one |
   | Terminal (running terminals) | an empty table header row ("Tên PID Bắt đầu Thao tác") above the line, and the pane description repeated inside the card |
   | Thống kê và sử dụng | outside any card: a 15 px heading, a description and two buttons ("Bật Claude", "Bật Codex") that repeat the two switches just above them |

   **Fix:** one empty line for an empty list (`.settings-empty`: muted 12/16 sans, 16 px block padding) inside the list's card. Drop the empty table header and the duplicate buttons.
7. **About has its own anatomy (C2, C4, house rule).**
   - None of its 7 rows has a description. The Agent pane shows the same Claude Code and Codex versions as described rows ("Phiên bản Claude Code CLI được tìm thấy trên máy.").
   - The two read-only path fields have different widths, 161 and 109 px, because their buttons are labelled differently ("Mở thư mục" and "Mở thư mục nhật ký").
   - Both fields clip the path with no ellipsis.
   - **Fix:**
     - add one-line descriptions, reusing the Agent keys for Claude Code and Codex;
     - use one short visible label, "Mở", and name the folder in the accessible name ("Mở thư mục dữ liệu", "Mở thư mục nhật ký"); the two fields are then equal;
     - use `btn-sm` (finding 5).
8. **Read-only values sit at two places (C2).** Agent › Đã cài đặt left-aligns the versions in the control column, while About right-aligns the same values. **Fix:** right-align them, as About does, because every control is right-anchored.
9. **Rows repeat their own button.**
   - Lệnh nhanh: the row "Thêm lệnh" holds the button "Thêm lệnh".
   - Thông báo: the row "Gửi thông báo thử" holds the button "Gửi thông báo thử".
   - Máy chủ: the row "Phát hiện" holds the button "Phát hiện".
   - Elsewhere a list action lives in its group heading, for example Agent "Dò lại", Tài khoản "Thêm tài khoản" and Terminal "Làm mới danh sách".
   - **Fix:** move "Thêm lệnh" to the "Lệnh đã lưu" heading, and host detection to the Máy chủ heading as "Dò lại", the label Agent uses for the same action.
   - The test-notification row keeps "Gửi thông báo thử". The reference app labels the row and its button the same way (notifications.10), so only the button size changes (finding 5).
10. **Shortcut keys sit in two columns (C4).**
    - Fixed shortcuts (Gửi / xếp tin nhắn chờ, Chen vào lượt đang chạy) push their key box to the right edge, at x 1343–1483. Editable ones place it before "Đổi", at x 1177–1317.
    - **Cause:** `.shortcuts-controls` is `justify-content: flex-end`.
    - **Fix:** use `flex-start`. The narrow layout already does this.
11. **Máy chủ breaks the row anatomy (C7).**
    - A single row "Máy chủ", with no description, holds the whole host list in its control column.
    - Each state is plain text ("Đã bật") or an em-dash phrase ("Đã phát hiện — chưa hỗ trợ").
    - **Fix:** one row per host. The label is the host name, the description is its kind (Máy cục bộ / WSL), and the state is an outline badge, like the account rows. "Dò lại" goes in the group heading.
12. **Units and copy in Chung (C5).**
    - "Thời gian chờ cấp quyền (phút)" puts the unit in the label, while Terminal and Trò chuyện show units inside the field ("px").
    - "Hỏi trước khi Cho ngủ dừng một agent đang giữa lượt." capitalises "Cho" in mid-sentence. The en version, "Ask before Sleep stops an agent in the middle of a turn.", has the same problem.
    - **Fix:** a "phút"/"min" suffix in the field and a plain sentence.
13. **Copy details (C5).**
    - Tài khoản: the "Dùng tài khoản đã đăng nhập sẵn" description has no final period in vi or en.
    - Máy chủ: "Đã phát hiện — chưa hỗ trợ" uses an em dash, where other panes separate parts with " · " or a comma.
14. **An orphan card.** On Giao diện, "Phông chữ giao diện" sits alone in an untitled card between the theme/language/scale card and "Thanh bên". **Fix:** merge it into the first card.

## Kept as is (checked, deliberate)

- **The branch-name template has two editors in Git:** the "Nâng cao" disclosure under auto-rename, and the "Tên nhánh" recipe. The reference app does the same, because git.6b and git.8 both write `sourceControlAi.actions.branchName`. Both read the saved value.
- **Number fields fill the column on every pane.** This is consistent. The reference app uses a narrower fixed width, which is a possible later decision, not a consistency defect.
- **Three-option segmented controls split by label length**, for example "Theo hệ thống | Sáng | Tối". `flex: 1` with a long label does this, and every two-option control is even.
- **Untitled first groups** (Agent, Tài khoản, Chung, Dọn dẹp, Thông báo …) are the pane's main switches, as in the reference app.
- **Accounts uses two badge styles:** "Đang dùng" is outline and "Liên kết" is secondary. These are two states in the same pill shape.
- **Bắt đầu** uses the reference app's wide checklist layout.

## Packages

| Package | Owner | Findings | Files |
|---|---|---|---|
| SA-1 `ui/settings-audit` | UI lead | 1 (non-terminal panes), 5, 6 (except Terminal), 7, 8, 9, 10, 11, 12, 13, 14 | settings.css (`.settings-empty`), primitives.css, appearance, projects, quick-commands, agents.css, about, notifications, stats, cleanup, shortcuts.css, hosts, general, i18n a/e/n/q/w0 |
| SA-2 `ui/settings-audit-b` | Codex, reviewed by the lead | 1–4 for Terminal, the Disclosure primitive, 6 for Terminal | Disclosure.tsx, `.settings-disclosure*` and `.settings-color` in settings.css, terminal/* |

## Result (18/11/2026, SA-1 and SA-2 merged)

Same probes, panes, themes and widths as the Method section, run on `ui/settings-audit` (port 5312). Shots: `audit/after-sa-NN-<pane>-<theme>-<width>.png`, 72 files matching the before set.

| Check | Before | After |
|---|---|---|
| Descriptions cut with an ellipsis | 4 at 1440, 16 at 960 | 0 and 0 |
| Rows whose control is wider than the 240 px column at 960 | 123 | 3, Git's three template editors (full width by design) |
| Row and heading actions at 36 px | 5 | 0 |
| Disclosures | two patterns; title at x 554 against the 517 label edge; "Chỉnh màu" at x 915 | one pattern, 3 toggles; chevron on the label edge (x 517 at 1440, 325 at 960), 44 px high |
| Empty lists | five treatments | Dọn dẹp, Lệnh nhanh, Terminal, Thống kê: one `.settings-empty` line (muted 12/16, 16 px padding) inside the list's card |
| Terminal colour overrides | 255 px swatch bars, label above | 22 rows: name left, 40 px swatch (4 px padding, the reference app `p-1`) and 96 px hex field right; two columns at 1440, one at 960 |
| Terminal pane, every disclosure open, 1440 | 4,387 px tall | 3,598 px |

- No pane stylesheet sets the control column any more. The colour cells use the primitive column too (52 % of a 313 px cell at 1440).
- Chung's "Chưa thêm ứng dụng nào…" stays a muted line inside its row. It explains that row's default; it is not a list.
- `SettingsConsistency.test.tsx` locks findings 1, 2, 5–8 and 10–14 on every pane. `TerminalSettings.test.tsx` and `primitives.test.tsx` lock findings 3, 4 and the Terminal half of 6.
