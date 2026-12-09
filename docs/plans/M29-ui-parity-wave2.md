# M29 — The UI on par with the reference app, wave 2

> **Status:** Approved by the CEO on 08/12/2026; the owner answered the owner questions the same evening. Ships after
> 0.3.0: tasks merge into main only after the 0.3.0 tag commit is written down. The owner said the UI "is very bad" next
> to the reference app. Wave 1 (`M28-ui-parity.md`, T01–T11) is merged. This plan covers what is left: the M28 "Later"
> list and every gap of the five code comparisons that wave 1 did not close.

**Source:** the five code comparisons of 08/12/2026 (composer; shell, tabs and sidebar; transcript and team; split view,
terminal and other screens; visual system), each gap checked again on `main` 1ff6542d, on our side and in the reference
app's source (tag v1.4.295). The full list, with the status of every gap, is the **Gap list** at the end of this plan.
Screenshots of today's UI were taken on fake data at 1536×816 CSS px, DPR 1.25, light and dark; what they show is in
"What a user sees today".

## Goal

Termplex looks and behaves at least as well as the reference app on the screens wave 1 did not reach:
- errors, messages, code and the composer in a chat;
- toasts, the status bar, the home screen, Settings, the sidebar and the title bar;
- the diff page, the Changes panel, the terminal and Split view;
- the shared controls: one Select for every list, switches, sliders, scrollbars, spinners, popovers, icons and the grey
  levels.

Termplex keeps its own palette, type and identity, and colour still marks state only (cyan only for the primary action,
selection and focus). It takes the reference app's behaviour, layout, sizes, states and motion, and writes all of its own
code.

**Not in this plan** (M27, `M27-worktree-workspace.md`, covers it): the tab model, terminal tabs (M27-T01, T02), the
"+" new-tab menu (T03), several agents in one worktree (T05, T06), the main checkout as a workspace (T07), the shell
choice (T08), and the sidebar's card-per-worktree structure (cards, agent rows, home card: T13–T17). The tab strip's own
leftovers from the M28-T11 review (scroll thumb, docking the selected tab, the drag model, the hover card, status-coloured
diff names) go with M27's tab work (M27-T02, T03); renaming a tab is in M27's "Later" list. Sidebar polish that keeps
today's card structure is here (M29-T15); it says what M27 changes.

## What a user sees today (main 1ff6542d, fake data, 1536×816)

- **Chat.** A failed turn is a small centred red line, "Agent gặp lỗi", with the raw CLI text always printed under it;
  Restart sits in an 11 px grey line above the message box that looks like every other hint. Replies have no copy button
  and no time; a long prompt never folds; the user bubble is a pill with no border. Code blocks show the language in mono
  and two always-visible text buttons ("Mở trong Cơ sở dữ liệu", "Sao chép"); long lines cannot wrap. There is no
  scrollbar, and the wheel over the empty side margins does not scroll. "Thay đổi trong lượt" prints every changed file
  with its whole diff open. Sub-agents are bordered cards. The cyan Stop button is the brightest thing on the screen; the
  permission mode is an unnamed shield; focus draws a cyan halo.
- **Shell.** A toast covers the right end of the status bar, where "3 cần bạn" lives, and has no ✕. The status bar is a
  row of boxed cells. The home screen says "Sẵn sàng cho phiên làm việc mới" while three agents wait, with a Ctrl+N key cap
  floating under its button. Settings takes the whole window: its own ✕ sits about 180 px from the window's ✕, and every
  control sits in a fixed 270 px column, so switches float far from their labels. The sidebar draws sleeping and exited
  sessions as loudly as running ones, shows each project's total instead of what waits, and spends three 28 px rows at the
  bottom (Setup guide, Settings, Collapse) although Collapse is also at the top.
- **Work views.** The diff page starts with four raw git lines (`diff --git`, `index`, `---`, `+++`) and has no way to
  the next file or hunk and no Stage. The Changes groups are a label and a count, with no Stage all and no collapse; the
  commit box is three fixed rows. The terminal's find field is 128 px with no case or pattern switch, a right-click does
  nothing unless "right-click pastes" is on, and an exited program shows nothing over the terminal. Split view panes show
  a clock time ("17:40") with no date, the waiting panes do not stand out, and "Trả lời…" floats as loose text.
- **Controls.** The New session dialog is about 760 of 816 px tall and opens Windows' own lists for project, repo, host and
  agent. 34 such native lists live in 20 files (this dialog, Settings, Database). The switch's off track is as loud as its on track.

## Global constraints

- Every task follows AGENTS.md: test first; every string through `t()` in vi and en; generated bindings only; no
  `@tauri-apps/api` outside `ui/src/ipc/tauri.ts`; every new command has a FakeApi.
- **RED tests** fail before the code exists, for the reason the step states. **Kept green** tests guard behaviour that
  works today; they pass before and after, and are written first all the same.
- **No new dependency**, except in M29-T39 (code colouring, owner-approved 08/12/2026): only T39 adds dependencies, exactly
  the packages it lists, with their rows in ARCHITECTURE §1.
- When a task changes a SPEC requirement, the new wording lands in the same commit, `TRACEABILITY.md` lists the new tests,
  and `node scripts/traceability.mjs --check` passes.
- **Shared files:** `docs/product/SPEC.md`, `docs/product/TRACEABILITY.md`, `docs/plans/ROADMAP.md`, this plan,
  `docs/design/DESIGN_SYSTEM.md`, `docs/design/DESIGN.md`, `ui/src/i18n/{vi,en}.ts`, `ui/src/ui/Icon.tsx` (new `PATHS`
  entries only), the generated bindings and `ui/src/ipc/{api,fake,tauri}.ts` (additions only). Several tasks touch them:
  merge `main` in before review. Every other product file belongs to one task, or to tasks that depend on each other in a
  chain (written under **Depends**).
- **M27 shares these files:** `ui/src/features/sidebar/**` (M27-T04, T06, T12–T17), `ui/src/features/tabs/**` (T02, T03,
  T06–T08), `ui/src/app/{TitleBar.tsx, titlebar.css}` (T03), `ui/src/state/{tabs,ui}.ts` (T02, T03),
  `ui/src/features/palette/{Palette.tsx, search.ts}` (T03, T18), `ui/src/features/settings/panes/terminal/index.tsx` (T02,
  T08), `ui/src/features/chat/ChatView.tsx` and `ui/src/app/App.tsx` (T02). M27-T01…T06 ship before 0.3.0 and M29 merges
  after it, so those are in `main` first. An M29 task that lists one of these files says what M27 changes there. M29-T15
  waits for M27-T13…T17; the others merge `main` first when an M27 task got there first.
- Each task is checked by eye on fake data (`npm --prefix ui run dev`) at the laptop size **1536×816 CSS px, DPR 1.25**,
  light and dark, plus 960×816 when it changes layout. Before and after screenshots go in the PR.
- A task does not restyle a shared primitive from a feature stylesheet. When it needs a new look of a primitive, it adds a
  named variant to the primitive, and only if the primitive's file is in its list.

## Review focus

- What the user sees at 1536×816, compared with the reference app's behaviour (its code is the reference; it is never run).
- Nothing that worked is lost: keyboard access, screen-reader names, focus return, IME, the "Cần bạn" flow, the A/D keys
  and the risky-command guard, reduced motion and forced colours.
- Contrast stays at 4.5:1 for text and 3:1 for marks on every surface (S-GL-9, `ui/src/a11y.test.tsx`).
- Tests that moved off native `<select>` still test behaviour (what is picked and saved), not markup.
- The R tasks (T32–T34) record or reuse protocol fixtures and keep the core free of tauri.

## Tasks

Ordered by how much a user notices them. (U) = UI, (R) = Rust core, (R+U) = both.

### Task M29-T01 (U): Errors look like errors

**Size:** S–M. **Depends:** none.
**Files:** `ui/src/features/chat/{ErrorRow.tsx (new), ErrorRow.test.tsx (new), Transcript.tsx (the error case only),
HintLine.tsx, HintLine.test.tsx (new), chat.css, composer.css}`, i18n, SPEC S-CH-8, TRACEABILITY, this plan, ROADMAP.

Today: `features/chat/Transcript.tsx:51-59,91-95` draws an error as a centred 11 px red line with the raw CLI text always
under it (`chat.css:616-640`). `HintLine.tsx:27-33` drops its `tone`, so a failure, a permission and a working hint all
look the same (`composer.css:132-137`). Reference: `native-chat/messages/notices/NativeChatNoticeRow.tsx:286-330` (a
left-aligned box with an icon; the raw text behind "Details"; muted once a later turn succeeds) and
`native-chat/composer/controls/NativeChatComposerNotices.tsx:22-30,94-157` (bordered notices above the box, errors first).

**Interfaces:**
```ts
// ui/src/features/chat/ErrorRow.tsx
export function ErrorRow(props: { message: string; settled: boolean }): JSX.Element;
/** Indexes of error blocks that a later finished turn without error has settled. */
export function settledErrors(blocks: Block[]): Set<number>;
// HintLine.tsx: Hint keeps its tone
function Hint(props: { tone: "work" | "attention" | "fail"; children: ReactNode }): JSX.Element; // renders data-tone
```
i18n: `chat.error.details` "Chi tiết" / "Details".

- [ ] The error row is left-aligned in the column: a 16 px `alert` icon, the title (`agentError`) in `--destructive-text`
  14/20, a 1 px `--border`, radius 8, padding 12. The raw text sits behind a `<details>` "Chi tiết", in mono, with the
  existing `CopyErrorDetails`. A settled error is muted and keeps its details.
- [ ] The hint above the box keeps its tone: fail = a bordered notice (1 px `--border`, radius 8, padding 6 10) with the
  alert icon, the text in `--foreground` 12/18 and Restart as an xs outline button on the right; attention = the needs-you
  glyph; work = as today. Restart stays in this notice only (it is always in view), not in the row.

**RED tests:** `error_row_is_left_aligned_with_icon_and_title`, `raw_error_text_sits_behind_details_with_copy`,
`error_followed_by_a_finished_turn_is_muted`, `fail_hint_is_a_bordered_notice_with_restart`,
`attention_hint_shows_the_needs_you_glyph`.
**Verify:** the chat Vitest files, typecheck, `traceability --check`, screenshots of "Báo cáo doanh thu" (error) and "Đẩy
nhánh lên remote" (permission), light and dark.

### Task M29-T02 (U): Toasts sit above the status bar; the status bar loses its boxes

**Size:** S–M. **Depends:** none.
**Files:** `ui/src/ui/{flash.tsx, flash.css, flash.test.tsx}`, `ui/src/features/statusbar/{StatusBar.tsx, statusbar.css,
StatusBar.test.tsx, StatusBar.menu.test.tsx (new)}`, i18n, SPEC S-UX-9 (one sentence on the menu), DESIGN_SYSTEM §7.9 and
§7.13, TRACEABILITY, this plan, ROADMAP.

Today: `ui/flash.css:2` puts the stack 16 px from the bottom while the status bar is 24 px tall
(`features/statusbar/statusbar.css:8`), so a toast covers "n cần bạn". Only persistent toasts have ✕ (`flash.tsx:83`); the
timer runs under the pointer (`:25-36`); the stack has no cap and no exit motion. The status bar has a top border and a
right border on every segment (`statusbar.css:12,33`) and no right-click menu. Reference: `ui/sonner.tsx:49-53,100-103`
(offset 2.5rem, above the status bar), `src/renderer/src/App.tsx:163` (`closeButton` on every toast), dark toast surface
`src/renderer/src/assets/main.css:790-804`; `status-bar/StatusBarSurface.tsx:86-87,165` (no borders, `px-3.5 gap-4`, a
right-click show/hide menu).

**Interfaces:**
```ts
// flash.tsx
const MAX_VISIBLE = 3;            // older toasts fold into one "+n" row
function pause(id: number): void; // pointerenter / focusin: keep the remaining time
function resume(id: number): void;
// StatusBar.tsx
function statusBarMenu(settings: StatusbarSettings, save: (next: StatusbarSettings) => void): MenuItem[]; // checked rows
```
i18n: `flash.close` "Đóng thông báo" / "Dismiss", `flash.more` "+{n} thông báo khác" / "+{n} more",
`statusbar.menu` "Hiện trên thanh trạng thái" / "Show in the status bar".

- [ ] The stack sits 12 px above the status bar (`bottom: calc(24px + var(--space-3))`). Every toast has ✕. Its timer
  pauses while the pointer is over it or focus is inside it. At most 3 show; the rest fold into "+n". A closing toast fades
  out over `--dur-exit` (none under reduced motion), using the same closing-copy pattern as menus.
- [ ] In dark, the toast surface lifts toward `--foreground` (about 8 %) so it stands off the sheet; padding 14 16.
- [ ] The status bar has no top border and no boxed segments: 14 px side padding and 4 px between segments, each segment
  keeps its full-height hover fill and inset focus ring. The needs-you segment keeps its fill.
- [ ] Right-click on the bar (or Shift+F10 / the Menu key on a segment) opens a Menu with checked rows Claude, Codex and
  "CPU · RAM", which save `statusbar.show_claude`, `show_codex` and `show_monitor`.

**RED tests:** `toast_stack_sits_above_the_status_bar`, `every_toast_has_a_close_button`,
`timer_pauses_while_the_pointer_or_focus_is_on_the_toast`, `only_three_toasts_show_with_a_more_row`,
`closing_toast_stays_until_its_animation_ends`, `status_bar_segments_have_no_borders`,
`right_click_opens_the_show_hide_menu_and_saves`.
**Verify:** `flash.test.tsx` and the status bar tests, typecheck, screenshots of Split view's toast and the home screen,
light and dark.

### Task M29-T03 (U): Settings has one way out, and its rows fit their content

**Size:** S. **Depends:** none.
**Files:** `ui/src/features/settings/{SettingsPage.tsx, settings.css, SettingsPage.test.tsx}`, SPEC S-SE-2,
TRACEABILITY, this plan, ROADMAP.

Today: `features/settings/SettingsPage.tsx:169-171` draws a ✕ "Đóng cài đặt" in the header, next to the window's own ✕,
because Settings replaces the title bar (`App.tsx:201-204`). `settings.css:56` gives every control a fixed 270 px column;
`:49` sets group headings at 14/20 while DESIGN_SYSTEM asks 15/21. Reference: `settings/navigation/SettingsSidebar.tsx:240-252`
(one Back row), `settings/form-controls/SettingsFormControls.tsx:48-73` (the label grows, the control is sized to its
content, the row wraps), `settings/section-layout/SettingsGroup.tsx:103-105`. The reference's header ✕
(`settings/navigation/SettingsHeader.tsx:82-89`) is safe only because its window buttons live in a separate title bar.

**Interfaces:** No new export. `SettingsPage({ initialSection, registry })` keeps its props and loses the header's close button; only `.settings-label`, `.settings-control` and the group heading change in `settings.css`.

- [ ] The header ✕ goes; "Quay lại ứng dụng" and Esc stay. (M29-T35 then puts Settings inside the shell, where the
  window buttons sit in the title bar again.)
- [ ] `.settings-label { flex: 1 1 8rem }`; `.settings-control { flex: 0 0 auto; width: auto; max-width: 320px }`;
  selects and text fields `min-width: 240px`; the row wraps under a 560 px container.
- [ ] Group headings are 15/21.

**RED tests:** `settings_header_has_no_close_cross`, `switch_rows_size_the_control_to_its_content`,
`group_heading_is_15_on_21`. **Kept green:** `escape_and_back_still_leave_settings`.
**Verify:** the Settings Vitest files, typecheck, screenshots of Settings › Chung and Settings › Terminal, light and dark,
and 960×816.

### Task M29-T04 (U): Replies and prompts: copy, time, and long prompts that fold

**Size:** M. **Depends:** T01 (`Transcript.tsx`, `chat.css`).
**Files:** `ui/src/ui/{CopyButton.tsx (new), CopyButton.test.tsx (new)}`, `ui/src/features/chat/{MessageActions.tsx (new),
MessageTime.tsx (new), MessageBubble.tsx, Transcript.tsx (passes `at` and `latest`), chat.css, Transcript.messages.test.tsx
(new)}`, i18n, SPEC S-CH-2, TRACEABILITY, this plan, ROADMAP.

Today: `features/chat/MessageBubble.tsx:89-120` gives a message no actions and no time, although every `TranscriptItem` has
`at`. Copy exists only on code blocks and raises a toast (`ui/copy.ts:6-15`). The user bubble has radius 18 and no border
(`chat.css:140-148`) and never folds. Reference: `native-chat/messages/actions/NativeChatAgentControls.tsx:10-72`,
`NativeChatCopyButton.tsx:42-67` (a check for 1.5 s, no toast), `native-chat/messages/rows/NativeChatMessageTimestamp.tsx:24-68`,
`NativeChatUserBubble.tsx:14`, `NativeChatUserMessageFold.tsx:13-114`, `NativeChatUserMessageRow.tsx:40-90`.

