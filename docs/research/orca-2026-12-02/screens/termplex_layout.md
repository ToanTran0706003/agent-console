# Wireframes Termplex — S15

TERMPLEX_SHA `6343fa613ba896f1443e2416b857a119e5cc92f1`. Khung ASCII sơ đồ vùng, `INFERRED · STATIC` về hình thức hiện tại. Ảnh audit đã commit dùng để đối chiếu vài vùng; shell tại pin dùng TitleBar/session tabs nên các title bar ảnh cũ không làm bằng chứng cho pin.

## Shell, home / chat / terminal / review

```text
+-- TitleBar (app/TitleBar.tsx) ------------------------------------------------+
| App menu | Sidebar | < > | SessionTabs | +          | Command | Window controls |
+-------------------------+---------------------------------+--------------------+
| Sidebar (sidebar/      | <AppBody app/App.tsx>            | DetailsPane        |
| Sidebar.tsx)            | ShellEmpty / ChatView            | details/DetailsPane|
| Split / Database        | (chat/ChatView.tsx)               |  Details          |
| Hosts                   | ChatHeader                      |  Changes + Commit  |
| Workspaces/filter       | Transcript / TerminalSlot       |  Files             |
| Pinned, repo/session    | OR DiffPage / FilePage          | (only in chat;    |
| Context menu + bulk     | Composer at bottom in chat      | may overlay)       |
| Setup guide / settings  |                                 |                    |
+-------------------------+---------------------------------+--------------------+
| StatusBar (statusbar/StatusBar.tsx): usage | monitor | power | session counts    |
+--------------------------------------------------------------------------------+
  Overlays: Palette, AddProjectDialog, CreateWorktreeDialog, account, ledger, flash
```

Nguồn AppBody `ui/src/app/App.tsx:200–229`, TitleBar `ui/src/app/TitleBar.tsx:15–39`, ChatView `ui/src/features/chat/ChatView.tsx:96–124`, DetailsPane `ui/src/features/details/DetailsPane.tsx:316–408`. Hình thay đổi và chat: [audit Changes](https://github.com/ToanTran0706003/agent-console/blob/6343fa613ba896f1443e2416b857a119e5cc92f1/docs/design/audit/after-p5-changes-dark-1440.png), [audit Permission](https://github.com/ToanTran0706003/agent-console/blob/6343fa613ba896f1443e2416b857a119e5cc92f1/docs/design/audit/after-p4-permission-dark-1440.png).

## Split và Meeting

```text
+-- TitleBar -------------------------------------------------------------------+
| Sidebar     | SplitView (grid/SplitView.tsx) | filter, counts, paging           |
|             | + GridPane +    + GridPane +    + GridPane +                     |
|             | | state    |    | excerpt  |    | terminal |                     |
|             | | reply    |    | Allow /D |    | open     |                     |
|             | +----------+    +----------+    +----------+                     |
+-- StatusBar ------------------------------------------------------------------+

+-- TitleBar -------------------------------------------------------------------+
| Sidebar     | MeetingView (team/MeetingView.tsx)            | DetailsPane *    |
|             | TeamHeader lead / budget                      |                   |
|             | Lead or worker ChatView / subagent TaskCard   |                   |
|             | TeamStrip lead / workers / tasks              |                   |
+-- StatusBar ------------------------------------------------------------------+
```

Nguồn `ui/src/features/grid/SplitView.tsx:204–250`, `ui/src/features/team/MeetingView.tsx:133–166`. Đã xem [audit Split](https://github.com/ToanTran0706003/agent-console/blob/6343fa613ba896f1443e2416b857a119e5cc92f1/docs/design/audit/after-p4-splitview-dark-1440.png), thấy lưới trạng thái và Allow/Deny trong ô. Ảnh có bố cục title bar khác pin.

## Database

```text
+-- TitleBar ---------------------------------------------------------------------+
| App Sidebar | DbView (db/DbView.tsx)                                              |
|             +---------------------+---------------------------------------------+
|             | ConnectionList      | DbTabs: object preview/pinned | query | +  |
|             | DbTree / filter     | DbQuery SQL editor / run / explain          |
|             | schema and objects  | ---------- resizable divider ------------- |
|             | DbResize            | Results | Messages | Plan | History        |
|             |                     | Grid / export / Ask Agent / errors         |
+-- StatusBar --------------------------------------------------------------------+
          Or empty state with add/paste connection, skeleton or scoped retry
```

Nguồn `ui/src/features/db/DbView.tsx:126–145,256–326,406–465`, DbQuery `ui/src/features/db/DbQuery.tsx:297–426`. Đã xem [audit Query](https://github.com/ToanTran0706003/agent-console/blob/6343fa613ba896f1443e2416b857a119e5cc92f1/docs/design/audit/after-db-u2-query-dark-1440.png) và [audit Database empty](https://github.com/ToanTran0706003/agent-console/blob/6343fa613ba896f1443e2416b857a119e5cc92f1/docs/design/audit/after-m17-empty-dark-vi-1440.png).

## Settings và dialog

```text
+-- SettingsPage (settings/SettingsPage.tsx) ------------------------------------+
| Back                       | Settings / Pane                  | Close + window |
| Search combobox            +--------------------------------------------------+
| SettingsNav grouped panes  | Pane heading                                     |
| or search results          | SettingsGroup / rows / descriptions / controls   |
| Dynamic project panes      | SettingsContribution rows                        |
+----------------------------+--------------------------------------------------+

+-- App canvas / overlays -----------------------------------------------+
| [Palette] search | result groups | context/scope | key hints          |
| [AddProjectDialog] folder / scan results / clone / create             |
| [CreateWorktreeDialog] project / branch / agent / mode / submit       |
| [HostPanel] Overview / Disk / SSH / WSL / Backups                      |
| [UsagePopover], [NeedsQueue], [AccountDialogs], [LedgerReviewDialog]  |
+------------------------------------------------------------------------+
```

Nguồn `ui/src/features/settings/SettingsPage.tsx:141–181` và `App.tsx:223–229`. Đã xem [audit Settings](https://github.com/ToanTran0706003/agent-console/blob/6343fa613ba896f1443e2416b857a119e5cc92f1/docs/design/audit/after-w0-settings-dark-1440.png); bố cục hai cột có trong ảnh, danh sách sections hiện tại lấy từ registry ở pin.
