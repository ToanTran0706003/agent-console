# Termplex — Bố cục và tương tác (S15, Phase 7 bước 3)

- TERMPLEX_SHA `6343fa613ba896f1443e2416b857a119e5cc92f1`
- ORCA_SHA `5c723d9c7a6fa450a5903b1e208f5f2cf89199fe`. Phần này chỉ dựa trên Termplex.
- `VERIFIED · STATIC` cho composition và handler. `INFERRED · STATIC` cho hình thức hiện tại từ composition và CSS. Ảnh audit cũ chỉ đối chiếu vùng màn hình. Test path là bằng chứng test tồn tại, chưa chạy trong lane UI.
- [Wireframes Termplex](../screens/termplex_layout.md) · [Inventory cơ học](../data/termplex_inventory_ui_source.json) · [Script](../EVIDENCE.md#local-archive).

## Vùng cố định và view

| Vùng / view | Entry point và độ sâu mở | Nội dung và hoạt động | Empty, loading, lỗi |
|---|---|---|---|
| Shell | AppBody, `ui/src/app/App.tsx:156–229` | TitleBar, Sidebar, main, Details, StatusBar, background, overlays. TitleBar chứa AppMenu, SidebarToggle, NavButtons, SessionTabs, nút tạo, Command và WindowControls (`ui/src/app/TitleBar.tsx:15–39`) | App chờ settings và trả null khi đang tải, StartupFailure ở `App.tsx:197–198,249–265`. ErrorBoundary riêng cho vùng chính và pane |
| Sidebar / home | AppBody → Sidebar / ShellEmpty, `App.tsx:206–219` | Split, Database, host, workspace heading/menu, lọc, nhóm dự án/pinned/status, đa chọn, menu phiên, Setup Guide, Settings. `ui/src/features/sidebar/Sidebar.tsx:438–568` | Projects và sessions tải độc lập, placeholder, retry từng phần, no match. `Sidebar.tsx:490–502` |
| Chat hoặc Terminal | Mở session qua card/tab, một chọn khi đã thấy đích. ChatView `ui/src/features/chat/ChatView.tsx:96–124` | ChatHeader, Transcript, StallNotice, Composer, ImageViewer. Raw mode hiện TerminalSlot. Viewer diff/file thay panel nội dung, giữ entry quay lại | Không có session → ChatEmptyState. Lỗi vùng header/composer cô lập. Transcript giữ dữ liệu và trạng thái của session riêng |
| Details / Changes / Files | Mở Details trong chat rồi chọn tab, có thể đi thẳng Changes bằng Ctrl+Shift+G. AppBody `App.tsx:140–144,200–221`; DetailsPane `ui/src/features/details/DetailsPane.tsx:316–408` | Notes/state/parent-child/limits/ledger, stage/unstage/discard/commit, cây file. Chế độ overlay khi chiều rộng screen sau sidebar chạm điều kiện `ui/src/features/details/overlay.ts` | ErrorBoundary của pane reset theo session. Changes có dữ liệu và lỗi theo session. Cây Files mount khi chọn tab |
| Diff / file viewer | Changes → chọn file; Files → chọn file | DiffPage gọi `api.gitDiff` và ViewerBar quay lại chat hoặc terminal, `ui/src/features/changes/DiffPage.tsx:23–73`. FilePage là viewer song song cho file, `ChatView.tsx:111–115` | DiffPage gắn response vào path/group đang xem để tránh hiển thị phản hồi cũ; DiffView nhận text/error riêng |
| Split | Sidebar Split hoặc AppMenu, một mở khi nút sẵn. `Sidebar.tsx:459–470`; `ui/src/features/grid/SplitView.tsx:163–245` | Lưới session peeks, filter mọi phiên/cần bạn/đang chạy/ngủ, chọn ô, reply và Allow/Deny ngay trong ô. SessionPeek refresh sau burst event `SplitView.tsx:20–76` | Chờ/kết quả rỗng có UI khác nhau. Không nhầm với layout terminal split có kéo divider. Peeks đọc nội dung theo session, terminal cần mở riêng để gõ |
| Needs you | StatusBar hoặc nút Split badge theo target, `ui/src/features/statusbar/StatusBar.tsx:31–59`; `ui/src/features/needs/NeedsQueue.tsx:141–175` | Duyệt item, A/D/N/O, mở session; đếm errors riêng và canonical needs count. `ui/src/features/statusbar/chips.ts:33–36` | Queue có list và chi tiết theo item; shortcut phụ thuộc selection và tình trạng dialog |
| Meeting | Chọn lead hoặc worker thuộc có lead, AppBody `App.tsx:77–80,210–213` | Lead header/budget, ChatView cho lead hoặc worker, TeamStrip và subagent task. Phím số chọn thành viên, `ui/src/features/team/MeetingView.tsx:125–166` | Fetch `teamView` và transcript báo flash khi lỗi. `MeetingView.tsx:98–110` |
| Database | Sidebar, command hoặc Ctrl+Shift+D, `App.tsx:132–135,215–217` | ConnectionList, catalog tree, query/object tabs, filter, Data/Structure, Results/Messages/Plan/History, export và handoff AskAgent. `ui/src/features/db/DbView.tsx:256–317,406–465`; `ui/src/features/db/DbQuery.tsx:337–426` | Lazy skeleton, empty connection actions, scoped retry, explicit reconnect, cursor/paging errors. `DbView.tsx:126–145`; `ui/src/features/db/DbTree.tsx:293–303` |
| Settings | Gear, app menu, palette hoặc setup guide. `App.tsx:206–222` | Thay toàn shell bởi navigation riêng, combobox tìm kiếm, breadcrumb, nội dung và WindowControls. Focus vào row tìm thấy. `ui/src/features/settings/SettingsPage.tsx:93–116,141–181` | No matches, load failure, lỗi lưu gắn controls. `SettingsPage.tsx:128–137,157–181` |
| Host / usage | Nút host info bên Sidebar, chip provider trong StatusBar | HostPanel chọn Overview / Disk / SSH / WSL / Backups, `ui/src/features/hosts/HostPanel.tsx:112–114,244–248`. StatusBar hiển thị usage, monitor, power và counts. `StatusBar.tsx:31–59` | Host load/limits phụ thuộc host; provider thiếu số đọc không có chip. `ui/src/features/statusbar/chips.ts:24–30` |

## Navigation, persistence và accessibility

- `VERIFIED · STATIC` `useUi` điều hướng view và session, giữ history cho back/forward, có chế độ sidebar hẹp và lưu width/expanded session project vào localStorage. Sidebar collapsed từ settings IPC. Tabs load/save qua `api.tabsGet/tabsSet` rồi restore focus nếu người dùng chưa mở session. `ui/src/state/ui.ts:123–136,185–213,251–268,299–311`; `ui/src/state/tabs.ts:48–96`; `App.tsx:162,175–178`.
- `VERIFIED · STATIC` SidebarResizeHandle hỗ trợ pointer và keyboard qua separator. Settings chuyển focus theo kết quả tìm kiếm. SessionTabs là tablist; menu/modal là abstraction có xử lý focus, ứng dụng có Announcer và lỗi theo vùng. Kiểm tra nguồn `ui/src/features/sidebar/SidebarResizeHandle.tsx:10–35`; `ui/src/features/tabs/SessionTabs.tsx:25–69`; `ui/src/ui/Modal.tsx:22–105`; `ui/src/ui/Menu.tsx:38–125`; `App.tsx:210–224`.
- `VERIFIED · STATIC` Dark/light/System qua `applyTheme`. Settings appearance có UI scale, font, density card / compact, pinned, TTL, monitor, wallpaper/ảnh động. Chat và Terminal có preferences về font, kích cỡ và hành vi riêng. `App.tsx:85–131`; `ui/src/app/theme.ts:3–24`; `ui/src/features/settings/panes/appearance/index.tsx:75–98`; `ui/src/features/settings/panes/chat/index.tsx:89–102`; `ui/src/features/settings/panes/terminal/index.tsx:224`. `setLanguage` cập nhật tiếng Việt / English / system và `document.documentElement.lang`. `App.tsx:120–131,156–167`; `ui/src/i18n/index.ts`.
- `VERIFIED · STATIC` Palette ghép nguồn tĩnh và nguồn đăng ký. Ctrl+K app search; Ctrl+P chế độ file; ↑/↓/Enter chọn. Termplex có Quick Commands do người dùng thêm, phạm vi global/project, có thể chạy terminal command hoặc mở session agent rồi gửi prompt. `ui/src/features/palette/Palette.tsx:55,158–160`; `ui/src/features/palette/search.ts:22,45–84`; `ui/src/features/quick/palette.ts:21–60`. App menu lấy subset từ cùng `appActions` bằng `menuGroup`, tray riêng qua Tauri. `ui/src/features/bar/AppMenu.tsx:9–25`; `src-tauri/src/tray.rs:35–58`.
- `VERIFIED · STATIC` Sidebar đang làm = working; attention = needs_permission, disconnected không reconnect, waiting_input chưa đọc; fail riêng = error; done riêng; trạng thái UI không đồng nhất với labels tiến độ công việc. Sidebar, grid và team display dùng predicates chung. `ui/src/features/sidebar/status.ts:14–46`; `ui/src/features/statusbar/chips.ts:33–36`; `SplitView.tsx:234–250`.
- `UNKNOWN` Số menu items/keys sau runtime platform flags và tùy biến của từng người dùng. Inventory giữ source candidates và các hàng registry tĩnh; không suy diễn candidate chưa đọc là feature hoặc kết luận vắng mặt từ một pattern.

## Luồng chính

| Luồng | Chuỗi điểm bấm theo code |
|---|---|
| First run/agent | Sidebar Setup Guide → pane tiến độ → chọn agent / cài đặt docs / đăng nhập provider; guide có thể dismiss lưu localStorage. `ui/src/features/onboarding/SetupGuideEntry.tsx:20–42`; `ui/src/features/settings/panes/setup-guide/index.tsx:20–53,84–94`; ProviderLogin `ui/src/features/onboarding/OnboardingDialog.tsx:37–70` |
| Thêm project | WorkspacesHeader add → AddProjectDialog → chọn folder hoặc nhập clone/new → kết quả thêm project → auto-expand và quay về create đang dở nếu có. `ui/src/features/sidebar/WorkspacesHeader.tsx:68–90`; `ui/src/features/projects/AddProjectDialog.tsx:57–82,221–236`; `App.tsx:235–246` |
| Tạo task | Ctrl+N hoặc dấu + → project/agent/mode/branch → submit → `api.sessionCreate` → upsert/open. `ui/src/app/TitleBar.tsx:24–28`; `App.tsx:137–138`; `ui/src/features/create/CreateWorktreeDialog.tsx:252–271,357–364,445–466` |
| Permissions | Card trong transcript hoặc Grid/Needs queue → explicit Allow/Deny; nguy hiểm có guard kiểm tra tình trạng trước khi gửi. Chat trả focus về composer khi card rời. `ChatView.tsx:56–94`; `ui/src/features/chat/PermissionCard.tsx:141–157,201–216`; `SplitView.tsx:181–193` |
| Review | Ctrl+Shift+G → click changed file → diff. Với UI đang ở chat và có openSession, đó là một chord và một chọn file. `App.tsx:140–144`; `ui/src/features/changes/ChangesView.tsx:84–97`; `DiffPage.tsx:43–73` |
| Commit | Changes → stage → message hoặc suggest → commit. Context thao tác thay đổi nếu đã stage/điền message. `ChangesView.tsx:92–99`; `ui/src/features/changes/CommitBox.tsx:16–38,57–79` |

## Settings và shortcut inventory

`VERIFIED · STATIC` `createSettingsRegistry` sort theo SETTINGS_GROUPS và order, lấy `index.tsx` + `contrib.tsx` bằng import glob. `settingsPanes` nhân mẫu projects ra từng repo, `paneEntries` nối contributions. `ui/src/features/settings/registry.ts:8–45`.

| Nhóm | Pane ids trong registry |
|---|---|
| start | setup-guide |
| app | general, appearance, notifications, shortcuts |
| agents | agents, accounts, chat, terminal, quick-commands |
| git | git, cleanup |
| machines | hosts, session-search, stats, advanced |
| about | about |
| repositories | projects, sinh pane theo project |

`VERIFIED` `python data/scan_ui_inventory.py termplex '../agent-console' 6343fa613ba896f1443e2416b857a119e5cc92f1`: 1922 paths trong scope, 329 source file được scan, 182 file khớp pattern, 777 đường dẫn ảnh audit. Candidate theo dòng: views 49, menus 70, commands 26, hotkeys 167, settings 241, state/accessibility 404 và interaction 50. Structured subset: 18 pane records, 101 explicit id/titleKey lines, 24 documented shortcut rows, 14 app palette action lines. Source JSON chứa đầy đủ từng match, pane path/line, và mặc định `combo`. Registry có entries ghép/mapped, shortcuts context-specific và actions conditional; số candidate không phải số capability đã xác minh.

| Shortcut mặc định | Ngữ cảnh / handler |
|---|---|
| Ctrl+K / Ctrl+P | Command / Go to file. `App.tsx:132`; `Palette.tsx:55` |
| Ctrl+N / Ctrl+B / Ctrl+Shift+G / Ctrl+Shift+D | Create, sidebar, Changes, Database. `App.tsx:133–154` |
| Esc / Enter / Ctrl+Enter | Dismiss/stop theo ưu tiên focus, submit/queue hoặc steer đang chạy. `ui/src/features/settings/shortcuts.ts:8–10`; `ui/src/features/chat/Composer.tsx:163–207` |
| A/D / J/K / R/Enter / O | Allow/Deny, di chuyển ô, focus reply, mở session. `SplitView.tsx:181–199`; `ChatView.tsx:93–94` |
| Ctrl+Shift+↑/↓ / Alt+1…9 / Ctrl+Shift+0 | Cycle session, mở session theo thứ tự, đưa focus về sidebar. `ui/src/app/sessionKeys.ts:88–103` |
| Ctrl+Shift+[/] / Ctrl+Tab / Ctrl+Shift+Tab | Cycle tab / MRU ngoài terminal. `ui/src/features/tabs/tabKeys.ts:46–50` |
| Ctrl+F trong settings | Tìm settings. `SettingsPage.tsx:72–85` |
| Ctrl+=/-/0 | Đổi UI scale; ImageView có chord tương ứng khi viewer active. `App.tsx:113–116`; `ui/src/features/files/ImageView.tsx:94–96` |
| Không bind sẵn | New Claude, New Codex, close tab, back, forward; có action IDs. `ui/src/features/settings/shortcuts.ts:19–27` |
| Context khác | Needs queue A/D/N/O, Meeting 1…9, dừng DB query Ctrl+., menu/tab/tree keys trong component. `NeedsQueue.tsx:141–144`; `MeetingView.tsx:133–141`; `ui/src/features/db/DbQuery.tsx:120` |

Bằng chứng tương ứng cho test tồn tại tại pin gồm `ui/src/features/grid/SplitView.test.tsx`, `ui/src/features/sidebar/SidebarResize.test.tsx`, `ui/src/features/settings/SettingsPage.test.tsx`, `ui/src/features/settings/panes/shortcuts/shortcuts.test.tsx`, `ui/src/features/team/MeetingView.workers.test.tsx`, `ui/src/features/onboarding/SetupGuide.sg.test.tsx` và `ui/src/features/statusbar/StatusBar.counts.test.tsx`. Các bài này thuộc lane khác nếu có output test.

Không có runtime event trace, screenshot mới, kiểm tra screen-reader trực tiếp hay xác nhận timing trên Windows. Inventory dùng dữ liệu git đã pin và các assets đã commit.
