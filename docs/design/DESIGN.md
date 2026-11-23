# Design: Agent Console

> Superseded by [DESIGN_SYSTEM.md](DESIGN_SYSTEM.md). Kept as historical context; the current tokens, controls and user decisions are defined there.

Consumer messaging world: Messenger-class polish on a conversation-first layout. Chosen by the user on 16/11/2026, replacing a same-day VS Code + GitHub direction (not kept in this repo). Reference implementation: the final CSS layer "CONSUMER MESSAGING" plus the "redesign 16/11: Orca parity" layer in `docs/design/mockup.html`, plus conversation rows with role avatar, presence dot and one preview line (`drawList`).

## Layout

| Region | Rule |
|---|---|
| Title bar | 42px, same surface as the app, product name left, pill search centred |
| Navigation rail | 232px labelled (collapses to 76px); 12px-radius items; Approvals carries the only red count badge; projects are coloured rounded monograms (project colour from data) |
| Conversation list | 372px on the grouped ground; 24px project title, blue New session pill, filter pills (active = inverted); repo header, then one 16px-radius white card per branch; rows 44px round avatar + title + time + one preview line; inset separators start after the avatar |
| Conversation | Header with group avatar, 16px bold title, state, branch pill; no tab strip (a session shows only what it was created as: bubbles, quick replies as outlined pills and the pill composer with round send button for a chat, the terminal for a terminal session; user decision 17/11/2026). A picked file's diff takes the area under the header: a 44px bar with a pill **← Back to chat** (or terminal), the status letter and path, then the diff on `--bg2` |
| Chat info | Right pane: pill tabs **Details \| Changes \| Files** (the Changes tab carries a `--blue-soft` count of changed files; each panel scrolls on its own), then on Details the centred group avatar and title and soft grey boxes, on Changes the branch row, the grouped file list and the commit box pinned under it, on Files a pill filter box with a refresh button and the folder as a tree (28px rows, 14px indent per level, chevron, folder or file icon, name; a changed file's name and letter take the Changes tab's colour, a folder with a change inside gets a small amber dot) |
| File viewer | Takes the conversation's area under the header, like a diff: the 44px bar with the pill **← Back to chat**, then the path (folder part dimmed, name bold). Code on `--bg2` in 12.5px Cascadia Mono with a right-aligned line-number column that stays put when a long line scrolls sideways; Markdown on `--surface`, 760px measure, as in the chat; a binary or over-1 MB file shows one sentence and a pill **Open in VS Code** |

## Tokens

| Token | Light | Dark |
|---|---|---|
| canvas (grouped ground) | #f2f2f7 | #000000 |
| surface | #ffffff | #1c1c1e |
| bubble (others) | #e9e9eb | #2c2c2e |
| bubble (yours) / primary | #1f5eff | #1f5eff |
| accent text | #1650f0 | #4c8dff |
| line | #e5e5ea | #2c2c2e |
| text / sub | #111113 / #636366 | #f2f2f7 / #aeaeb2 |
| presence | #34c759 | #34c759 |
| badge | #ff3b30 | #ff3b30 |

Type: system UI (Segoe UI Variable); 15px bubble and list titles, 13px previews, 24px view titles; Cascadia Mono for branches and code. Radii: bubbles 20px with 6px grouped corners, cards 16–20px, controls fully round, modals 22px.

## Document viewer

`.md` and `.html` files open in a 22px-radius sheet (max 1100px wide, 90vh): file icon, name, folder · type · line count, segmented Formatted / Source, Copy, close. Markdown renders as prose (760px measure, 15px/1.65, tables in rounded frames, task lists with green checks, code on grey) with an "On this page" outline when there are 3+ headings. HTML renders in a script-less sandboxed iframe; files without their own styles get a reader stylesheet. Source view has line numbers. Entry points: chat attachments (MD/HTML tiles), "Open" on message cards, and Case file rows in the Team tab. Esc or the backdrop closes it.

## New session dialog ("Create worktree", 1:1 with Orca)

User decision 16/11/2026: replicate Orca's composer. Source of truth: Orca's own renderer bundle, summarised in `docs/reference/orca-ui-spec.md` §1.