**Interfaces:**
```ts
// ui/src/ui/CopyButton.tsx: an icon button; the icon becomes a check for 1500 ms; a failure still flashes
export function CopyButton(props: { text: string; label: string; size?: "xs" | "sm" }): JSX.Element;
// ui/src/features/chat/MessageTime.tsx
export function messageTimeText(at: string, now: Date, lang: UiLanguage): string; // "14:03" | "Hôm qua 14:03" | "08/12 14:03"
export function MessageTime(props: { at: string }): JSX.Element;                  // <time>, full date in title and aria-label
// ui/src/features/chat/MessageActions.tsx
export function MessageActions(props: { text: string; at: string; side: "mine" | "other"; always: boolean;
  onTop?: () => void }): JSX.Element;
// MessageBubble gains: at?: string; latest?: boolean
```
i18n: `chat.copyMessage` "Sao chép tin" / "Copy message", `chat.toTop` "Lên đầu tin" / "Scroll to the top of this reply",
`chat.showMore` "Hiện thêm" / "Show more", `chat.showLess` "Thu gọn" / "Show less", `time.yesterdayAt` "Hôm qua {time}" /
"Yesterday {time}".

- [ ] Under a reply: Copy, "Lên đầu tin" and the time, in a 20 px row. Always shown on the newest reply; on earlier ones
  shown on `:hover` and `:focus-within`, placed in the gap so it takes no height.
- [ ] The user bubble has radius 12, a 1 px `--chat-user-border` and max width 80 %. Past 12 lines it clamps, with
  "Hiện thêm" / "Thu gọn". Under it on hover: Copy and the time.
- [ ] M18-T15 keeps Ctrl+F and edit-and-resend; its "copy a message" part lands here.

**RED tests:** `copy_button_shows_a_check_for_1500ms_without_a_toast`, `newest_reply_always_shows_its_actions`,
`older_reply_actions_show_on_hover_and_focus_only`, `message_time_reads_today_yesterday_and_date`,
`long_prompt_clamps_at_12_lines_with_show_more`, `user_bubble_has_radius_12_and_a_border`.
**Verify:** the chat Vitest files, typecheck, `traceability --check`, screenshots of "UAT-95 làm tròn tiền", light and dark.

### Task M29-T05 (U): The home screen shows what waits; the first run looks finished

**Size:** S–M. **Depends:** none.
**Files:** `ui/src/app/{App.tsx (mount only), ShellEmpty.tsx (new, moved out of App.tsx), ShellEmpty.test.tsx (new),
layout.css}`, `ui/src/features/onboarding/{OnboardingDialog.tsx, OnboardingDialog.test.tsx}`,
`ui/src/features/accounts/accounts.css`, i18n, DESIGN_SYSTEM §7.13, this plan, ROADMAP.

Today: `app/App.tsx:267-293` says "Sẵn sàng cho phiên làm việc mới" with one button and a loose, hard-coded "Ctrl+N" cap,
even when agents wait. Onboarding: the version badge stretches across its column (`accounts.css:63`) and focus starts on
"Kiểm tra lại" (`OnboardingDialog.tsx:159-170`). Reference: `onboarding/landing/Landing.tsx:235-290` (max-w-lg, two
actions, a shortcut list with key caps), `onboarding/NotificationStep.tsx:159`.

**Interfaces:** `export function ShellEmpty(): JSX.Element` in `app/ShellEmpty.tsx`; it reads the same needs-you list as the
status bar's queue (S-TEAM-4) and the key labels from the shortcut table (S-UX-8). i18n: `shell.waiting` "{n} phiên cần
bạn" / "{n} sessions need you", `shell.keys.*` for the key list.

- [ ] When anything waits: "{n} phiên cần bạn" and up to three rows (state glyph, title, project · age) that open the
  session, above "Phiên mới". Otherwise today's title.
- [ ] The key cap sits inside the button and shows the bound key. A three-line key list follows: new session, palette,
  Split view.
- [ ] Onboarding: the badge is content width; first focus is "Bắt đầu".

**RED tests:** `home_lists_sessions_that_need_you_first`, `home_key_cap_sits_in_the_button_and_follows_the_binding`,
`home_shows_a_key_list`, `onboarding_first_focus_is_start`, `onboarding_badge_is_content_width`.
**Verify:** the app and onboarding Vitest files, typecheck, screenshots of the home screen (default and `?scenario=empty`)
and onboarding (`?scenario=onboarding`), light and dark.

### Task M29-T06 (U): The composer: a calm Stop, a named mode, a quiet focus

**Size:** M. **Depends:** T01 (`composer.css`), T04 (`CopyButton`).
**Files:** `ui/src/features/chat/{Composer.tsx, ModeChip.tsx, composer.css, toolbar.css, Composer.test.tsx,
ModeChip.test.tsx, Composer.calm.test.tsx (new)}`, `ui/src/ui/{PromptLine.tsx, PromptLine.css, PromptLine.test.tsx}`, i18n,
SPEC S-CH-4, S-CH-5, DESIGN_SYSTEM (composer focus and send/stop), TRACEABILITY, this plan, ROADMAP.

Today: Send and Stop are both cyan `btn-default` (`Composer.tsx:297-302`, `composer.css:67-73`); a double-click on Send can
stop the turn it just started, and a press takes the caret out of the box. The mode chip is a 32 px shield with its name
only in a tooltip, and its menu rows have no description (`ModeChip.tsx:37-66`). Focus draws a cyan border plus a 3 px
halo (`composer.css:12-26`). The placeholder never changes. The location line is 12 px and not clickable
(`ui/PromptLine.tsx:27-35`). Under 480 px the toolbar wraps to a second row (`toolbar.css:195-199`). Reference:
`native-chat/composer/controls/NativeChatComposerActions.tsx:125-207`, `NativeChatComposerPrimaryButton.tsx:20-31`,
`native-chat/session/options/controls/NativeChatPermissionModePicker.tsx:36-60,194-251`,
`native-chat/composer/editor/NativeChatComposerField.tsx:265-276,337-349`,
`native-chat/composer/controls/native-chat-composer-placeholder.ts:9-36`,
`native-chat/composer/controls/NativeChatComposerWorkspace.tsx:23,85-137`,
`native-chat/composer/controls/NativeChatComposerToolbar.tsx:38-123`.

i18n: `composer.stopping` "Đang dừng…" / "Stopping…", `composer.sendTip` "Gửi ({send}) · {steer}: lái vào lượt đang chạy",
`mode.short.*`, `composer.placeholder` "Nhắn cho {agent} — @ chèn tệp, / gọi lệnh", `composer.placeholderQueued`.

**Interfaces:** `ModeChip({ session })` keeps its props; `modeHint(t, mode, agent)` becomes each menu row's `description`. In `Composer.tsx`: `function pressOnce(run: () => void): { onClick(e: MouseEvent): void; onMouseDown(e: MouseEvent): void }` (drops `e.detail > 1`, keeps focus) for Send and Stop, and a local `stopping` flag cleared when `session.state` leaves `working`. `PromptLine` gains `onBranchCopied?: () => void`; the branch is a button that copies through `CopyButton`'s check (M29-T04).

- [ ] Send and Stop ignore the second press of a double-click (`event.detail > 1`) and keep focus in the box
  (`onMouseDown` prevents default). Stop is neutral (`--fill`, a `--foreground` square), red on hover; after a press it is
  disabled and says "Đang dừng…" until the state leaves working. The Send tooltip names the bound keys.
- [ ] The mode chip shows a 14 px icon, its short name (Hỏi trước, Tự duyệt sửa, Lập kế hoạch, Bỏ quyền; Bỏ quyền in
  `--status-warning-text`) and a 12 px chevron, 24 px tall, at most 160 px. Under a 560 px container the chips show icon
  and chevron only, and the toolbar stays one row. Menu rows show the mode's hint as a second line.
- [ ] Focus: a 1 px `--ring` border and no halo. The placeholder teaches `@` and `/`; while the agent works and Enter
  queues, it says so.
- [ ] The location line is 22 px, 11 px, `--meta-foreground`; a click on the branch copies it (check for 1.5 s).

**RED tests:** `double_click_on_send_does_not_stop_the_new_turn`, `send_press_keeps_focus_in_the_box`,
`stop_is_neutral_and_says_stopping_until_the_state_changes`, `mode_chip_shows_its_name_and_menu_rows_explain`,
`narrow_composer_keeps_one_toolbar_row`, `composer_focus_has_no_halo`, `placeholder_teaches_at_and_slash`,
`branch_in_the_location_line_copies`.
**Verify:** the chat Vitest files, typecheck, screenshots of "Tối ưu truy vấn" (working) and "UAT-95" (waiting), light and
dark, and 960×816.

### Task M29-T07 (U): Code blocks and Markdown read like the reference

**Size:** S–M. **Depends:** T04 (`MessageBubble.tsx`, `chat.css`, `CopyButton`).
**Files:** `ui/src/features/chat/{MessageBubble.tsx (CodeBlock and link look), chat.css, MessageBubble.code.test.tsx
(new)}`, `ui/src/ui/Icon.tsx` (a `wrap` path), i18n, DESIGN_SYSTEM §7.11, this plan, ROADMAP.

Today: `MessageBubble.tsx:24-49` heads every block with the language in mono ("Mã" when none) and two always-visible text
buttons; copying raises a toast; long lines cannot wrap. `chat.css:207-212` sets h1–h4 all at 15/20; links are underlined
at full strength (`:225-229`); streamed text jumps in by blocks. Reference: `native-chat/markdown/code/NativeChatCodeBlock.tsx:52-170`,
`native-chat/markdown/native-chat-markdown.css:14-38,81-102`. The Files reader shares these components (S-DT-7) and gets
the same block.

i18n: `chat.wrap` "Xuống dòng" / "Wrap lines".

**Interfaces:** `CodeBlock(props: { code; language; children; sessionId? })` keeps its props and gains a local `wrap` state; its copy is `CopyButton` (M29-T04); `Icon` gains the name `wrap`. No new export.

- [ ] The header shows the language in sans 12 `--muted-foreground`, then two 24 px icon buttons: `CopyButton` and a wrap
  toggle (`aria-pressed`, `pre` becomes `pre-wrap`). SQL keeps "Mở trong Cơ sở dữ liệu" as a ghost xs button. A block with
  no language has no header; its icons float top-right on `:hover` and `:focus-within`.
- [ ] Headings rank: h1 16/24, h2 15/22, h3 14/20. Links: underline at 40 % of the text colour, offset .25em.
- [ ] While a reply streams, its newest block fades in over `--dur-base`, only under `prefers-reduced-motion:
  no-preference`.

**RED tests:** `code_block_has_icon_copy_and_wrap_toggle`, `wrap_toggle_wraps_long_lines`,
`code_without_language_has_no_header`, `markdown_headings_rank`, `streaming_tail_fades_unless_reduced_motion`.
**Verify:** the chat and files Vitest files, typecheck, screenshots of "Tối ưu truy vấn" (SQL block) and "UAT-95" (dart
block), light and dark.

### Task M29-T08 (U): The diff page: no raw headers, next and previous, Stage from here

**Size:** M. **Depends:** none.
**Files:** `ui/src/features/changes/{diff.ts, diff.test.ts, DiffView.tsx, DiffPage.tsx, DiffPage.test.tsx,
DiffPage.nav.test.tsx (new), changes.css}`, `ui/src/ui/{ViewerBar.tsx, viewer.css}`, i18n, SPEC S-CG-2, S-DT-3,
TRACEABILITY, this plan, ROADMAP.

Today: `features/changes/diff.ts:12-17,36-39` tags `diff --git`, `index`, `---` and `+++` as `meta`, and `DiffView.tsx:7-25`
draws them (`changes.css:174-175`). The bar shows the status letter and path only (`DiffPage.tsx:57-75`). Reference:
`editor/panel/header/EditorPanelHeader.tsx:263-297` (previous and next change),
`editor/combined-diff/review-controls/combined-diff-toolbar.tsx:150-175`.

**Interfaces:**
```ts
// diff.ts
export function visibleLines(lines: DiffLine[]): DiffLine[]; // drops meta; a rename, mode change or binary file is one "note" line
export function hunkStarts(lines: DiffLine[]): number[];
// ui/ViewerBar.tsx gains an actions slot (also used by M29-T31)
export function ViewerBar(props: { children: ReactNode; actions?: ReactNode }): JSX.Element;
```
i18n: `diff.prevFile`, `diff.nextFile`, `diff.prevHunk`, `diff.nextHunk`, `diff.stage`, `diff.unstage`, `diff.totals`.

- [ ] Raw git header lines are not drawn; a rename, mode change or binary note shows as one muted line.
- [ ] The bar's actions: ‹ › previous and next changed file in the Changes order (page keys `[` and `]` outside text
  fields), ↑ ↓ previous and next hunk (Alt+↑ / Alt+↓), "+A −R" for this file, and Stage or Unstage. Moving to another file
  opens its diff tab and closes this one through the existing tab actions (no change to `state/tabs.ts`). Page keys are
  local to the page, like Split view's J and K, and are not in the shortcut table.

**RED tests:** `diff_hides_git_headers_but_keeps_a_rename_note`, `bar_moves_to_the_next_and_previous_changed_file`,
`bracket_keys_move_between_files_outside_fields`, `alt_arrows_move_between_hunks`,
`stage_button_stages_this_file_and_the_diff_follows`, `bar_shows_the_line_totals`.
**Verify:** the changes Vitest files, typecheck, `traceability --check`, screenshots of the diff page of `orders.sql`,
light and dark.

### Task M29-T09 (U): Changes: group actions, collapse, a commit box that grows

**Size:** S–M. **Depends:** T08 (`changes.css`).
**Files:** `ui/src/features/changes/{FileList.tsx, CommitBox.tsx, ChangesView.tsx, changes.css,
ChangesView.groups.test.tsx (new), ChangesView.test.tsx}`, i18n, SPEC S-CG-1, S-CG-3, TRACEABILITY, this plan, ROADMAP.

Today: a group header is a label and a count (`FileList.tsx:66-73`); the commit box has a fixed `rows={3}` and Ctrl+Enter
works but is not shown (`CommitBox.tsx:57-62,72-81`). Reference: `right-sidebar/source-control/listing/section-header.tsx:33-78`
(chevron, count, hover fill, actions), `right-sidebar/source-control/commit/commit-message-rows.ts:3-5` (grows from 2 rows).

**Interfaces:** `function GroupHeader(props: { label: string; count: number; open: boolean; onToggle(): void; actions:
GroupAction[] })` in `FileList.tsx`, with `type GroupAction = "stage-all" | "unstage-all" | "discard-all"`; the calls are the
existing `gitStage`, `gitUnstage` and `gitDiscard` with every path of the group.

- [ ] Each header has a chevron (collapse, kept while the panel lives), its count, and on hover or focus: Stage all
  (Changes, Untracked), Unstage all (Staged), Discard all (Changes; the existing two-press confirm).
- [ ] The commit box grows from 2 to 8 rows; the Commit button shows its key cap (the bound key).

**RED tests:** `stage_all_stages_every_file_of_the_group`, `unstage_all_unstages_the_staged_group`,
`discard_all_needs_two_presses`, `group_collapses_and_keeps_its_count`, `commit_box_grows_from_2_to_8_rows`,
`commit_button_shows_its_key`.
**Verify:** the changes Vitest files, typecheck, screenshots of Chi tiết › Thay đổi, light and dark.

### Task M29-T10 (U): The terminal: a real find bar, a right-click menu, an exit you cannot miss

**Size:** M. **Depends:** none.
**Files:** `ui/src/ui/{FindBar.tsx (new), findbar.css (new), FindBar.test.tsx (new)}`,
`ui/src/features/terminal/{TerminalView.tsx, terminal.css, TerminalMenu.ts (new), TerminalView.find.test.tsx,
TerminalView.menu.test.tsx (new), TerminalView.exit.test.tsx (new)}`, i18n, SPEC S-TM-3, S-TM-4, TRACEABILITY, this plan,
ROADMAP.

Today: the find field is 8rem (`terminal.css:43-46`) and the search always passes `caseSensitive: false`
(`TerminalView.tsx:335`); right-click pastes when that setting is on and otherwise does nothing (`:603-617`); an exit shows
only in the 11 px footer line (`:887-901`); the default inner margin is 12/8/4/20 (`terminal.css:19-26`). Reference:
`terminal-pane/search/TerminalSearch.tsx:140-219` (340 px, case and pattern toggles, count),
`terminal-pane/context-menu/TerminalContextMenu.tsx:224-391`, `terminal-pane/process-exit/TerminalProcessExitOverlay.tsx:34-57`,
`terminal-pane/appearance/terminal-appearance.ts:198-199` (one padding on all sides).

**Interfaces:**
```ts
// ui/src/ui/FindBar.tsx (reused by the file view, M29-T31)
export type FindOptions = { caseSensitive: boolean; regex: boolean };
export function FindBar(props: { inputRef: RefObject<HTMLInputElement | null>; count: { index: number; total: number } | null;
  onFind(query: string, options: FindOptions, back: boolean): void; onClose(): void; label: string }): JSX.Element;
// features/terminal/TerminalMenu.ts
export function terminalMenuItems(ctx: { hasSelection: boolean; copy(): void; paste(): void; selectAll(): void;
  find(): void; clear(): void; openFolder(): void }, t: T): MenuItem[];
```
i18n: `terminal.findCase` "Phân biệt hoa thường" / "Match case", `terminal.findRegex` "Biểu thức chính quy" / "Use regular
expression", `terminal.menu.*`, `terminal.exitCard.*`.

- [ ] The find bar is about 340 px with an input of at least 220 px, `Aa` and `.*` toggles (`aria-pressed`) passed to the
  search addon, the count "3/12", previous, next and close. Enter and Shift+Enter keep working.