- Modal, 512px. Title "Tạo worktree / Create worktree". Opens from a project's + ("Tạo worktree mới cho {project}") or Ctrl N.
- Order: **Project** (small + = Add project) | **Run on** (two columns) → **Create From [Optional]** with a compact "Branch from" chip on the label row, underline tabs Smart · {ticket source} · Branch · Name, one input (native datalist suggestions) → **Agent [Optional]** (Agent team / Claude Code / Codex / Blank Terminal, "Set as default", gear → settings) → **Advanced** toggle (Branch name `feature/my-branch`, Parent worktree, Note) → footer with only **Create  Ctrl ↵**.
- Nothing is required. An empty name gets a random marine-creature name (Orca's pool, lowercase, never shown as a placeholder); the first message you send renames the session (not its branch) from its first ≤4 words (user decision 17/11/2026: the branch keeps the name it was created with).
- No prompt box: the agent opens and waits; you type the first message in the chat, as in Orca. *Amended 23/11/2026 (user, M18, SPEC S-UX-1):* an optional **Tin nhắn đầu tiên** field under Agent for Chat sessions, sent once when the agent is ready.
- Keys: Enter in the name → Agent picker; Enter on the Agent picker → Create; Ctrl+Enter anywhere → Create; Esc closes.
- Our only addition: the session form (Messages / Terminal) as a small segmented control on the Agent label row, remembered (`ac-nsmode`); hidden for Blank Terminal.
- **Branch for this worktree** (user decision 17/11/2026, Orca's radio group): appears under the name field only when the branch the form leads to already exists. Two outlined options on `--surface`, the chosen one on `--blue-soft` with a `--blue` border: **New branch** ("Create a new local branch", with the "New branch name" field, placeholder "Automatic name") and **Existing branch** ("New commits go on this branch."). A refusal (a branch another worktree has checked out, a new name that exists) is one line in `--bad` inside the option it belongs to, and Create is disabled while it stands. In Vietnamese "branch" is "nhánh" (S-GL-1).
- Left out on purpose: GitHub/Linear/GitLab tabs (not connected here), the source popover with "Use … as workspace name", setup-script block, sparse checkout, "Create more". Dropped from the old dialog: message box, attachments, AI account, run-after, plan approval, risk flag (project settings cover them).

## Add a project (1:1 with Orca)

Opens from the sidebar "Add project", Settings › Projects, the small + next to Project in the composer, and "+ Add a new project…" pinned at the bottom of the composer's Project picker (returns to the composer with the new project picked).
- Start: "Add a project" with three option cards: **Browse folder** (local project, Git repo, or folder with many repos) · **Clone from URL** · **Create new project**.
- Browse uses the OS folder picker (`showDirectoryPicker`, fallback `<input webkitdirectory>`; the desktop app uses the native dialog with the full path) and really scans it: a folder with `.git` is added at once; a folder whose children hold several repos asks **"Group these repositories?"** (Yes, import as group = one project with N repos · No, import separately = N projects · Open as Folder); no Git anywhere offers **Open as Folder**. Duplicate names are refused with an inline error.
- Clone: Git URL + Destination (Choose folder) → Clone. Create: Name (`my-project`) + Location (Change) → Create project (git init, main).
- Dropped from the old dialog: org.yml generation, policy-guard and approval-bridge checkboxes (project settings own them).

## Split view

Every active session on one screen at once, no paging (user decision 16/11/2026). Bar: "N sessions active at once", filter pills All / Need you / Running / Paused with counts, a ⌨ button whose tooltip lists the shortcuts, and "Allow N low-risk commands" (only `risk:"low"`; tooltip lists each command). Columns follow the count (≤4 → 2, ≤9 → 3, ≤16 → 4, more → 5); rows never go below 150px.

A pane holds only three things (user feedback 16/11/2026: "không cần quá nhiều thông tin"): title + state chip; one block saying what the session needs — the command to approve with its risk label, the pause/error reason in red, or the latest message (3 lines max); and the actions — Allow/Deny, Approve plan/View, or the suggested replies on one scrolling row. The reply box is always visible on every pane (user decision 16/11/2026). Project, account and agent avatars live in the pane's tooltip and the full session, not on the pane. Every pane and every block inside it share one frame; risk and state show only through their labels.

Keyboard: arrows or J/K pick a pane (blue ring), A/D allow/deny, 1–9 press the pane's buttons left to right, R or Enter jumps into the reply box, Esc leaves it, O opens the session. Everything answers in place without leaving the grid.

## Navigation (one sidebar)

User decision 16/11/2026 ("nồi cháo heo" — cut whatever does not serve supervising parallel sessions). One sidebar, top to bottom: **Split view** with the needs-you count, **Projects** as expandable groups whose sessions are one line each (state dot + title, tooltip shows the state), **Add project**, then **Settings** and **Collapse** at the bottom. Opening a session expands its project. New session has no big button (user decision 16/11/2026): each project row carries a small **+** that opens the dialog with that project picked; **Ctrl N** opens it for the current project. Next to the + is a **⋯** (shown on row hover, like Orca) opening a project menu: Project settings · Icon color (6 swatches inline) · Show/Hide finished sessions · — · Hide from sidebar (a "Show N hidden projects" link appears under Add project) · Remove project (red, two-step confirm inside the menu, no browser dialog; removes it from the app only, the folder stays on disk). Orca's "New group from project" was left out: no project groups exist here.

**Hosts** (user decision 16/11/2026, "để sau này có thể dùng máy ảo"): a section above Projects lists the machines sessions run on, one line each: icon, name, count of open sessions, green/grey running dot. Only hosts already set up appear (this computer, WSL distros); a VM, Docker or SSH machine joins the list once added through **Add host**, which opens Settings › Environments. Clicking a host narrows the sessions under Projects to that host and labels the Projects header "on <host>"; click again to clear. While a host is picked, a project's + starts the new session on it. The sidebar middle scrolls; Settings and Collapse stay pinned at the bottom.

Removed: the second column (project header, ⚙, filter pills, repo → branch tree — each session has its own branch now, shown in the chat header); the Approvals screen (Split view answers everything in place); Overview with its Queue / Releases / Time log tabs (not a daily task). Environments (VMs, sandboxes, ports, builds) moved to Settings › Environments. Code for the removed overview views is still in the file, unreachable; delete it when porting.

## Language

Vietnamese is the default interface language (user decision 16/11/2026); English is one click away on the VI | EN pill in the title bar, or under Settings › Appearance & shortcuts › Language. The choice is remembered (`localStorage` key `ac-lang`). Users are addressed as "bạn"; developer terms stay English where Vietnamese developers use them (commit, push, merge, build, test, worktree, sandbox).  File content (Markdown/HTML documents) is shown as written, not translated.

Mockup mechanism: a dictionary keyed by the rendered English text (`const I18N`) applied to the DOM after each render by a MutationObserver. The real app should use keyed strings instead.

## Behaviour rules

- Preview line: a session that needs you shows its state in red/orange semibold ("DBA wants to run Bash", "Needs decision"); otherwise the last message.
- Running sessions show a green presence dot on the avatar; unread shows a blue dot.
- Green stays the colour of "allow" actions; blue is the brand and primary.

## Known detector notes

"Cramped padding" on the title bar and mobile tab strip is the intended flush edge of those bars (16/11/2026). No contrast findings remain.

## Thiết kế lại theo Orca (16/11/2026)

Nguồn: `ORCA_PARITY.md`. 

- **Màu trạng thái theo Orca**: đang làm = spinner vàng · cần bạn = cam · lỗi = đỏ · xong = xanh lá · nghỉ/tạm dừng = viền xám. Bảng ánh xạ ở `STV`.
- **Thanh bên**:
  - Tiêu đề "Workspaces" có 3 nút: ⚙ tuỳ chọn (nhóm theo Dự án/Trạng thái/Không · sắp xếp theo Hoạt động/Gần đây/Tên · thẻ Chi tiết/Gọn · hiện phiên đã xong), 📁 thêm dự án, + workspace mới.
  - Thẻ phiên 2 dòng: tên, đậm khi chưa đọc; dòng dưới là nhánh + chip ticket / ghi chú / số phiên con. Phiên con thụt vào dưới phiên cha. Phiên ghim lên đầu.
- **Chuột phải vào phiên** (hoặc phím Menu / Shift F10): Đánh dấu đã đọc/chưa đọc · Sửa chi tiết (tên + ghi chú) · Ghim · Chuyển trạng thái (Cần làm / Đang làm / Đang review / Xong) · Mở trong VS Code · Sao chép đường dẫn / tên nhánh · Worktree con mới · Ngủ/Đánh thức · Xoá (bấm 2 lần).
- **Ctrl K "Jump to…"**:
  - Không gõ gì: hiện phiên cần bạn và phiên gần đây, dự án, thao tác và cài đặt.
  - Gõ chữ: tìm không phân biệt dấu. Dòng cuối luôn là "Tạo worktree "…"".
  - Phím: ↑↓ di chuyển, Enter mở, Esc đóng.
- **Ô soạn tin**:
  - Nút Gửi tự đổi thành Dừng khi agent đang chạy và ô nhập đang trống. Esc cũng dừng agent.
  - Khi agent đang làm: Enter xếp tin nhắn chờ, Ctrl Enter chen vào lượt đang chạy. Thẻ tin chờ có Chen ngay / Sửa / Xoá / Xoá hết.
  - Đính kèm file: bấm nút hoặc kéo thả.
- **Thẻ xin quyền**: hai nút Cho phép (A) / Từ chối (D), ô lý do không bắt buộc, đồng hồ tự từ chối (5 phút trong bản mẫu). Sau khi trả lời hiện "Bạn đã cho phép: … · “lý do”".
- **Thanh trạng thái** (24 px): bên trái là mức dùng Claude / Codex (bấm để xem từng tài khoản); bên phải là Giữ máy thức (Tự động/Bật/Tắt), CPU · RAM, số cổng.
- **Hộp thoại tạo**:
  - "Từ nhánh" được lưu vào worktree và hiện khi rê chuột lên nhãn nhánh.
  - Agent đơn (Claude/Codex) chào khác với Nhóm agent và có nhãn agent trên đầu phiên.
  - Worktree cha lồng phiên mới dưới phiên cha. Ghi chú hiện trên thẻ và sửa được.
- **Lỗi đã sửa**:
  - "Theo hệ thống" giờ theo hệ điều hành.
  - J/K nhận cả chữ hoa.
  - A/D và Ctrl N không chạy khi đang mở hộp thoại hoặc menu.
  - Dự án đã gỡ không còn trong Cài đặt.
  - Nút Gửi và Đính kèm là `<button>` thật, Tab tới được.
  - Ctrl B ẩn/hiện thanh bên.