- [ ] Right-click (or Shift+F10 / the Menu key) opens a Menu: Sao chép (with a selection), Dán, Chọn tất cả, Tìm (the
  bound key), Xoá lịch sử cuộn (the existing two-press flow), Mở thư mục. With "right-click pastes" on, a right-click pastes
  as today and the Menu key still opens the menu.
- [ ] A non-zero exit, or an agent CLI that ended, also shows a bottom-centre card over the terminal (max 448 px): "Đã
  thoát (mã n)", one line of detail, Khởi động lại (primary) and Đóng (hides the card). The footer line stays (S-TM-3).
- [ ] The default inner margin is the same on both sides (12 px left and right, 8 px top and bottom); settings still
  override it, and the fit addon's column count is checked again.

**RED tests:** `find_bar_passes_case_and_regex_to_the_search`, `find_input_is_at_least_220px`,
`right_click_opens_the_terminal_menu`, `menu_key_opens_the_terminal_menu`,
`nonzero_exit_shows_the_exit_card_with_restart`, `default_margin_is_even`. **Kept green:**
`right_click_pastes_when_the_setting_is_on`, `clean_exit_shows_only_the_footer_line`.
**Verify:** the terminal Vitest files, typecheck, `traceability --check`, screenshots of "Terminal trống" (exited, find
open, menu open), light and dark.

### Task M29-T11 (U): Split view panes say how long, who waits and what is new

**Size:** M. **Depends:** none.
**Files:** `ui/src/features/grid/{GridPane.tsx, SplitView.tsx, grid.css, GridPane.age.test.tsx (new), SplitView.test.tsx}`,
i18n, SPEC S-SV-2, S-SV-3, DESIGN_SYSTEM §7.13, TRACEABILITY, this plan, ROADMAP.

Today: `features/grid/GridPane.tsx:126` shows `formatDateTime(...).slice(-5)`, a clock time with no date; titles are always
600 (`grid.css:116-126`); every pane has the same fill and no hover (`:89-104`); the reply field floats with no `›`
(`GridPane.tsx:149-158`); the grid has no width cap; an empty filter is a dead end (`SplitView.tsx:245-246`); the info
button repeats the hint row as a toast (`:241`). Reference: `dashboard/board/AgentKanbanCard.tsx:26-42,224-270,327-331`
(relative age, unseen weight, needs-you tint, hover), `dashboard/board/AgentKanbanBoard.tsx:88-91,149-158,268-270` (30 s
tick, "None", max width 1280).

**Interfaces:**
```ts
// GridPane.tsx
export function paneAge(session: Session, now: number, lang: UiLanguage): { text: string; label: string };
// "3 phút", "2 giờ", "3 ngày"; a needs-you pane: "chờ 2:14" from updated_at; label = full date for the tooltip
```
One 30 s interval in `SplitView` passes `now` to the panes (M27-T12 adds `useMinuteClock` for the sidebar; this one can move
to it later).

- [ ] Panes show the relative age, needs-you panes the wait; the full date is in the tooltip.
- [ ] An unread title is 600 with the sidebar's unread dot; a read title is 500.
- [ ] A pane that needs the user has a 2 px orange left edge (`box-shadow: inset 2px 0 0 var(--agent-question)`), no fill
  tint. `.gp:hover:not(.sel)` gets `--hover-fill` over `--dur-base`.
- [ ] Every reply field has a muted `›` before it; at rest it shows a 1 px `--border` underline.
- [ ] The grid is at most 1440 px wide and centred; pane blocks use 12 px side and 8 px vertical padding.
- [ ] An empty filter says what it means ("Không có gì chờ bạn") with "Xem tất cả"; with no sessions at all, "Phiên mới".
- [ ] The info button goes; the hint row stays.

**RED tests:** `pane_shows_relative_age_and_full_date_in_tooltip`, `needs_you_pane_shows_its_wait`,
`unread_title_is_bold_and_read_title_is_medium`, `needs_you_pane_has_an_orange_edge`, `reply_field_has_a_prompt_glyph`,
`empty_filter_offers_see_all`, `keys_are_not_repeated_as_a_toast`.
**Verify:** the grid Vitest files, typecheck, screenshots of Split view (default and `?scenario=many`), light and dark, and
960×816.

### Task M29-T12 (U): The New session dialog fits the window and says why it waits

**Size:** S. **Depends:** none.
**Files:** `ui/src/features/create/{CreateWorktreeDialog.tsx, create.css, CreateWorktreeDialog.fit.test.tsx (new)}`, i18n,
TRACEABILITY, this plan, ROADMAP.

Today: the dialog is about 760 of 816 px tall; label rows are forced to 32 px (`create.css:6`); a disabled Create gives no
reason and shows no spinner (`CreateWorktreeDialog.tsx:422-439`). Reference:
`new-workspace/composer/NewWorkspaceComposerModal.tsx:93-95` (`max-h-[min(85vh,720px)]`),
`new-workspace/composer/NewWorkspaceComposerFooter.tsx:38-93` (reason line, "Create more", spinner).

i18n: `create.why.*` (one reason per missing field), `create.more` "Tạo thêm" / "Create another".

**Interfaces:** `CreateWorktreeDialog()` keeps its signature. New in `CreateWorktreeDialog.tsx`: `export function createBlockReason(values): Key | null`, which takes the form's current values and returns the i18n key of the first missing field (tested directly); `CreateForm` keeps a local `more` flag for "Tạo thêm".

- [ ] The body is at most `min(85vh, 720px)` and scrolls; label rows are 20 px; 6 px from label to field, 16 px between
  fields.
- [ ] A disabled Create has one muted line saying why; a busy Create shows a spinner.
- [ ] "Tạo thêm" keeps the dialog open after a create and clears the name.

**RED tests:** `dialog_body_caps_at_85vh_or_720px`, `label_rows_are_not_forced_to_32px`, `disabled_create_says_why`,
`create_shows_a_spinner_while_busy`, `create_more_keeps_the_dialog_open_and_clears_the_name`.
**Verify:** the create Vitest files, typecheck, screenshots of the dialog, light and dark, and 960×816.

### Task M29-T13 (U): One Select instead of Windows' own lists: the primitive and the New session dialog

**Size:** M. **Depends:** T12 (`CreateWorktreeDialog.tsx`, `create.css`).
**Files:** `ui/src/ui/{Select.tsx (new), select.css (new), Select.test.tsx (new)}`, `ui/src/test/pickOption.ts (new)`,
`ui/src/features/create/{CreateWorktreeDialog.tsx, create.css, CreateWorktreeDialog*.test.tsx}`,
`ui/src/features/hosts/RebootDialog.tsx` (its radios), DESIGN_SYSTEM §1 (rule 6) and §7.3, this plan, ROADMAP.

Today: 34 native `<select>` in 20 files; the open list is drawn by Windows and WebView2 and cannot take the menu look. The
dialog also has native radios (`create.css:29`, `RebootDialog.tsx:209,211`). DESIGN_SYSTEM §1 rule 6 keeps native selects
because tests use `user.selectOptions`. Reference: `ui/select.tsx:60-61,93,134` (popup radius 8, translucent edge, shadow,
check on the right), `ui/radio-group.tsx:26,69-70`.

**Interfaces:**
```ts
// ui/src/ui/Select.tsx
export type SelectOption<V extends string> = { value: V; label: string; description?: string; disabled?: boolean };
export function Select<V extends string>(props: { value: V; options: SelectOption<V>[]; onChange(value: V): void;
  label: string; id?: string; disabled?: boolean; size?: "default" | "compact"; placeholder?: string }): JSX.Element;
// ui/src/test/pickOption.ts: replaces user.selectOptions in tests
export async function pickOption(user: UserEvent, trigger: HTMLElement, label: string): Promise<void>;
```
- [ ] The trigger looks like today's styled select (`role="combobox"`, `aria-expanded`, `aria-controls`). The popup uses
  the menu surface and motion; it is a `listbox` of `option`s with `aria-selected`. The current value is checked and
  focused on open; type-ahead; ↑ ↓ Home End; Enter or Space picks; Esc closes and focus returns to the trigger.
- [ ] A `.radio` look in `select.css`: 16 px round, `--control-border`, a 6 px `--primary` dot, the field focus recipe.
- [ ] The New session dialog and the reboot dialog use them; DESIGN_SYSTEM §1 rule 6 now says "one Select primitive;
  tests pick through `pickOption`".

**RED tests:** `select_opens_a_listbox_with_the_value_checked`, `select_type_ahead_moves_to_the_matching_option`,
`select_keys_pick_and_escape_returns_focus`, `select_closes_with_the_menu_motion`, `create_dialog_has_no_native_select`,
`radios_use_the_radio_look`.
**Verify:** `Select.test.tsx`, the create and hosts Vitest files, typecheck, screenshots of the dialog with the project list
open, light and dark.

### Task M29-T14 (U): Reading a long chat: a scrollbar, the wheel in the margins, a calm jump button

**Size:** S–M. **Depends:** T07 (`chat.css`).
**Files:** `ui/src/features/chat/{Transcript.tsx, chat.css, Transcript.scroll.test.tsx (new), Transcript.test.tsx}`, SPEC
S-CH-3, TRACEABILITY, this plan, ROADMAP.

Today: `.tr-list` is the centred column with `scrollbar-width: none` (`chat.css:68-80`): no scrollbar, and the wheel over the
side margins does nothing. "Tới mới nhất" is a 160 px cyan pill (`Transcript.tsx:373-381,444-449`, `chat.css:654-671`) that
appears at once and takes the focus to the list on a mouse press. Following is decided only on scroll events at 40 px
(`Transcript.tsx:359-372`). Reference: `native-chat/NativeChatTranscriptViewport.tsx:66`,
`native-chat/viewport/scroll/NativeChatJumpToLatest.tsx:15-48`, `native-chat/viewport/scroll/native-chat-autoscroll.ts:20,45-113`.

**Interfaces:** `Transcript` keeps its props. In `Transcript.tsx`: `export function nearEnd(el: HTMLElement, px: number): boolean` and `function useFollow(scroller: RefObject<HTMLElement | null>): { following: boolean; resume(): void }`, which stops on `wheel` with `deltaY < 0` and on PageUp, Home and ArrowUp, and resumes within 4 px. The button keeps the `transcript.jump` and `transcript.jumpCount` strings.

- [ ] The scroller spans the pane: `width: 100%; padding-inline: max(24px, calc((100% - var(--chat-width,
  var(--chat-max))) / 2)); scrollbar-width: thin; scrollbar-gutter: stable both-edges`. Rows keep their width; the scroll
  anchor and the ResizeObserver keep working.
- [ ] The jump button is a 32 px neutral circle (popover surface, `--chat-composer-border`, `--shadow-menu`) with a chevron
  and the count badge (99+). A mouse press keeps the focus where it was; a keyboard press moves it to the list (S-CH-3). It
  stays mounted, `inert` while hidden, and fades and lifts in over `--dur-base`. It shows from 48 px away.
- [ ] Wheel up, PageUp, Home and ArrowUp stop following at once; following starts again within 4 px of the end.

**RED tests:** `scroller_spans_the_pane_with_a_thin_scrollbar`, `jump_button_is_a_neutral_circle_with_its_count`,
`mouse_press_on_jump_keeps_focus_in_the_composer`, `wheel_up_stops_following_before_the_next_frame`,
`following_resumes_within_4px_of_the_end`. **Kept green:** `keyboard_press_on_jump_moves_focus_to_the_list`.
**Verify:** the chat Vitest files (perf included), typecheck, screenshots of a long chat (`?scenario=long`) scrolled up,
light and dark.

### Task M29-T15 (U): The sidebar: quiet sleepers, counts that matter, one bottom row

**Size:** M. **Depends:** the sidebar card tasks M27-T13…T17 (worktree cards, agent rows, the home card). It runs after
M27-T17 merges, or before M27-T13 starts, never beside them. (M27-T04 and T06 also edit `Sidebar.tsx`, `SessionCard.tsx`
and `cards.css`; they ship before 0.3.0, so they are in `main` first.)
**Files:** `ui/src/features/sidebar/{Sidebar.tsx (the bottom rows only), ProjectRow.tsx, SessionCard.tsx, cards.css,
sidebar.css, Sidebar.polish.test.tsx (new)}`, SPEC S-SB-5, S-SB-6, S-SB-9, TRACEABILITY, this plan, ROADMAP.

Today: sleeping and exited titles are full strength (`cards.css:2-24`); the open sidebar shows each project's total, and
needs-you only on the rail (`ProjectRow.tsx:56-58`); project rows do not stick (`sidebar.css:128`); the bottom has three 28 px
rows, and Collapse is also at the top (`Sidebar.tsx:550-557`, `features/bar/AppChrome.tsx:19`); a double-click on a card does
nothing (`SessionCard.tsx:128-162`). Reference: `src/renderer/src/assets/main.css:3097-3105`
and `sidebar/workspace-card/surface/worktree-card-surface.tsx:145` (sleeping at 52 % ink),
`sidebar/worktree-list/rows/SectionHeader.tsx:195-205` (sticky header), `sidebar/chrome/SidebarToolbar.tsx:37-50` (one icon
row), `sidebar/workspace-card/controller/use-worktree-card-activation-actions.ts:170-186` (double-click edits).

What M27 changes, item by item: M27-T14 replaces session cards with worktree cards that hold agent rows, so the muted-title
rule here applies to agent rows (and to a card whose agents all sleep); M27-T17 keeps the rail's need count and counts cards
for the project limit, and the count rule here stays on the project row; the sticky header is CSS that works over worktree
cards; M27 does not touch the bottom row; the double-click target becomes the agent row; M27-T14's compact agent row already
names the model in its tooltip, so this task does not.

**Interfaces:** `ProjectRow(props: { project; needsYou?; sessionCount?; … })` keeps its props and shows `needsYou` when it is above 0; the agent row (the session card until M27-T14) gains `onDoubleClick`, which calls the same edit-details action as F2. No new export.

- [ ] Sleeping and exited titles use `--muted-foreground` (grey only).
- [ ] A project row shows "◆ n" in the need colour when anything in it waits, else the total.
- [ ] Project rows stick to the top of the scrolling list on the sidebar's fill.
- [ ] The bottom is one 32 px icon row with a top border: Settings (with its health dot) and the Setup guide while it is
  unfinished. The bottom Collapse goes (the top toggle stays; S-SB-9).
- [ ] A double-click on an agent row does what F2 does.

**RED tests:** `sleeping_and_exited_titles_are_muted`, `project_row_shows_the_need_count_when_anything_waits`,
`project_row_sticks_while_its_sessions_scroll`, `bottom_is_one_icon_row_without_collapse`, `double_click_opens_edit_details`.
**Verify:** the sidebar Vitest files and `P3Shell.test.tsx`, typecheck, `traceability --check`, screenshots of the sidebar
(default and `?scenario=many`), light and dark, and 960×816.

### Task M29-T16 (U): The title bar reads as the top of the page

**Size:** M. **Depends:** T05 (`layout.css`), T15 (`sidebar.css`).
**Files:** `ui/src/app/{TitleBar.tsx, titlebar.css, layout.css, TitleBar.test.tsx, P3Shell.test.tsx}`,
`ui/src/features/bar/{AppChrome.tsx, NavButtons.tsx}`, `ui/src/features/sidebar/{SidebarTop.tsx, sidebar.css}`,
`docs/reviews/M28-T11-tab-strip.md` (rows 24 and 26), SPEC S-SH-1, DESIGN_SYSTEM §7.10, TRACEABILITY, this plan, ROADMAP.
M27-T03 (the "+" menu) also edits `TitleBar.tsx` and `titlebar.css`; it ships before 0.3.0, so it is in `main` first. "+"
keeps its look here.

Today: the strip sits on the `--chrome` title bar (`app/titlebar.css:10`) and back and forward lead it (`TitleBar.tsx:30`).
The M28-T11 review left this as the largest difference: the reference's strip reads as the top of the page, ours as part of
the window frame. Reference: `src/renderer/src/assets/main.css:1798-1801`, `tab-group/panel/TabGroupHeaderStrip.tsx:86,106`
(the strip on the pane surface with a 1 px bottom line), `src/renderer/src/app-shell/chrome/TitlebarLeftControls.tsx:218-250`
(back and forward in the sidebar's header).

**Interfaces:** `TitleBar()`, `NavButtons()` and `SidebarTop()` keep their exports. `SidebarTop` renders `<NavButtons />` after the sidebar toggle; `TitleBar` renders it only while `sidebarIsCollapsed(…)` is true (the rail).

- [ ] Over the main column the bar takes the pane surface with a 1 px `--border` bottom line; over the sidebar it keeps
  `--sidebar`. Window buttons keep 46 px.
- [ ] Back and forward move into the sidebar's header row, after the app menu and the sidebar toggle. With the sidebar
  collapsed to its rail, they lead the strip.

**RED tests:** `strip_sits_on_the_pane_surface_with_a_bottom_line`, `back_and_forward_sit_in_the_sidebar_header`,
`rail_puts_back_and_forward_before_the_strip`. **Kept green:** `history_buttons_keep_their_names`.
**Verify:** the app Vitest files, typecheck, screenshots before and after (home, a chat, Split view), light and dark, and
960×816.

### Task M29-T17 (U): Changed files in the chat: a closed list, numbered diffs, copy

**Size:** M. **Depends:** T14 (`Transcript.tsx`, `chat.css`).
**Files:** `ui/src/features/chat/{TurnDiff.tsx (new, the "turn-diff" case out of Transcript.tsx), Transcript.tsx,
ToolRunGroup.tsx (the diff part), chat.css, TurnDiff.test.tsx (new), ToolRunGroup.diff.test.tsx (new)}`, i18n, SPEC S-CH-13,
TRACEABILITY, this plan, ROADMAP.

Today: "Thay đổi trong lượt" lists every file with its full path and its whole diff open (`Transcript.tsx:110-121`). An edit
row has its change word and closes by default (M28-T03) but shows no +N −M, no line numbers and no Copy diff, and its `pre`
cannot be scrolled from the keyboard (`ToolRunGroup.tsx:123-124,178-181,196-212`). Reference:
`native-chat/tools/diffs/NativeChatTurnDiffRollup.tsx:45-151`, `native-chat/tools/diffs/NativeChatDiffCard.tsx:31-130`,
`native-chat/tools/diffs/NativeChatDiffCardBody.tsx:83-118`.

**Interfaces:**
```ts
export function TurnDiff(props: { files: TurnDiffBlock["files"] }): JSX.Element;
/** Old and new line numbers from the @@ -a,b +c,d @@ headers. */
export function numberDiff(text: string): { old: number | null; new: number | null; kind: "add" | "del" | "ctx" | "hunk"; text: string }[];
```
i18n: `chat.turnFiles` "{n} tệp đã đổi" / "{n} changed files", `chat.moreFiles` "Hiện thêm {n} tệp", `chat.copyDiff`.

- [ ] The turn list: "{n} tệp đã đổi +A −R"; each file a row (letter, base name, muted folder, counts, chevron), closed by
  default; the first 5, then "Hiện thêm n tệp".
- [ ] Edit rows show +N −M; an open diff has a line-number gutter (`--meta-foreground`, `aria-hidden`), a Copy diff icon
  and `tabIndex=0`.

**RED tests:** `turn_changes_close_each_file_and_show_five_first`, `edit_row_shows_counts_line_numbers_and_copy`,
`open_diff_scrolls_from_the_keyboard`, `number_diff_follows_hunk_headers`.
**Verify:** the chat Vitest files, typecheck, screenshots of "UAT-95", light and dark.

### Task M29-T18 (U): Sub-agents, thinking and every disclosure, quiet and smooth

**Size:** M. **Depends:** T17 (`Transcript.tsx`, `chat.css`).
**Files:** `ui/src/features/chat/{TaskCard.tsx, TaskGroup.tsx, Transcript.tsx (Thinking), chat.css, TaskCard.test.tsx,
Transcript.quiet2.test.tsx (new)}`, i18n, SPEC S-CH-12, S-VI-15 (checked, kept), TRACEABILITY, this plan, ROADMAP.

Today: a sub-agent is a bordered card with radius 12, a bold title, a 112 px status column and "Chỉ xem" (`TaskCard.tsx:25-86`);
a group is open by default (`TaskGroup.tsx:43`); a thinking summary is a bordered plain `<p>` (`Transcript.tsx:35-49`,
`chat.css:407-415`); disclosures pop open; blocks sit 8 px apart and activity rows 2 px. Reference:
`native-chat/subagents/NativeChatSubagentRun.tsx:61-177`, `native-chat/messages/reasoning/NativeChatReasoningRow.tsx:54-90`,
`NativeChatReasoningDisclosure.tsx:30`, `native-chat/messages/disclosure/NativeChatExpandable.tsx:4-15`,
`native-chat/messages/rows/NativeChatTranscriptRow.tsx:179`.

**Interfaces:** `TaskCard({ block, expanded })` and `TaskGroup({ block })` keep their props; `TaskGroup` starts closed when no task in `block` runs. One disclosure pattern in `chat.css`: `.disclose` (a grid with `grid-template-rows: 0fr` → `1fr` when `[data-open]`). `Thinking` renders its text through the existing Markdown renderer.

- [ ] A sub-agent is one 28 px row: state glyph, description, agent type in `--meta-foreground`, time and tokens, chevron.
  Its steps and summary are in the disclosure (the last 3 while it runs, all when open). "Chỉ xem" moves to the tooltip.
  A group starts closed once nothing in it runs, open while one runs.
- [ ] Thinking: an icon and "Đã suy nghĩ" in a ghost row with a chevron; the body is faint Markdown, at most 320 px,
  scrolling.
- [ ] One disclosure pattern (`grid-template-rows: 0fr → 1fr` over `--dur-base`, none under reduced motion) for tool rows,
  sub-agents, thinking and changed files. 16 px between blocks of different kinds, 6 px between activity rows.

**RED tests:** `subagent_is_one_quiet_row_with_its_steps_inside`, `task_group_starts_closed_when_nothing_runs`,
`thinking_body_is_capped_markdown`, `disclosures_animate_unless_reduced_motion`, `blocks_and_rows_keep_their_spacing`.
**Verify:** the chat Vitest files, typecheck, screenshots of a turn with sub-agents (`?scenario=long`), light and dark.

### Task M29-T19 (U): The running turn talks: its clock, its limit, keys for questions, team messages that open

**Size:** M. **Depends:** T18 (`chat.css`, `Transcript.tsx`), T01 (`HintLine.tsx`).
**Files:** `ui/src/features/chat/{group.ts, TurnReceipt.tsx, HintLine.tsx, QuestionCard.tsx, chat.css,
Transcript.live.test.tsx (new), QuestionCard.test.tsx}`, `ui/src/features/team/{TeamEventRow.tsx, TeamEventRow.test.tsx}`,
i18n, SPEC S-CH-2, S-CH-11, S-TEAM-3, TRACEABILITY, this plan, ROADMAP.

Today: the running clock lives only in the composer line (`HintLine.tsx:64-104`); `limit_reached` is dropped (`group.ts:540`);
a "Nhắn Worker 1" line does not open the whole message and a `team_wait` answer is not shown (`team/TeamEventRow.tsx:26-72`);
a question card answers only to the mouse (`QuestionCard.tsx:100-159`). Reference:
`native-chat/conversation/turns/NativeChatWorkingStatus.tsx:48-167`, `native-chat/messages/reasoning/NativeChatTurnActivityLine.tsx:56-150`,
`native-chat/messages/rows/NativeChatAgentMessageCard.tsx:63-133`, `native-chat/prompts/use-native-chat-question-keys.ts:6-90`.

**Interfaces:** `ReceiptBlock` gains `running?: boolean` and `limit?: { window: string; resetsAt: string | null }`; `group.ts` keeps a turn's `limit_reached` in its receipt instead of dropping it. `TeamEventRow({ sessionId, block })` keeps its props. In `QuestionCard.tsx`: `function useQuestionKeys(ref: RefObject<HTMLElement | null>, keys: { count: number; pick(i: number): void; move(delta: 1 | -1): void; step(delta: 1 | -1): void }): void`, silent while focus is in a text field.

- [ ] The running turn has its line under the prompt, "Đang làm 0:12" (h:mm:ss from an hour), which becomes "Đã làm … ›"
  when it ends.
- [ ] A `limit_reached` in the running turn shows "Đã chạm giới hạn {window} · mở lại lúc {time}" in that line and in the
  composer line. (The reference's "retrying in 12s" needs a recorded API-retry event; no task until one is recorded.)
- [ ] "Nhắn Worker n: …" opens to the whole message; a `team_wait` answer reads "Worker n: xong · 3 tệp".
- [ ] Question cards: 1–9 pick, ↑ ↓ move, ← → step between questions; silent while a text box has focus.

**RED tests:** `running_turn_shows_its_clock_under_the_prompt`, `limit_reached_shows_in_the_turn_line`,
`team_message_line_opens_the_whole_message`, `team_wait_shows_the_worker_result`, `question_keys_pick_and_move`.
**Kept green:** `question_keys_are_silent_in_a_text_box` (written with the keys; it guards typing).
**Verify:** the chat and team Vitest files, typecheck, `traceability --check`, screenshots of "Tối ưu truy vấn" (running),
the team (`?scenario=team-pair`) and a question, light and dark.

### Task M29-T20 (U): Composer lists: slash commands, the queue, the model search

**Size:** M. **Depends:** T06 (`Composer.tsx`, `composer.css`, `toolbar.css`).
**Files:** `ui/src/features/chat/{SlashMenu.tsx, slashDescriptions.ts (new), QueueCards.tsx, Composer.tsx, AgentControls.tsx
(the search field only), composer.css, toolbar.css, Composer.slash.test.tsx, QueueCards.test.tsx (new),
AgentControls.test.tsx}`, i18n, SPEC S-CH-6, S-CH-10, TRACEABILITY, this plan, ROADMAP.

Today: slash rows are one line with the description cut to fit; the list disappears when nothing matches; Claude's built-in
descriptions show in English (`SlashMenu.tsx:53-61`, `Composer.tsx:110-114,250-257`). Queued messages are dashed cards with
three always-visible buttons and a long header (`QueueCards.tsx:48-75`, `composer.css:74-118`). The model search is an inset
filled 28 px field with no icon (`AgentControls.tsx:71-75`). Reference:
`native-chat/composer/pickers/NativeChatAutocompleteMenus.tsx:157-212`, `native-chat/composer/pickers/native-chat-picker-empty-text.ts:15-20`,
`native-chat/queue/NativeChatQueueHeader.tsx:42-124`, `native-chat/queue/NativeChatQueuedMessageList.tsx:200`,
`native-chat/queue/NativeChatQueuedMessageCard.tsx:200-365`, `ui/command-list-variants.ts:54-57`, `ui/command.tsx:190-230`.

**Interfaces:** `export const CLAUDE_COMMAND_DESCRIPTIONS: Record<string, { vi: string; en: string }>` in
`slashDescriptions.ts`, keyed by command name; the CLI text is the fallback.

- [ ] Slash rows have two lines (name 13/18 mono with the argument hint; description 12/16 muted), at least 40 px. A typed
  word that matches nothing shows "Không có lệnh khớp". Claude's built-in commands read in the UI language.
- [ ] The queue is one bordered block joined to the top of the composer with divider rows. Header "Đang chờ · 3" and "Xoá
  tất cả". Each row's tools (Lái ngay, Sửa, Xoá) are icon buttons with tooltips, shown on hover and focus-within. What Edit
  and Steer do is unchanged. ("Gửi tất cả" is not planned.)
- [ ] The model search is a full-width strip: a 14 px search icon, 13 px text, a bottom border.

**RED tests:** `slash_rows_have_two_lines`, `slash_list_says_when_nothing_matches`, `claude_builtin_commands_read_in_vietnamese`,
`queue_is_one_block_with_a_short_header`, `queue_row_tools_show_on_hover_and_focus`, `model_search_has_an_icon_and_a_rule`.
**Verify:** the chat Vitest files, typecheck, screenshots of the slash list, a queue of three and the model menu
(`?scenario=composer-menu`), light and dark.

### Task M29-T21 (U): The effort row, the model chip and the context ring

**Size:** S–M. **Depends:** T20 (`AgentControls.tsx`, `toolbar.css`).
**Files:** `ui/src/features/chat/{AgentControls.tsx, toolbar.css, AgentControls.test.tsx, AgentControls.effort.test.tsx
(new)}`, i18n, SPEC S-MD-1, S-CX-1, DESIGN_SYSTEM (model chip), TRACEABILITY, this plan, ROADMAP.

Today (after M28-T05): the chip uses full effort names ("Trung bình") and is 32 px tall (`AgentControls.tsx:219-253`,
`toolbar.css:24-32`); the effort track changes length between models and a pressed chip is cyan (`AgentControls.tsx:118-184`);
the slider is a 1 px line with 5 px dots and a native cyan thumb, with no fill, no glide and no hold while saving (`:145-167`,
`toolbar.css:106-145`); the context ring has a tooltip and does nothing on click (`AgentControls.tsx:267-292`). Reference:
`native-chat/session/options/controls/NativeChatSessionOptionPickerTrigger.tsx:34-73`,
`native-chat/session/options/controls/NativeChatSessionOptionRows.tsx:333-366`,
`native-chat/session/options/controls/NativeChatEffortSlider.tsx:29-45,79,113-131,207-271`, `ui/toggle.tsx:21`,
`native-chat/usage/NativeChatContextUsageRing.tsx:18-20,133-225`.

i18n: `effort.short.*` (vi Thấp / TB / Cao / Rất cao / Tối đa; en Low / Med / High / XHigh / Max), `context.title` "Ngữ
cảnh" / "Context".

**Interfaces:** `ModelChips({ session })` and `ContextRing({ usage })` keep their props; `EffortRow` gains `saving: boolean`; new in `AgentControls.tsx`: `export function shortEffort(t: T, effort: string): string`.

- [ ] The chip is 24 px with the short effort.
- [ ] The effort row's label column is as wide as the widest short label of all levels; hidden Fast and Ultracode
  placeholders keep the track the same length for every model; a pressed chip has a neutral fill.
- [ ] The track is 16 px, rounded, `--fill`, with the part up to the thumb in a neutral foreground (about 70 %); 4 px stop
  dots; a 20 px thumb in `--background` with a 1 px `--border`; a 150 ms glide (none under reduced motion). While the
  setting is being saved, the thumb holds the picked stop and ignores input.
- [ ] A click on the context ring opens a 288 px popover: "Ngữ cảnh", used / window and a 6 px bar. The hover tooltip
  stays. (A per-category breakdown needs the core to keep categories; not in this wave.)

**RED tests:** `chip_is_24px_with_the_short_effort`, `effort_track_has_the_same_length_for_every_model`,
`pressed_chip_is_neutral`, `slider_has_a_filled_track`, `slider_holds_the_pick_while_saving`,
`context_ring_click_opens_a_popover`.
**Verify:** the chat Vitest files, typecheck, screenshots of the model menu for Claude and Codex
(`?scenario=composer-menu`, `composer-menu-codex`), light and dark.

### Task M29-T22 (U): Pasting and dropping show what is happening

**Size:** S–M. **Depends:** T20 (`Composer.tsx`, `composer.css`).
**Files:** `ui/src/features/chat/{Composer.tsx, ChatView.tsx, DropOverlay.tsx (new), composer.css, Composer.paste.test.tsx
(new), ChatView.drop.test.tsx (new)}`, `ui/src/ipc/{api.ts, fake.ts, tauri.ts}`, i18n, SPEC S-CH-4, S-IMG-1, TRACEABILITY,
this plan, ROADMAP.

Today: a paste shows nothing until the core returns the paths (`Composer.tsx:139-159`); a drop on the window attaches
silently, and drag enter and leave are ignored (`ipc/tauri.ts:873-878`). Reference:
`native-chat/attachments/chips/NativeChatImageAttachmentPreview.tsx:209-270`,
`native-chat/attachments/intake/NativeChatPaneFileDropSurface.tsx:180-205`.

**Interfaces:**
```ts
// ipc/api.ts: replaces onFileDrop(handler: (paths: string[]) => void)
onFileDrop(handler: { drop(paths: string[]): void; enter?(): void; leave?(): void }): () => void;
// FakeApi
emitFileDrag(kind: "enter" | "leave" | "drop", paths?: string[]): void;
```
i18n: `chat.pasting` "Đang lưu ảnh dán…", `chat.dropTitle` "Thả để đính kèm vào phiên này", `chat.dropHint` "Tệp được thêm
vào tin nhắn dưới dạng đường dẫn agent đọc được".

- [ ] While a paste is pending, a 56 px placeholder tile with a 16 px spinner sits in the attachments.
- [ ] While files are dragged over the window, the chat column shows an overlay (1 px dashed border, radius 14, a 36 px
  paperclip disc, title 14/500, hint 12 muted); leave and drop hide it.

**RED tests:** `paste_shows_a_saving_tile_until_paths_arrive`, `drag_over_the_window_shows_the_drop_overlay`,
`drag_leave_and_drop_hide_the_overlay`, `fake_api_emits_enter_leave_and_drop`.
**Verify:** the chat and ipc Vitest files, typecheck, screenshots of the overlay and the saving tile, light and dark.

### Task M29-T23 (U): Settings uses the Select

**Size:** M–L. **Depends:** T13 (`Select`), T03 (`settings.css`).
**Files:** `ui/src/features/settings/{controls.tsx, settings.css, primitives/SearchableSelect.tsx,
panes/agents/{index.tsx, StartModeField.tsx}, panes/appearance/index.tsx, panes/general/index.tsx, panes/hosts/index.tsx,
panes/projects/{index.tsx, contrib.tsx, ticket.tsx, workflow.tsx}, panes/quick-commands/{index.tsx, CommandForm.tsx},
panes/source-control/contrib.tsx, panes/stats/index.tsx, panes/terminal/index.tsx}` and their tests,
`ui/src/ui/noNativeSelect.test.ts (new)`, this plan, ROADMAP. M27-T08 (shell choice, after 0.3.0) also
edits `panes/terminal/index.tsx`: whichever lands second merges `main` first.

Today: 24 native lists in these files (the shared one in `controls.tsx` is used by many panes). Reference: `ui/select.tsx:60-134`.

**Interfaces:** No new export. Each pane swaps `<select>` for `Select` (M29-T13) with the same value and the same save call; `SearchableSelect` keeps its props and uses `Select` inside.

- [ ] Every list in Settings is the `Select`; the tests pick with `pickOption`.
- [ ] A guard test fails on any `<select` in `ui/src/**/*.tsx` outside tests, with the Database files listed as an
  exception until M29-T24.

**RED tests:** `no_native_select_outside_the_exceptions`, plus each moved test kept green through `pickOption`.
**Verify:** the whole Vitest suite (at most twice), typecheck, screenshots of Settings › Terminal with a list open, light and
dark.

### Task M29-T24 (U): Database uses the Select

**Size:** S. **Depends:** T13, T23 (it creates the guard test).
**Files:** `ui/src/features/db/{ConnectionDialog.tsx, ExportDialog.tsx, DbQuery.tsx}` and their tests,
`ui/src/ui/noNativeSelect.test.ts` (drops the exception; after T23), this plan, ROADMAP.

**Interfaces:** No new export; the three files swap `<select>` for `Select` with the same value and handler.

- [ ] The four lists are the `Select`; the guard has no exception left.

**RED tests:** `no_native_select_anywhere` (the guard without exceptions).
**Verify:** the db Vitest files, typecheck, screenshots of the connection and export dialogs, light and dark.

### Task M29-T25 (U): Grey levels and text contrast

**Size:** M. **Depends:** none (the owner chose option (a), question 2).
**Files:** `ui/src/styles/{tokens.css, tokens.test.ts}`, `ui/src/a11y.test.tsx`, DESIGN_SYSTEM §2.2 and §3, DESIGN.md (one
line), this plan, ROADMAP.

Today: dark has 15 opaque greys within about 1.0–1.6:1 of each other; `--hover-fill` is an opaque `#36383d`, so a hover
looks different on each surface (`tokens.css:108-194`); `--foreground` `#dcdcdf` is 12.2:1 on the sheet against the
reference's 17.4:1; `--meta-foreground` equals `--muted-foreground` (1.00:1), so there are two text levels. Reference:
`src/renderer/src/assets/main.css:524-561` (few greys; hover and focus as translucent overlays),
`ui/menu-item.ts:35`.

**Interfaces:** Tokens only, in `tokens.css`: new values for `--foreground`, `--meta-foreground`, `--hover-fill` and `--active-fill`, and five named surface tokens `--surface-canvas`, `--surface-sheet`, `--surface-raised`, `--surface-overlay`, `--surface-field` (aliases of today's values, so no feature file changes).

- [ ] Option (a), the owner's choice: dark `--foreground` about `#e6e6e9` (13.4:1; 2.02:1 against muted, the reference's
  1.99:1); `--meta-foreground` is the muted level by definition, so there are two text levels, both at 4.5:1 or more.
- [ ] `--hover-fill` and `--active-fill` become translucent (dark white 6 % and 10 %, light black 5 % and 8 %), so a hover
  reads the same on the sheet, a card, a popover and the sidebar. The five dark surface levels are named in DESIGN_SYSTEM
  (canvas, sheet, raised, overlay, field). Unused tokens are removed or given a use.
- [ ] Every pair in `a11y.test.tsx` passes, selected and hovered rows included.

**RED tests:** `dark_foreground_reaches_13_to_1_on_the_sheet`, `hover_fill_is_translucent_in_both_themes`,
`meta_and_muted_are_one_level`, the updated contrast pairs.
**Verify:** typecheck, the whole Vitest suite, screenshots of the home screen, a chat, Settings and Split view, light and
dark.

### Task M29-T26 (U): Small primitives: label weight, toolbar button, badge, key cap, switch, scrollbar, card, menu row

**Size:** M. **Depends:** T16 (`titlebar.css`).
**Files:** `ui/src/ui/{primitives.css, menu.css, modal.css, Switch.tsx, Switch.test.tsx, primitives.test.tsx}`,
`ui/src/styles/base.css`, `ui/src/app/titlebar.css`, `ui/src/features/tabs/tabs.css` (the tab label weight only; M27-T02
also edits this file, before 0.3.0), DESIGN_SYSTEM §7.1–7.6 and §8, DESIGN.md (the interface-text weight rule), this
plan, ROADMAP.

Today: ghost and secondary buttons, unselected segmented buttons and the tab strip's labels are 400
(`primitives.css:55,204`, `features/tabs/tabs.css:33`) and badges 600; DESIGN.md sets 400 for interface text. There is no
28 px toolbar size, and `titlebar.css:3,21` redefines `--h-sm`; xs buttons have radius 6; the badge is 600
10/14 (`primitives.css:175-186`); the key cap is 18 px, 400, sans (`:198`); the switch is 32×18 with a solid off track as
loud as on (`:153-173`); the scrollbar thumb is 4 px with no minimum or active state (`base.css:68-83`); a card group has
radius 8 (DESIGN.md says 12); a menu row has radius 6 (§7.5 says 8) and a danger row no red focus fill; the dialog ✕ keeps
a grey disc (§7.6 says none); tooltips have no 4 px slide (§8). Reference: `ui/button.tsx:21,128,147,162`,
`ui/badge.tsx:8,21-30`, `ui/ShortcutKeyCombo.tsx:15,68`, `ui/switch.tsx:7-12`, `src/shared/styles/scrollbar-sleek.css:3-52`,
`ui/card.tsx:7,12`, `ui/menu-item.ts:21-47`, `ui/tooltip.tsx:54-58`.

**Interfaces:** CSS only, plus `Switch` (props unchanged): a new `.btn-toolbar` class; the button, segmented, tab, badge, key cap, switch, scrollbar, card group, menu row, dialog close and tooltip rules change in place.

- [ ] Label weight 500 (owner answer 3) for every button, segmented control and toggle, the tab strip's tabs and badges;
  a selected tab or segment keeps 500 and stands out by its fill. DESIGN.md's interface-text rule says so in the same
  commit.
- [ ] `.btn-toolbar` (28 px, 12/16, x-padding 10, icon 14) replaces the local `--h-sm` override; `btn-xs` radius 8.
- [ ] Badge 11/16 500, height 18, x-padding 6, radius 4; key cap 20 px, min-width 20, 11/16 500.
- [ ] Switch 36×20; off = `--fill` track with a 1 px `--control-border` outline and a `--control-border` thumb (3:1 kept);
  on stays `--primary`; the thumb has `--shadow-xs`.
- [ ] Scrollbar: a 10 px lane with a 2 px clear border (6 px thumb), radius 3, min-height 28, 28 % / 48 % and 36 % active.
- [ ] Card group radius 12; menu row radius 8; danger rows get a red 10 % (light) / 20 % (dark) focus fill; the dialog ✕
  has no disc; tooltips slide 4 px on enter.

**RED tests:** `button_tab_toggle_and_badge_labels_are_500`, `toolbar_button_is_28px_and_no_local_height_override`,
`badge_and_key_cap_sizes`, `switch_off_track_is_quiet`,
`scrollbar_thumb_is_6px_with_a_minimum`, `card_group_radius_is_12`, `menu_row_radius_and_danger_focus_fill`,
`dialog_close_has_no_disc`, `tooltip_slides_in`.
**Verify:** the ui Vitest files and `a11y.test.tsx`, typecheck, screenshots of Settings (switches), a menu, a dialog and the
title bar, light and dark.

### Task M29-T27 (U): One slider

**Size:** S. **Depends:** T26 (`primitives.css`), T23 (the settings panes).
**Files:** `ui/src/ui/primitives.css` (`.slider`), `ui/src/features/settings/panes/{terminal/terminal-settings.css,
terminal/index.tsx, chat/chat.css, chat/index.tsx}`, `ui/src/features/background/{background-settings.css,
BackgroundSettings.tsx}` and their tests, this plan, ROADMAP. M27-T08 also edits `panes/terminal/index.tsx`: whichever
lands second merges `main` first.

Today: four native range inputs with `accent-color` (three looks). Reference: `ui/slider.tsx:35-47`.

**Interfaces:** One class, `.slider`, on `<input type="range">` in `primitives.css`; no component.

- [ ] One `.slider`: 4 px `--fill` track, `--primary` range, a 16 px `--foreground` thumb with `--shadow-xs`, the field focus
  recipe. The four ranges use it. (The composer's effort slider stays its own control, M29-T21.)

**RED tests:** `every_range_uses_the_slider_look`.
**Verify:** the settings and background Vitest files, typecheck, screenshots of Settings › Terminal and › Giao diện, light
and dark.

### Task M29-T28 (U): One popover surface and one spinner

**Size:** M. **Depends:** T02, T10, T19, T21, T22, T26, T27 (each owns one of the stylesheets below first).
**Files:** `ui/src/ui/{primitives.css (.popover-surface), Spinner.tsx (new), Spinner.test.tsx (new), findbar.css}`,
`ui/src/features/chat/{composer.css, toolbar.css, chat.css}`, `ui/src/features/statusbar/statusbar.css`,
`ui/src/features/fonts/fonts.css`, `ui/src/features/team/team.css`, `ui/src/features/accounts/accounts.css`,
`ui/src/features/db/db.css`, `ui/src/features/ledger/ledger.css` and the TSX that draws their spinners, DESIGN_SYSTEM §7.5,
this plan, ROADMAP.

Today: the slash list, the usage popover, the font picker, the find bar, the worker list and the context popover each draw
their own surface (`composer.css:138-153`, `statusbar.css:80-93`, `fonts.css:7`, `team.css:37`, `toolbar.css:159-163`); six
spinners differ in size, weight and speed (`accounts.css:8-9`, `chat.css:554-562`, `db.css:144-145`, `ledger.css:17-18`,
`primitives.css:238-240`). Reference: `ui/popover.tsx:28,34`, `ui/LoadingSpinner.tsx:12-29`. The tab strip's drag look stays
with M27.

**Interfaces:** `export function Spinner(props: { size?: 12 | 14 | 16; label?: string }): JSX.Element` (a 1.5 px arc,
800 ms linear, none under reduced motion: a static arc). The state glyph's "work" arc stays (S-VI-2).

- [ ] `.popover-surface` = the menu recipe with padding 12; the six surfaces use it.
- [ ] The five spinners are `Spinner`.

**RED tests:** `popovers_share_one_surface`, `spinner_has_one_look_and_respects_reduced_motion`.
**Verify:** the whole Vitest suite (at most twice), typecheck, screenshots of the slash list, the usage popover and a busy
button, light and dark.

### Task M29-T29 (U): Icons

**Size:** S–M. **Depends:** T07 (`Icon.tsx` gained `wrap`). M27-T02 and T03 also edit `features/tabs/**`
(before 0.3.0, so they are in `main` first).
**Files:** `ui/src/ui/{Icon.tsx, Icon.test.tsx (new), fileIcon.ts (new), fileIcon.test.ts (new)}`,
`ui/src/features/tabs/FileTab.tsx`, `ui/src/features/files/FileTree.tsx`, DESIGN_SYSTEM §9, this plan, ROADMAP.

Today: 68 hand-copied Lucide paths; one generic file glyph for every file tab and tree row (M28-T11 review, item E); the
Claude and Codex marks are home-made (`Icon.tsx:14-15`); 12 px is the most used size, also beside 13–14 px text. Reference:
`tab-bar/strip/TabLeadingIcon.tsx:39-58,125-131` (a file-type icon), `agent/icons/AgentIcon.tsx:34-39`.

**Interfaces:** `export function fileIcon(path: string): IconName` — a small map from extension to Lucide shapes (code, json,
text, markdown, image, terminal script, database, config), the generic file otherwise.

- [ ] File tabs and tree rows show the file-type icon, 12 px, muted unless selected.
- [ ] DESIGN_SYSTEM §9 gets the size rule (12–13 px text → 14 px icon; 14 px text → 16; menus 15 at stroke 1.5) and one
  name per meaning; `Icon.test.tsx` checks that every name has a path and a size from the scale.
- [ ] The agent marks stay our own glyphs (owner answer 8).

**RED tests:** `file_icon_maps_extensions`, `file_tab_and_tree_row_show_the_file_type_icon`. **Kept green:**
`every_icon_name_has_a_path`.
**Verify:** the tabs and files Vitest files, typecheck, screenshots of a strip with file and diff tabs and the Files tree,
light and dark.

### Task M29-T30 (U): Palette rows and history keys

**Size:** S. **Depends:** T16 (`NavButtons.tsx`).
**Files:** `ui/src/features/palette/{search.ts, Palette.tsx, Palette.rows.test.tsx (new)}`,
`ui/src/features/settings/shortcuts.ts`, `ui/src/features/bar/NavButtons.tsx`, SPEC S-UX-7, S-SH-5, TRACEABILITY, this plan,
ROADMAP.

Today: open-tab rows have the "đang mở" chip and the age, the Recent and Sessions rows do not (`palette/search.ts:124-125`
against `:147-154`); back and forward can be rebound but have no default key (`settings/shortcuts.ts:33-34`). Reference:
`worktree-jump/rows/worktree-jump-palette-worktree-row.tsx:88-140`, `src/shared/keybindings/definitions-core-2.ts:52-67`.
History entries stay sessions; (workspace, tab) entries go with M27's tab model. M27-T03 rewrites the palette's tab mode in
`Palette.tsx` and `search.ts` (before 0.3.0) and the optional M27-T18 adds worktree rows there: merge `main` first.

**Interfaces:** `buildResults(query, data, t)` gives Recent and Sessions rows the `age(at, now, t)` meta and the same `open` flag `buildOpenTabs` sets. In `shortcuts.ts` the `nav-back` and `nav-forward` rows get the combos `Alt ArrowLeft` and `Alt ArrowRight`; `NavButtons.tsx`'s `useHotkey` calls drop `allowInInput` (so a text field keeps Alt+arrows). The core allowlist already has both ids.

- [ ] Session rows show the age (S-UX-14 format) and "đang mở" when the session has a tab.
- [ ] Back and forward default to Alt+← and Alt+→, outside text fields and terminals; still rebindable.

**RED tests:** `session_rows_show_age_and_open_chip`, `alt_left_goes_back_outside_fields`. **Kept green:**
`alt_left_in_a_text_field_is_left_alone`.
**Verify:** the palette and shortcut Vitest files, typecheck, the core keybindings test (unchanged allowlist), screenshots of
the palette, light and dark.

### Task M29-T31 (U): The file view: find, wrap, copy path; the tree menu

**Size:** M. **Depends:** T08 (`ViewerBar` actions), T10 (`FindBar`).
**Files:** `ui/src/features/files/{FilePage.tsx, FilesView.tsx, files.css, FilePage.find.test.tsx (new), FilesView.test.tsx}`,
i18n, SPEC S-DT-7, S-DT-8, TRACEABILITY, this plan, ROADMAP.

Today: a file is a `<pre>` with a gutter and its bar has the path only (`files/FilePage.tsx:31-42,166-178`); the tree menu has
Copy path and Open in editor (`FilesView.tsx:93-105`). Reference: `editor/monaco/file-editor-word-wrap-options.ts`,
`right-sidebar/file-explorer/panel/file-explorer-row-context-menu.tsx:157-271`.

**Interfaces:** `CodeView(props: { text; label })` in `FilePage.tsx` gains `wrap: boolean` and `find: { query: string; options: FindOptions; index: number } | null`; `FilePage` uses `FindBar` (M29-T10) and `ViewerBar`'s `actions` (M29-T08). The tree menu calls the existing `api.revealFile(sessionId, path)`.

- [ ] Ctrl+F (the bound key) in the file view opens `FindBar`; matches are marked in the text, with the count and next and
  previous. The bar's actions: a wrap toggle and Copy path.
- [ ] The tree menu adds "Sao chép đường dẫn tương đối" and "Hiện trong Explorer" (`revealFile`). Editing files stays out
  (not planned, owner answer 9).

**RED tests:** `file_view_find_marks_matches_and_counts`, `file_view_wraps_on_toggle`, `tree_menu_copies_the_relative_path`,
`tree_menu_reveals_in_explorer`.
**Verify:** the files Vitest files, typecheck, `traceability --check`, screenshots of a file with find open, light and dark.

### Task M29-T32 (R+U): The model chip reads what the CLI runs

**Size:** M. **Depends:** T21 (`AgentControls.tsx`).
**Files:** `crates/ac-core/src/agents/claude.rs`, `crates/ac-core/src/sessions/runtime_chat/mod.rs`,
`crates/ac-core/src/model.rs` (`AgentModel.description`), the core tests, `fixtures/protocol/` (a `get_settings` recording if
the existing ones do not cover a change), the generated bindings, `ui/src/ipc/fake.ts`,
`ui/src/features/chat/{AgentControls.tsx, AgentControls.test.tsx}`, `docs/architecture/PROTOCOLS.md`, SPEC S-MD-1, this
plan, ROADMAP.

Today (after M28-T05): the core never sends `get_settings`, so the effort and Fast that really run are never read, and a
Claude model's default effort is unknown; the model description is dropped (`agents/claude.rs:208-216,516-531`). Settings,
before any session, still offers Default / Sonnet / Opus / Haiku (`sessions/runtime_chat/mod.rs:376-399`). Reference:
`src/main/claude/structured/launch/claude-structured-session-options.ts:34,92-95`,
`src/main/claude/structured/launch/claude-structured-model-catalog.ts:27-114`.

**Interfaces:**
```rust
pub struct AgentModel { /* … */ pub description: Option<String> }
// claude.rs: after `initialize` and after every confirmed set_model / apply_flag_settings
fn request_settings(&mut self) -> Result<(), AcError>; // reads effective.effortLevel and effective.fastMode
```
- [ ] The effective effort and Fast update the session's settings as the CLI reports them; the chip shows them.
- [ ] A model row shows its description as a muted second line.
- [ ] The offline catalog is the last live catalog the core saw for that agent; today's list stays only when none was ever
  seen.

**RED tests (core):** `claude_reads_effective_effort_and_fast_from_get_settings`, `get_settings_follows_a_confirmed_change`,
`model_description_is_kept`, `offline_catalog_uses_the_last_live_catalog`. **(UI):** `model_row_shows_its_description`.
**Verify:** `cargo test -p ac-core --all-features` for the agents, clippy, fmt, `export_bindings`, typecheck, the chat Vitest
files, screenshots of the model menu.

### Task M29-T33 (R+U): Changes rows: line counts and a menu

**Size:** M. **Depends:** T09 (`FileList.tsx`, `changes.css`), T32 (`model.rs`).
**Files:** the core's git status reader and `crates/ac-core/src/model.rs` (`GitFileStatus.added`, `.removed`), the core tests,
the generated bindings, `ui/src/ipc/fake.ts`, `ui/src/features/changes/{FileList.tsx, changes.css,
ChangesView.rows.test.tsx (new)}`, i18n, SPEC S-CG-1, TRACEABILITY, this plan, ROADMAP.

Today: a row has its letter, folder and name, and no counts or menu (`changes/FileList.tsx:82-140`; `bindings/GitFileStatus.ts:3`).
Reference: `right-sidebar/source-control/listing/uncommitted-entry-row.tsx:101-272` (+N −M at `:210`, a context menu).

**Interfaces:** `GitFileStatus { …, added: Option<u32>, removed: Option<u32> }` from `git diff --numstat` (and `--cached` for
staged rows) in the same status read; `None` for binary and untracked files.

- [ ] Rows show +N −M. Right-click or the Menu key opens: Mở diff, Mở tệp, Sao chép đường dẫn, Stage / Unstage, Bỏ thay đổi
  (two presses).

**RED tests (core):** `status_reports_line_counts_for_staged_and_unstaged`, `binary_file_has_no_counts`. **(UI):**
`row_shows_its_counts`, `row_menu_offers_the_file_actions`.
**Verify:** the core tests for git, clippy, fmt, `export_bindings`, the changes Vitest files, typecheck, screenshots.

### Task M29-T34 (R+U): Split view: your last message, a filter, an order that holds still

**Size:** M. **Depends:** T11 (`GridPane.tsx`, `SplitView.tsx`, `grid.css`), T33 (`model.rs`).
**Files:** `crates/ac-core/src/model.rs` (`SessionPeek.last_user_text`), the core's peek code and tests, the generated
bindings, `ui/src/ipc/fake.ts`, `ui/src/features/grid/{GridPane.tsx, SplitView.tsx, layout.ts, grid.css, layout.test.ts,
SplitView.filter.test.tsx (new)}`, i18n, SPEC S-SV-2, S-SV-3, S-SV-4, TRACEABILITY, this plan, ROADMAP.

Today: a pane shows only the agent's last text (`grid/GridPane.tsx:106-107`); the bar has four state pills only
(`SplitView.tsx:227-233`); panes re-sort on every change, with no motion (`layout.ts:32-36`). Reference:
`dashboard/board/AgentCardLastMessages.tsx:22-48`, `dashboard/board/AgentKanbanBoard.tsx:160-179,255-267`,
`dashboard/board/AgentKanbanCard.tsx:224-225`.

**Interfaces:** `SessionPeek { …, last_user_text: Option<String> }` (the newest user message, at most 200 characters); `GridPane` keeps its props. New in `layout.ts`: `export function holdOrder(shown: string[], next: string[], held: boolean): string[]` (while held, keeps the shown order and appends new ids).

- [ ] One muted line "Bạn: …" (1 line) above the agent's text.
- [ ] A filter field after the pills matches title, project and branch (`/` focuses it; Ctrl+K stays the palette), plus a
  project chip.
- [ ] The order holds while the pointer is over the grid or a reply box has focus, and re-sorts on leave or blur; moves
  animate for 150 ms (none under reduced motion).

**RED tests (core):** `peek_keeps_the_last_user_text`. **(UI):** `pane_shows_your_last_message`,
`filter_matches_title_project_and_branch`, `order_holds_while_the_pointer_is_over_the_grid`.
**Verify:** the core peek tests, `export_bindings`, the grid Vitest files, typecheck, screenshots (`?scenario=many`).

### Task M29-T35 (U): Settings inside the shell

**Size:** M. **Depends:** T03, T05, T16 (`App.tsx`, `layout.css`), T23 (`settings.css`).
**Files:** `ui/src/app/{App.tsx, layout.css, Shell.test.tsx}`, `ui/src/features/settings/{SettingsPage.tsx, settings.css,
SettingsPage.test.tsx}`, SPEC S-SE-2, S-SH-2, TRACEABILITY, this plan, ROADMAP.

Today: Settings replaces the window; the title bar, sidebar and status bar are not drawn, so the needs-you count and every
state glyph disappear (`app/App.tsx:201-204,214,217`). Reference: `src/renderer/src/app-shell/AppWorkspaceShell.tsx:146`,
`src/renderer/src/assets/main.css:1834-1858` (Settings is a page inside the shell; the title bar and status bar stay).

**Interfaces:** `App` renders `SettingsPage` in the main area (beside the title bar and the status bar) instead of replacing the shell; `SettingsPage` keeps its props.

- [ ] Settings renders in the main area; the title bar (with the strip, nothing selected) and the status bar stay; the app
  sidebar is hidden while Settings shows its own.

**RED tests:** `settings_keeps_the_title_bar_and_status_bar`, `needs_you_count_stays_visible_in_settings`.
**Verify:** the app and settings Vitest files, typecheck, screenshots, light and dark, and 960×816.

### Task M29-T36 (U): Request cards wait in the composer's place

**Size:** M. **Depends:** T19, T22, T28 (`composer.css`).
**Files:** `ui/src/features/chat/{ChatView.tsx, Transcript.tsx, PermissionCard.tsx, QuestionCard.tsx, HintLine.tsx,
composer.css, ChatView.dock.test.tsx (new)}`, SPEC S-CH-7, S-CH-8, S-CH-11, TRACEABILITY, this plan, ROADMAP.

Today: the open permission or question card is drawn inside the transcript and can scroll out of view; the composer says
"Trả lời yêu cầu ở trên" (`Transcript.tsx:122-125`, `Composer.tsx:235-237`). Reference:
`native-chat/NativeChatStructuredSession.tsx:330-362`, `native-chat/prompts/NativeChatApprovalCard.tsx:294`.

**Interfaces:** New in `ChatView.tsx`: `export function dockedRequest(blocks: Block[]): PermissionBlock | QuestionBlock | null` (the newest unanswered one). `Transcript` gains `docked?: string` (that request's item id) and does not draw it twice. `PermissionCard` and `QuestionCard` keep their props.

- [ ] The newest open request sits between the stall notice and the composer, its content capped at 288 px and scrolling;
  the composer folds to one line while it waits; the answered line stays in the transcript. A/D, the countdown and the
  risky-command rule are unchanged.

**RED tests:** `open_request_docks_above_the_composer`. **Kept green:** `answered_request_stays_in_the_transcript`,
`risky_command_is_still_never_allowed_by_one_key`.
**Verify:** the chat Vitest files, typecheck, screenshots of "Đẩy nhánh lên remote", light and dark.

### Task M29-T37 (U): Links in replies and in the Files reader open in the browser

**Size:** S. **Depends:** T07 (`MessageBubble.tsx`), T31 (the file view).
**Files:** `ui/src/features/chat/{MessageBubble.tsx, MessageBubble.links.test.tsx (new)}`,
`ui/src/features/files/FilePage.links.test.tsx (new)`, SPEC S-CH-2 and S-DT-7, TRACEABILITY, this plan, ROADMAP.

Today: a click on a link copies its address (`MessageBubble.tsx:55-74`); the Files reader renders Markdown with the same
`components` (`files/FilePage.tsx:15,151`), so it copies too. `api.openUrl` exists and accepts http and https only.
Reference: `native-chat/markdown/NativeChatMarkdown.tsx:241-270`, `native-chat/links/actions/use-native-chat-file-link-click.ts:25-90`.

**Interfaces:** No new export: the `a` renderer in `MessageBubble.tsx` calls `api.openUrl(href)` for http and https.

- [ ] A click on an http(s) link, in a reply or in a Markdown file in the Files reader, calls `api.openUrl` (owner answer
  6); the tooltip says where it goes; any other scheme still copies.

**RED tests:** `http_link_opens_in_the_browser`, `files_reader_link_opens_in_the_browser`. **Kept green:**
`other_links_still_copy`.
**Verify:** the chat and files Vitest files, typecheck.

### Task M29-T38 (U+config): A smaller window, and the open sidebar down to 720 px

**Size:** S–M. **Depends:** T35 (`App.tsx`), T15 (`sidebar.css`).
**Files:** `src-tauri/tauri.conf.json` (`minWidth`, `minHeight`), `ui/src/app/{App.tsx, P3Shell.test.tsx,
windowSize.test.ts (new)}`, `ui/src/features/sidebar/sidebar.css`, SPEC S-SH-2, DESIGN.md (the smallest case),
TRACEABILITY, this plan, ROADMAP.

Today: the window cannot be narrower than 960×600 (`src-tauri/tauri.conf.json:20-21`), so it cannot snap to half of a
1536 px screen; below 1000 px the sidebar becomes a 60 px rail with no session rows (`app/App.tsx:89-95`,
`state/ui.ts:403-404`). Reference: `src/main/window/main-window/main-window-visual-lifecycle.ts:99-100` (600×400),
`src/renderer/src/store/slices/ui/ui-slice-hydration-sanitizers.ts:29,97` (no collapse by width).

**Interfaces:** No new export: the `matchMedia("(max-width: 999px)")` in `App.tsx` becomes `719px`; `tauri.conf.json` gets the new `minWidth` and `minHeight`.

- [ ] Minimum 720×480 (owner answer 7); the open sidebar stays down to 720 px and becomes the rail only below that
  (Ctrl+B still pins it open, as today). The sidebar's rows stay readable at its smallest width.

**RED tests:** `sidebar_stays_open_at_800px`, `sidebar_becomes_the_rail_below_720px`, `window_minimum_is_720_by_480` (reads
`tauri.conf.json`).
**Verify:** the app Vitest files, typecheck, screenshots at 768×816 and 960×816.

### Task M29-T39 (U): Code colouring

**Size:** M–L. **Depends:** T07 (code blocks), T08 (the diff page), T31 (the file view); also T17 (`ToolRunGroup.tsx`,
`TurnDiff.tsx`), T25 (`tokens.css`) and T37 (`MessageBubble.tsx`), which edit the same files first.
**Files:** `ui/package.json`, `ui/package-lock.json`, `docs/architecture/ARCHITECTURE.md` §1,
`ui/src/ui/highlight/{languages.ts (new), highlight.ts (new), Highlighted.tsx (new), highlight.css (new),
highlight.test.ts (new), Highlighted.test.tsx (new)}`, `ui/src/styles/{tokens.css, tokens.test.ts}` (the `--syntax-*`
tokens), `ui/src/features/chat/{MessageBubble.tsx (CodeBlock), ToolRunGroup.tsx (the diff part), TurnDiff.tsx}`,
`ui/src/features/changes/DiffView.tsx`, `ui/src/features/files/FilePage.tsx` (CodeView), DESIGN_SYSTEM (syntax colours),
SPEC S-CH-2, S-CG-2, S-DT-7, TRACEABILITY, this plan, ROADMAP.

Today: code blocks, diffs and files are monochrome (`MessageBubble.tsx:24-49`, `changes/DiffView.tsx:9-25`,
`files/FilePage.tsx:31-42`); ARCHITECTURE §1 allows CodeMirror 6 only for the SQL editor, as a lazy chunk. Reference:
`native-chat/markdown/code/NativeChatHighlightedCode.tsx:1-30`. The owner approved a dependency on 08/12/2026 (question 1).

**Interfaces:**
```ts
// ui/src/ui/highlight/languages.ts: one dynamic import() per language, no static import of a language pack
export type LanguageId = "javascript" | "typescript" | "jsx" | "tsx" | "rust" | "python" | "json" | "markdown" | "css"
  | "html" | "yaml" | "sql" | "shell" | "powershell" | "toml" | "diff";
export function languageOf(nameOrPath: string): LanguageId | null; // fence names ("ts", "rs", "sh", "ps1"…) and extensions
export function loadLanguage(id: LanguageId): Promise<Parser>;     // Parser from @lezer/common
// ui/src/ui/highlight/highlight.ts
export const HIGHLIGHT_MAX_CHARS = 100_000;
export const HIGHLIGHT_MAX_LINES = 2_000;
export type Span = { from: number; to: number; className: string }; // className: "tok-keyword", "tok-string", …
export async function highlight(code: string, language: LanguageId | null): Promise<Span[] | null>; // null: stay plain
// ui/src/ui/highlight/Highlighted.tsx: plain text first, coloured spans once the language has loaded
export function Highlighted(props: { code: string; language: string | null }): JSX.Element;
```

- [ ] Add, with exact pinned versions that match the `@codemirror/language` the app ships: `@codemirror/lang-javascript`,
  `lang-rust`, `lang-python`, `lang-json`, `lang-markdown`, `lang-css`, `lang-html`, `lang-yaml`,
  `@codemirror/legacy-modes` (shell, PowerShell, TOML, diff through `StreamLanguage`) and `@lezer/highlight`. SQL reuses
  the `lang-sql` already shipped. ARCHITECTURE §1 gets their row: "Code colouring (chat code blocks, diffs, file view;
  one lazy chunk per language) — owner-approved 08/12/2026". Nothing is fetched from the network.
- [ ] `highlight` parses with the language's Lezer parser and colours with `highlightTree` and a `tagHighlighter` that
  maps tags to `tok-*` classes. An unknown language, or code over 100 000 characters or 2 000 lines, stays plain.
- [ ] `Highlighted` shows the plain text at once and swaps in the spans when they are ready, with the same font and line
  height (no layout shift). While a reply streams, its open code block stays plain and is coloured when the block ends.
- [ ] Chat code blocks, the diff page, the chat's edit and turn diffs and the file view use it. Diff lines are coloured line
  by line with the file's language, over the add and delete fills; wrap, find marks (M29-T31) and line numbers keep
  working.
- [ ] `--syntax-keyword`, `--syntax-string`, `--syntax-number`, `--syntax-comment`, `--syntax-function`, `--syntax-type`
  and `--syntax-property` in `tokens.css` for light and dark; `highlight.css` maps the `tok-*` classes to them. Each
  reaches 4.5:1 on `--code-surface`, `--background` and the diff fills. DESIGN_SYSTEM lists them as the one place where
  colour does not mean state.

**RED tests:** `rust_block_is_coloured`, `unknown_language_stays_plain`, `code_over_the_size_cap_stays_plain`,
`every_syntax_colour_reaches_4_5_to_1_in_light_and_dark`, `languages_load_as_lazy_chunks_only`,
`diff_lines_keep_their_fill_and_gain_colours`. **Kept green:** `file_view_find_marks_survive_colouring`.
**Verify:** the ui, chat, changes and files Vitest files, typecheck, `traceability --check`, screenshots of "Tối ưu truy
vấn" (SQL), "UAT-95" (a Dart block stays plain), the diff page of `orders.sql` and a Rust file in the file view, light and
dark.

## Owner questions

Answered by the owner on 08/12/2026 (evening).

1. **Code colouring.** Colour in code blocks, diffs and the file view needs a new dependency (CodeMirror language packs or
   a highlighter); ARCHITECTURE §1 lists none. Approve one, or keep monochrome?
   **Answer:** yes, add a dependency. The CEO chose the CodeMirror 6 family the app already ships for the SQL editor (MIT,
   same maintainers): the `@codemirror/lang-*` packs for the languages agents print most (JavaScript and TypeScript, Rust,
   Python, JSON, Markdown, CSS, HTML, YAML), shell, PowerShell, TOML and diff through `@codemirror/legacy-modes`, and
   `@lezer/highlight` for static colouring of chat code blocks. Exact pinned versions, every language a lazy chunk, no
   network, colours from the theme tokens. Task: M29-T39.
2. **Grey levels and text contrast (M29-T25).** (a) keep 4.5:1 for all text, raise the main text to about `#e6e6e9` and
   keep two text levels (recommended); or (b) allow a fainter third level below 4.5:1 for decorative text, as the
   reference app does.
   **Answer:** (a): 4.5:1 for all text, main text about `#e6e6e9`, two text levels.
3. **Label weight.** DESIGN.md sets 400 for interface text. The reference app sets every button, tab, toggle and badge
   label at 500. Move those labels to 500?
   **Answer:** yes: button, tab, toggle and badge labels at 500. M29-T26 does it and changes DESIGN.md.
4. **Settings inside the shell (M29-T35):** the title bar and the status bar (with "n cần bạn") stay while Settings is
   open. Yes or no?
   **Answer:** yes; the title bar and the status bar stay.
5. **Request cards in the composer's place (M29-T36)** instead of inside the transcript. Yes or no?
   **Answer:** yes.
6. **Links in replies (M29-T37)** open in the default browser (http and https only) instead of copying. And in the Files
   reader too?
   **Answer:** they open in the default browser, http and https only, in replies and in the Files reader.
7. **Window size (M29-T38):** minimum 720×480 (or 600×400 like the reference app), with the open sidebar kept down to
   720 px?
   **Answer:** minimum 720×480; the open sidebar is kept down to 720 px.
8. **Agent marks:** replace the home-made Claude and Codex glyphs with the vendors' monochrome marks (their usage rules
   need checking)?
   **Answer:** keep our own glyphs for now (the vendors' usage rules are not checked).
9. **Not planned unless asked:** the full output and exit code of a command (core storage), "quick look" from Split view
   (Space), split terminals inside a session, Push from Changes, a rich editor with pills, dictation, "Send all" in the
   queue, editing files from the tree, Reply / Fork / Rewind per message, a per-category context breakdown.
   **Answer:** they stay not planned.
10. **When:** does wave 2 wait before 0.3.0, or ship after it (recommended: after, in 0.4.0, beside M27)?
    **Answer:** after 0.3.0.

## Left to other plans

- **M27** (`M27-worktree-workspace.md`): the tab model and terminal tabs (M27-T01, T02), "+" and its new-tab menu (T03),
  history entries as (workspace, tab), the sidebar card-per-worktree structure (T13–T17, after the owner's OK on the mock
  in T09; with the grey mark on the other sessions of a folder workspace), the model in a compact agent row's tooltip
  (T14), dragging in the sidebar, and the tab strip's leftovers from the M28-T11 review (scroll thumb, docking, drag model,
  hover card, status-coloured diff names: M27-T02, T03). Renaming a tab is in M27's "Later" list.
- **M18 (already planned):** ↑ prompt history (M18-T02; TRACEABILITY's S-UX-4 line points at M18-T17 by mistake), create
  progress (M18-T07), the first message (M18-T09, T10), Ctrl+F in the transcript and edit-and-resend (M18-T15), "Xem tất
  cả" for changes (M18-T22).
- **Later, no visible change:** type and weight tokens (`--text-*`) and moving the feature stylesheets' 65 restyles of
  shared primitives into variants; the switch speed between workspaces (keep visited views mounted, prefetch on hover)
  belongs to a no-freeze wave and needs measuring first.

## The M28 "Later" list

| Item | Here |
|---|---|
| Sidebar polish | M29-T15 |
| The status bar | M29-T02 |
| Settings inside the shell | M29-T35, with M29-T03 first |
| Toasts above the status bar | M29-T02 |
| Diff page navigation | M29-T08 |
| Changes panel group actions | M29-T09 |
| Terminal find and right-click menu | M29-T10 |
| One custom Select | M29-T13, T23, T24 |
| Grey levels and text contrast | M29-T25 |
| Icons | M29-T29 |
| Code colouring | M29-T39 |

## Gap list

Checked on `main` 1ff6542d. Our paths start at `ui/src/` unless they start with `crates/`, `src-tauri/` or `docs/`.
Reference paths (tag v1.4.295) start at `src/renderer/src/components/` unless they start with `src/`. Status: **open**,
**closed** (by the M28 task named), **partial** (what is left goes to the task named), **M27**, **M18** (planned there),
**not planned** (the owner's answer to question 9), **same** (at parity or decided), **later** (see "Left to other
plans"). "q1"…"q10" name the owner's answers in "Owner questions".

### Composer

| Id | Gap | Status | Ours | Reference | Task |
|---|---|---|---|---|---|
| CM1 | Model rows named by version, older under "Thêm model" | closed M28-T05 | features/chat/AgentControls.tsx:44-53,98-108 | native-chat/session/options/controls/NativeChatModelCombobox.tsx:79-84,150-161 | – |
| CM2 | No separate Default row; a "mặc định" tag | closed M28-T05 | features/chat/AgentControls.tsx:23-25,103-106 | src/main/claude/structured/launch/claude-structured-model-catalog.ts:85,108-113 | – |
| CM3 | Live effort and Fast read back; model description | partial: no `get_settings`, no description | crates/ac-core/src/agents/claude.rs:208-216,516-531 | src/main/claude/structured/launch/claude-structured-session-options.ts:34,92-95 | T32 |
| CM4 | Chip: short effort, 24 px | partial M28-T05 | features/chat/AgentControls.tsx:219-253; toolbar.css:24-32 | native-chat/session/options/controls/NativeChatSessionOptionPickerTrigger.tsx:34-73 | T21 |
| CM5 | Effort row: same track length, neutral pressed chip | partial M28-T05 | features/chat/AgentControls.tsx:118-184; toolbar.css:64-105 | native-chat/session/options/controls/NativeChatSessionOptionRows.tsx:333-366; ui/toggle.tsx:21 | T21 |
| CM6 | Effort slider: filled track, glide, hold while saving | partial M28-T05 | features/chat/AgentControls.tsx:145-167; toolbar.css:106-145 | native-chat/session/options/controls/NativeChatEffortSlider.tsx:29-45,207-271 | T21 |
| CM7 | Stops are the model's levels, weakest first | closed M28-T05 | crates/ac-core/src/agents/mod.rs:130-135 | src/shared/agent-session/options/view/effort-level-order.ts:1-32 | – |
| CM8 | Ultracode | closed M28-T05 | features/chat/AgentControls.tsx:175-181,235-243 | src/main/claude/structured/launch/claude-structured-options.ts:148-171 | – |
| CM9 | Fast (Claude flag, Codex tier) | closed M28-T05 | crates/ac-core/src/agents/codex.rs:729-745 | src/shared/agent-session/options/codex-message-compiler.ts:31-40 | – |
| CM10 | Menu stays open after a pick; loading row | closed M28-T05 | features/chat/AgentControls.tsx:111-113,228-234 | native-chat/session/options/controls/NativeChatModelCombobox.tsx:36,126-137 | – |
| CM11 | Model search: icon, full-width strip | open | features/chat/AgentControls.tsx:71-75; toolbar.css:45-48 | ui/command-list-variants.ts:54-57; ui/command.tsx:190-230 | T20 |
| CM12 | Model row geometry | same | features/chat/toolbar.css:40-57 | ui/command.tsx:41-44 | – |
| CM13 | Mode chip named; menu rows explain | open | features/chat/ModeChip.tsx:37-66 | native-chat/session/options/controls/NativeChatPermissionModePicker.tsx:36-60,194-251 | T06 |
| CM14 | Narrow toolbar keeps one row | open | features/chat/toolbar.css:2-10,195-199 | native-chat/composer/controls/NativeChatComposerToolbar.tsx:38-123 | T06 |
| CM15 | Send / Stop: double-click guard, focus, neutral Stop, stopping state | open | features/chat/Composer.tsx:133,297-302; composer.css:67-73 | native-chat/composer/controls/NativeChatComposerActions.tsx:125-136,186-207 | T06 |
| CM16 | Send tooltip names the steer key | open | features/chat/Composer.tsx:298,306 | native-chat/composer/controls/NativeChatComposerActions.tsx:137-166 | T06 |
| CM17 | Notices above the box keep their tone | open | features/chat/HintLine.tsx:27-33,44-48 | native-chat/composer/controls/NativeChatComposerNotices.tsx:22-30,94-157 | T01 |
| CM18 | Queue as one block, tools on hover | open ("Send all": not planned) | features/chat/QueueCards.tsx:48-75 | native-chat/queue/NativeChatQueueHeader.tsx:42-124 | T20 |
| CM19 | Slash list: two lines, no-match row, translated | open | features/chat/SlashMenu.tsx:53-61; Composer.tsx:110-114 | native-chat/composer/pickers/NativeChatAutocompleteMenus.tsx:157-212 | T20 |
| CM20 | `@` file mention | same | features/chat/Composer.tsx:119-126,199-204 | native-chat/composer/pickers/NativeChatPickerParts.tsx:151 | – |
| CM21 | Paste tile; drop overlay | open | features/chat/Composer.tsx:139-159; ipc/tauri.ts:873-878 | native-chat/attachments/intake/NativeChatPaneFileDropSurface.tsx:180-205 | T22 |
| CM22 | Context ring opens on click | open (categories: later) | features/chat/AgentControls.tsx:267-292 | native-chat/usage/NativeChatContextUsageRing.tsx:133-225 | T21 |
| CM23 | Quiet focus; placeholder teaches `@` and `/` | open | features/chat/composer.css:12-42; i18n/vi.ts:339 | native-chat/composer/editor/NativeChatComposerField.tsx:265-276,337-349 | T06 |
| CM24 | ↑ recalls sent prompts | M18 (M18-T02) | features/chat/Composer.tsx:161-173,189-221 | native-chat/composer/editor/use-native-chat-composer-keydown.ts:137-144,236-252 | – |
| CM25 | Rich editor with pills | not planned (q9) | features/chat/Composer.tsx:258-289 | native-chat/composer/editor/NativeChatPromptEditor.tsx | – |
| CM26 | Dictation | not planned (q9) | – | native-chat/composer/controls/NativeChatDictationButton.tsx:6-69 | – |
| CM27 | Location line quieter; branch copies | open | ui/PromptLine.tsx:27-35; ui/PromptLine.css:2-13 | native-chat/composer/controls/NativeChatComposerWorkspace.tsx:23,85-137 | T06 |
| CM28 | Clock h:mm:ss | closed M28-T03 | features/chat/HintLine.tsx:83-88 | src/shared/native-chat/transcript/turns/native-chat-duration.ts:2-14 | – |
| CM29 | Settings' offline model list is unversioned | open | crates/ac-core/src/sessions/runtime_chat/mod.rs:376-399 | src/main/claude/structured/launch/claude-structured-model-catalog.ts:77-114 | T32 |

### Shell, tabs and sidebar

| Id | Gap | Status | Ours | Reference | Task |
|---|---|---|---|---|---|
| SH1 | Tabs per worktree | closed M28-T06, T07 | state/tabs.ts:17,95-111 | src/renderer/src/store/slices/tabs/tabs-slice-contract.ts:29-34 | – |
| SH2 | A session click adds a tab only to its workspace | closed M28-T07 | state/ui.ts:342-367 | src/renderer/src/store/slices/worktrees/session/set-active-worktree.ts:94-107 | – |
| SH3 | Files and diffs as tabs | closed M28-T08 | state/ui.ts:248-266 | src/shared/workspace-layout/tab-groups/tab-types.ts:18-30 | – |
| SH4 | Active tab, MRU, scroll per workspace | closed M28-T07 | state/tabs.ts:166-173 | src/renderer/src/store/slices/tabs/kept-worktree-surface-pruning.ts:39-43 | – |
| SH5 | Switch speed: keep visited views, prefetch on hover | later (measure first) | app/App.tsx:205-209; state/transcript.ts:11 | terminal/workbench/TerminalSplitWorkspaceSurfaces.tsx:48-61 | – |
| SH6 | Tab width and spacing | closed M28-T09, T11 | features/tabs/tabs.css:12-51 | tab-bar/strip/tab-width-rules.ts:4-6 | – |
| SH7 | Overflow buttons | closed M28-T09, T10 | features/tabs/SessionTabs.tsx:139-158 | tab-bar/strip/tab-bar-surface.tsx:128-151 | – |
| SH8 | Rename a tab; hover card | M27 (hover card: T02; rename: M27 "Later") | features/tabs/SessionTab.tsx:65-81; TabMenu.tsx:89-99 | tab-bar/terminal-tabs/SortableTab.tsx:209-215,329-356 | – |
| SH9 | Ctrl+Tab list | closed M28-T09 | features/tabs/TabSwitcher.tsx:24-81 | tab-bar/recent-switcher/RecentTabSwitcherOverlay.tsx:37-46 | – |
| SH10 | Reopen a closed tab | closed M28-T09 | features/tabs/tabKeys.ts:69-75 | src/shared/keybindings/definitions-core-2.ts:170-175 | – |
| SH11 | Alt+1–9, Ctrl+1–9, Ctrl+W | closed M28-T09 | features/tabs/tabKeys.ts:86-107 | src/shared/keybindings/definitions-core-2.ts:140-145,238-250 | – |
| SH12 | "+" creates in this worktree | M27 (T03) | app/TitleBar.tsx:33-35 | tab-bar/strip/tab-bar-surface.tsx:219-241 | – |
| SH13 | Minimum window 960×600 | open (q7: 720×480) | src-tauri/tauri.conf.json:20-21 | src/main/window/main-window/main-window-visual-lifecycle.ts:99-100 | T38 |
| SH14 | Rail below 1000 px | open (q7: rail below 720 px) | app/App.tsx:89-95; state/ui.ts:403-404 | src/renderer/src/store/slices/ui/ui-slice-hydration-sanitizers.ts:29,97 | T38 |
| SH15 | Settings inside the shell | open (q4: yes) | app/App.tsx:201-204,214,217 | src/renderer/src/assets/main.css:1834-1858 | T35 |
| SH16 | Home screen: what waits, key list | open | app/App.tsx:268-292 | onboarding/landing/Landing.tsx:235-285 | T05 |
| SH17 | Title bar: strip on the pane surface, history over the sidebar | open | app/TitleBar.tsx:27-44; titlebar.css:2-12 | src/renderer/src/app-shell/chrome/TitlebarLeftControls.tsx:218-250 | T16 |
| SH18 | Selected card follows the active tab | partial (folder-workspace mark: M27) | features/sidebar/SessionCard.tsx:97,106 | src/renderer/src/assets/main.css:2889-2914 | – |
| SH19 | Sleeping cards dimmed | open | features/sidebar/cards.css:2-24 | src/renderer/src/assets/main.css:3097-3105 | T15 |
| SH20 | Double-click a card edits | open | features/sidebar/SessionCard.tsx:128-162 | sidebar/workspace-card/controller/use-worktree-card-activation-actions.ts:170-186 | T15 |
| SH21 | Drag in the sidebar | M27 / later | features/sidebar/Sidebar.tsx | sidebar/worktree-list/rows/SectionHeader.tsx:276-325 | – |
| SH22 | Sticky project header | open | features/sidebar/sidebar.css:128 | sidebar/worktree-list/rows/SectionHeader.tsx:195-205 | T15 |
| SH23 | Project row shows what waits | open | features/sidebar/ProjectRow.tsx:56-58 | sidebar/worktree-list/rows/SectionHeader.tsx:249,329-380 | T15 |
| SH24 | Model in the card tooltip | M27 (T14) | features/sidebar/SessionCard.tsx:127 | sidebar/workspace-card/activity/worktree-card-compact-agent-row.tsx:210-221 | – |
| SH25 | One bottom icon row | open | features/sidebar/Sidebar.tsx:550-557 | sidebar/chrome/SidebarToolbar.tsx:37-50 | T15 |
| SH26 | Sidebar keys | same | app/sessionKeys.ts:71-93 | sidebar/worktree-list/navigation/use-keyboard.ts:290-303 | – |
| SH27 | Status bar without boxes; right-click menu | open | features/statusbar/statusbar.css:10,12,33 | status-bar/StatusBarSurface.tsx:86-87,165 | T02 |
| SH28 | Palette rows: age, "đang mở" | partial M28-T09 | features/palette/search.ts:124-125,147-154 | worktree-jump/rows/worktree-jump-palette-worktree-row.tsx:88-140 | T30 |
| SH29 | Palette "Tab đang mở" | closed M28-T09 | features/palette/search.ts:104-131 | worktree-jump/worktree-jump-palette-model.ts:120-125 | – |
| SH30 | History keys; (workspace, tab) entries | partial (keys: T30; entries: M27) | features/settings/shortcuts.ts:33-34; state/nav.ts:22-28 | src/shared/keybindings/definitions-core-2.ts:52-67 | T30 |
| SH31 | Split panes inside a workspace | not planned (q9) | features/grid/SplitView.tsx | tab-group/drag/tab-drop-zone.ts:18-83 | – |

### Transcript and team

| Id | Gap | Status | Ours | Reference | Task |
|---|---|---|---|---|---|
| TR1 | Scroller spans the pane, thin scrollbar | open | features/chat/chat.css:68-80 | native-chat/NativeChatTranscriptViewport.tsx:66 | T14 |
| TR2 | Neutral round jump button, focus kept | open | features/chat/Transcript.tsx:373-381,444-449 | native-chat/viewport/scroll/NativeChatJumpToLatest.tsx:15-48 | T14 |
| TR3 | Following stops on the reader's input | open | features/chat/Transcript.tsx:359-372 | native-chat/viewport/scroll/native-chat-autoscroll.ts:45-113 | T14 |
| TR4 | Live status line under the running prompt | partial M28-T03 | features/chat/group.ts:154-193; TurnReceipt.tsx:41-58 | native-chat/conversation/turns/NativeChatWorkingStatus.tsx:48-167 | T19 |
| TR5 | Limit and retry in the live line | partial M28-T03 (retry: needs a recording) | features/chat/HintLine.tsx:64-104; group.ts:540 | native-chat/messages/reasoning/NativeChatTurnActivityLine.tsx:56-150 | T19 |
| TR6 | Activity rows' spacing | partial M28-T03 | features/chat/chat.css:290-346 | native-chat/messages/rows/NativeChatTranscriptRow.tsx:179 | T18 |
| TR7 | Copy, time, "to top" on a reply | open | features/chat/MessageBubble.tsx:89-120 | native-chat/messages/actions/NativeChatAgentControls.tsx:10-72 | T04 |
| TR8 | Message times | open | features/chat/MessageBubble.tsx:89-120 | native-chat/messages/rows/NativeChatMessageTimestamp.tsx:24-68 | T04 |
| TR9 | User bubble look; long prompts fold | open | features/chat/chat.css:140-148 | native-chat/messages/rows/NativeChatUserMessageFold.tsx:13-114 | T04 |
| TR10 | Headings rank; quiet link underline | open | features/chat/chat.css:207-212,225-229 | native-chat/markdown/native-chat-markdown.css:14-38 | T07 |
| TR11 | Links open | open (q6: browser, replies and Files reader) | features/chat/MessageBubble.tsx:55-74 | native-chat/markdown/NativeChatMarkdown.tsx:241-270 | T37 |
| TR12 | Code block: wrap, icon copy | open | features/chat/MessageBubble.tsx:24-49 | native-chat/markdown/code/NativeChatCodeBlock.tsx:52-170 | T07 |
| TR13 | Syntax colours | open (q1: yes) | features/chat/ToolRunGroup.tsx:196-212 | native-chat/markdown/code/NativeChatHighlightedCode.tsx:1-30 | T39 |
| TR14 | Streaming fade | open | features/chat/MessageBubble.tsx:92-102 | native-chat/markdown/native-chat-markdown.css:81-102 | T07 |
| TR15 | Tool run as a ghost row | closed M28-T03 | features/chat/ToolRunGroup.tsx:281-297 | native-chat/tools/runs/NativeChatToolRun.tsx:170-219 | – |
| TR16 | Run sentence ("Read 3 files") | same (the owner chose one row per call, M28) | features/chat/ToolRunGroup.tsx:106-121 | native-chat/tools/runs/native-chat-tool-run-label.ts:18-64 | – |
| TR17 | Each call opens on its own | closed M28-T03 | features/chat/ToolRunGroup.tsx:142-189 | native-chat/tools/lines/NativeChatToolLine.tsx:36-183 | – |
| TR18 | Command output | partial M28-T03 (full output: not planned, q9) | features/chat/ToolRunGroup.tsx:182-192 | native-chat/tools/lines/NativeChatToolOutput.tsx:78-110 | – |
| TR19 | Exit code | not planned (q9) | bindings/AgentEvent.ts:13 | native-chat/tools/lines/NativeChatToolAnnotations.tsx:31-56 | – |
| TR20 | Edit rows: counts, line numbers, copy | partial M28-T03 | features/chat/ToolRunGroup.tsx:123-124,178-181,196-212 | native-chat/tools/diffs/NativeChatDiffCard.tsx:31-130 | T17 |
| TR21 | Turn changes closed by default | open | features/chat/Transcript.tsx:110-121 | native-chat/tools/diffs/NativeChatTurnDiffRollup.tsx:45-151 | T17 |
| TR22 | Thinking body | partial M28-T03 | features/chat/Transcript.tsx:35-49 | native-chat/messages/reasoning/NativeChatReasoningRow.tsx:54-90 | T18 |
| TR23 | Error row | open | features/chat/Transcript.tsx:51-59,91-95 | native-chat/messages/notices/NativeChatNoticeRow.tsx:286-330 | T01 |
| TR24 | Request card in the composer's place | open (q5: yes) | features/chat/Transcript.tsx:122-125 | native-chat/NativeChatStructuredSession.tsx:330-362 | T36 |
| TR25 | Question card keys | open | features/chat/QuestionCard.tsx:100-159 | native-chat/prompts/use-native-chat-question-keys.ts:6-90 | T19 |
| TR26 | Sub-agents as quiet rows | open | features/chat/TaskCard.tsx:25-86; TaskGroup.tsx:43 | native-chat/subagents/NativeChatSubagentRun.tsx:61-177 | T18 |
| TR27 | Sub-agent sheet | same (the disclosure holds every step) | features/chat/TaskGroup.tsx:28-37 | native-chat/subagents/NativeChatSubagentSheet.tsx:10-120 | – |
| TR28 | Team calls: message opens, wait result | partial M28-T04 | features/team/TeamEventRow.tsx:26-72 | native-chat/messages/rows/NativeChatAgentMessageCard.tsx:63-133 | T19 |
| TR29 | Worker pill replaces the strip | closed M28-T04 | features/team/WorkerDock.tsx:72-161 | native-chat/tools/tasks/dock/WorkerDockPill.tsx:62-140 | – |
| TR30 | Team header band | closed M28-T04 | features/team/WorkerDock.tsx:146 | – | – |
| TR31 | Workers in the sidebar | same (sub-agent chip: M27) | features/sidebar/SessionCard.tsx:213-247 | sidebar/workspace-card/activity/worktree-card-compact-agent-row.tsx:180-354 | – |
| TR32 | Find in the chat; message rail | M18 (M18-T15); rail later | – | native-chat/viewport/find/use-native-chat-host-find.ts:61 | – |
| TR33 | Disclosure motion | partial M28-T03 | features/chat/chat.css:304-310,335-336 | native-chat/messages/disclosure/NativeChatExpandable.tsx:4-15 | T18 |
| TR34 | Team strip removed | closed M28-T04 | features/team/MeetingView.tsx:32-70 | native-chat/subagents/NativeChatStructuredDock.tsx:7-48 | – |

### Split view, terminal and other screens

| Id | Gap | Status | Ours | Reference | Task |
|---|---|---|---|---|---|
| SC1 | Equal pane heights | closed M28-T01 | features/grid/grid.css:69-81 | dashboard/board/AgentKanbanBoard.tsx:74,84-87 | – |
| SC2 | Title takes the free width | closed M28-T01 | features/grid/grid.css:106-112 | dashboard/board/AgentKanbanCard.tsx:240-254 | – |
| SC3 | Permission command block | closed M28-T01 | features/grid/GridPane.tsx:92-98 | dashboard/board/AgentKanbanCard.tsx:264-269 | – |
| SC4 | Relative age; wait time | open | features/grid/GridPane.tsx:126 | dashboard/board/AgentKanbanCard.tsx:26-42,327-331 | T11 |
| SC5 | Unread weight | open | features/grid/grid.css:116-126 | dashboard/board/AgentKanbanCard.tsx:245-249 | T11 |
| SC6 | Needs-you edge | open | features/grid/grid.css:89-104 | dashboard/board/AgentKanbanCard.tsx:228-233 | T11 |
| SC7 | Pane hover | open | features/grid/grid.css:89-104 | dashboard/board/AgentKanbanCard.tsx:229-232 | T11 |
| SC8 | Your last message on the pane | open | features/grid/GridPane.tsx:106-107 | dashboard/board/AgentCardLastMessages.tsx:22-48 | T34 |
| SC9 | Quick look | not planned (q9) | features/grid/SplitView.tsx:207 | dashboard/terminal-preview/AgentTerminalDialog.tsx:142-160 | – |
| SC10 | Reply field with `›` | open | features/grid/GridPane.tsx:149-158 | dashboard/board/AgentKanbanCard.tsx:235-270 | T11 |
| SC11 | Grid width and padding | open | features/grid/grid.css:71-81 | dashboard/board/AgentKanbanBoard.tsx:268-270 | T11 |
| SC12 | Space under the grid | closed M28-T01 | features/grid/grid.css:71-78 | dashboard/board/AgentKanbanBoard.tsx:84-91 | – |
| SC13 | Empty filter | open | features/grid/SplitView.tsx:245-246 | dashboard/board/AgentKanbanBoard.tsx:88-91 | T11 |
| SC14 | Filter field and project chip | open | features/grid/SplitView.tsx:227-233 | dashboard/board/AgentKanbanBoard.tsx:160-179,255-267 | T34 |
| SC15 | Keys repeated as a toast | open | features/grid/SplitView.tsx:234-243 | dashboard/board/AgentKanbanBoard.tsx:232-267 | T11 |
| SC16 | Order holds still | open | features/grid/layout.ts:32-36 | dashboard/board/AgentKanbanCard.tsx:224-225 | T34 |
| SC17 | Terminal find bar | open | features/terminal/terminal.css:43-46; TerminalView.tsx:335 | terminal-pane/search/TerminalSearch.tsx:140-219 | T10 |
| SC18 | Terminal right-click menu | open | features/terminal/TerminalView.tsx:603-617 | terminal-pane/context-menu/TerminalContextMenu.tsx:224-391 | T10 |
| SC19 | Exit card | open | features/terminal/TerminalView.tsx:887-901 | terminal-pane/process-exit/TerminalProcessExitOverlay.tsx:34-57 | T10 |
| SC20 | Even inner margin | open | features/terminal/terminal.css:19-26 | terminal-pane/appearance/terminal-appearance.ts:198-199 | T10 |
| SC21 | Split terminals in a session | not planned (q9) | features/terminal/TerminalStack.tsx:11-76 | tab-group/TabGroupSplitNodeTree.tsx:73-110 | – |
| SC22 | Settings ✕ beside the window ✕ | open | features/settings/SettingsPage.tsx:169-171 | settings/navigation/SettingsSidebar.tsx:240-252 | T03 |
| SC23 | Settings rows sized to content | open | features/settings/settings.css:54,56 | settings/form-controls/SettingsFormControls.tsx:48-73 | T03 |
| SC24 | Settings group heading 15/21 | open | features/settings/settings.css:49 | settings/section-layout/SettingsGroup.tsx:103-105 | T03 |
| SC25 | Settings keeps the status bar | open (q4: yes) | app/App.tsx:204,217 | src/renderer/src/app-shell/AppWorkspaceShell.tsx:146 | T35 |
| SC26 | Create dialog height and label rows | partial M28-T02 | features/create/create.css:6; ui/modal.css:17 | new-workspace/composer/NewWorkspaceComposerModal.tsx:95 | T12 |
| SC27 | Create progress | M18 (M18-T07) | features/create/CreateWorktreeDialog.tsx:314-381 | worktree-creation/WorktreeSetupSteps.tsx:13-112 | – |
| SC28 | Create footer: reason, spinner, create more | open | features/create/CreateWorktreeDialog.tsx:422-439 | new-workspace/composer/NewWorkspaceComposerFooter.tsx:38-93 | T12 |
| SC29 | "Tạo từ" mode tabs | same (the reference has mode tabs too) | features/create/CreateWorktreeDialog.tsx:555-562 | new-workspace/source-search/SmartWorkspaceSourceTabs.tsx:6-70 | – |
| SC30 | First message in the dialog | M18 (M18-T09, T10) | features/create/CreateWorktreeDialog.tsx:453-808 | new-workspace/composer/NewWorkspaceComposerModal.tsx:144 | – |
| SC31 | Changes group actions and collapse | open | features/changes/FileList.tsx:66-73 | right-sidebar/source-control/listing/section-header.tsx:33-78 | T09 |
| SC32 | Changes row counts and menu | open | features/changes/FileList.tsx:82-140 | right-sidebar/source-control/listing/uncommitted-entry-row.tsx:101-272 | T33 |
| SC33 | Commit box grows; key shown | open (Push: not planned, q9) | features/changes/CommitBox.tsx:72-81 | right-sidebar/source-control/commit/commit-message-rows.ts:3-5 | T09 |
| SC34 | Raw git headers in diffs | open | features/changes/diff.ts:12-17,36-39 | editor/diff/monaco-view/DiffViewer.tsx | T08 |
| SC35 | Diff page: next, previous, Stage | open | features/changes/DiffPage.tsx:57-75 | editor/panel/header/EditorPanelHeader.tsx:263-297 | T08 |
| SC36 | Syntax colour in diffs and files | open (q1: yes) | features/changes/DiffView.tsx:9-25; features/files/FilePage.tsx:31-42 | src/renderer/src/components/editor/monaco (package: monaco-editor) | T39 |
| SC37 | All changes on one page | M18 (M18-T22) | features/changes/DiffPage.tsx:23-76 | editor/combined-diff/CombinedDiffViewer.tsx | – |
| SC38 | File view: find, wrap | open | features/files/FilePage.tsx:31-42,166-178 | editor/monaco/file-editor-word-wrap-options.ts | T31 |
| SC39 | Tree menu: relative path, reveal | open (edits: not planned, q9) | features/files/FilesView.tsx:93-105 | right-sidebar/file-explorer/panel/file-explorer-row-context-menu.tsx:157-271 | T31 |
| SC40 | Home screen | open | app/App.tsx:267-293 | onboarding/landing/Landing.tsx:238-290 | T05 |
| SC41 | Onboarding badge and first focus | open | features/accounts/accounts.css:63; features/onboarding/OnboardingDialog.tsx:159-170 | onboarding/NotificationStep.tsx:159 | T05 |
| SC42 | Toasts above the status bar | open | ui/flash.css:2 | ui/sonner.tsx:49-53,100-103 | T02 |
| SC43 | Toast close, pause, cap, exit | open | ui/flash.tsx:25-36,83 | src/renderer/src/App.tsx:163 | T02 |

### Visual system

| Id | Gap | Status | Ours | Reference | Task |
|---|---|---|---|---|---|
| VS1 | Menu surface: edge, radius, shadow, motion | closed M28-T02 | ui/primitives.css:222; ui/menu.css:10-17 | ui/menu-surface.ts:3 | – |
| VS2 | Menu row radius 8; danger focus fill | partial M28-T02 | ui/menu.css:28,38,42,49 | ui/menu-item.ts:21-47 | T26 |
| VS3 | Separators, labels, plain shortcuts | closed M28-T02 | ui/menu.css:48,58,59 | ui/menu-item.ts:104-119 | – |
| VS4 | Dialog edge, shadow, compact size | closed M28-T02 (✕ disc: T26) | ui/modal.css:19-54 | ui/dialog.tsx:58-63,196-199 | T26 |
| VS5 | Toast: lifted surface, exit, padding | partial M28-T02 | ui/flash.css:3,11 | src/renderer/src/assets/main.css:790-804 | T02 |
| VS6 | Tooltip slide | partial M28-T02 | ui/primitives.css:316-326 | ui/tooltip.tsx:54-58 | T26 |
| VS7 | Toolbar button size; xs radius | open (q3: labels 500) | ui/primitives.css:55,64,72; app/titlebar.css:3,21 | ui/button.tsx:21,128,147,162 | T26 |
| VS8 | Field edges | closed M28-T02 | ui/primitives.css:102,111 | ui/input.tsx:35,88 | – |
| VS9 | One Select | open | ui/primitives.css:118-135; 34 native lists in 20 files | ui/select.tsx:60-61,93,134 | T13, T23, T24 |
| VS10 | Radio primitive | open | features/create/create.css:29; features/hosts/RebootDialog.tsx:209,211 | ui/radio-group.tsx:26,69-70 | T13 |
| VS11 | Switch size and quiet off track | open | ui/primitives.css:153-173 | ui/switch.tsx:7-12 | T26 |
| VS12 | One slider | open | features/settings/panes/terminal/terminal-settings.css:9 and three more | ui/slider.tsx:35-47 | T27 |
| VS13 | Tab and segmented label weight | open (q3: 500) | ui/primitives.css:203-215; features/tabs/tabs.css:33 | ui/tabs.tsx:34-37,71-77 | T26 |
| VS14 | Badge size | open (q3: 500) | ui/primitives.css:175-186 | ui/badge.tsx:8,21-30 | T26 |
| VS15 | Key cap | partial M28-T02 | ui/primitives.css:198 | ui/ShortcutKeyCombo.tsx:15,68 | T26 |
| VS16 | Scrollbar thumb | open | styles/base.css:68-83 | src/shared/styles/scrollbar-sleek.css:3-52 | T26 |
| VS17 | One spinner | open | features/accounts/accounts.css:8-9 and four more | ui/LoadingSpinner.tsx:12-29 | T28 |
| VS18 | One popover surface | open | features/chat/composer.css:138-153 and five more | ui/popover.tsx:28,34 | T28 |
| VS19 | Card radius 12 | open | ui/primitives.css:216 | ui/card.tsx:7,12 | T26 |
| VS20 | Translucent edges in dark | closed M28-T02 | styles/tokens.css:163-164 | src/renderer/src/assets/main.css:552-554 | – |
| VS21 | One shadow per role | closed M28-T02 | styles/tokens.css:159-162 | ui/dialog.tsx:196 | – |
| VS22 | Surface ladder; translucent hover | open | styles/tokens.css:108-194 | src/renderer/src/assets/main.css:524-561 | T25 |
| VS23 | Text contrast; meta equals muted | open (q2: option a) | styles/tokens.css:109,124,168 | src/renderer/src/assets/main.css:526,560 | T25 |
| VS24 | Type and weight tokens | later (no visible change) | styles/scale.test.ts:9,70 | src/renderer/src/assets/main.css:47-58 | – |
| VS25 | Unused tokens | partial M28-T02 | styles/tokens.css | – | T25 |
| VS26 | Feature CSS restyling primitives (65 rules) | later (rule in Global constraints) | features/sidebar/sidebar.css:140 and others | ui/button.tsx:21-167 | – |
| VS27 | File-type icons; size rule | open | ui/Icon.tsx:3-72,76 | tab-bar/strip/TabLeadingIcon.tsx:39-58,125-131 | T29 |
| VS28 | Agent marks | same (q8: keep our glyphs for now) | ui/Icon.tsx:14-15 | agent/icons/AgentIcon.tsx:34-39 | – |
