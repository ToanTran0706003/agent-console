# Orca — Wireframe bố cục desktop

ORCA_SHA `5c723d9c7a6fa450a5903b1e208f5f2cf89199fe` · TERMPLEX_SHA `6343fa613ba896f1443e2416b857a119e5cc92f1`.

Khung ASCII biểu diễn hierarchy của component, nhãn `INFERRED · STATIC` về bố cục nhìn thấy tại pin. Một số vùng được đối chiếu với ảnh do repo công bố. Dẫn chứng component ở cạnh từng khung.

## Workbench, landing và tạo workspace

```text
+------------ TitlebarLeftControls ----+--- TitlebarMainStrip ------+ Window -+
| AppRail * | WorktreeSidebar          | TerminalWorkbenchContainer | Right   |
|           | Search plus nav          | + TabGroupPanel ---------+ | Sidebar |
| workspace | host, project, worktree  | | tabs      [+] menu     | | Activity|
| activity  | nested session rows      | | chat / PTY / editor /  | | bar +   |
| tools     | filters / collapsed      | | browser surfaces      | | tab panel|
| more      | scroll                    | +-----------------------+ |         |
| gear      | footer                   | float-workspace trigger    |         |
+-----------+--------------------------+---------------------------+---------+
| StatusBar: provider usage, account controls, attention, status items       |
+----------------------------------------------------------------------------+
  AppRootSurfaces: Palette, AddRepo, Onboarding, Cleanup, history, reconnect...
  * Rail phụ thuộc cấu hình chrome. Window controls phụ thuộc platform/mode.

+-- same chrome; no active workspace -----------------------------------------+
| Repo/project list | Landing.tsx: preflight callouts + add/create + shortcuts|
|                  | PendingNativeChatCreation OR WorktreeCreationPanel     |
+-----------------------------------------------------------------------------+
```

Nguồn [AppWorkspaceShell](https://github.com/stablyai/orca/blob/5c723d9c7a6fa450a5903b1e208f5f2cf89199fe/src/renderer/src/app-shell/AppWorkspaceShell.tsx#L173-L337), [AppRootSurfaces](https://github.com/stablyai/orca/blob/5c723d9c7a6fa450a5903b1e208f5f2cf89199fe/src/renderer/src/app-shell/AppRootSurfaces.tsx#L145-L279), [Landing](https://github.com/stablyai/orca/blob/5c723d9c7a6fa450a5903b1e208f5f2cf89199fe/src/renderer/src/components/onboarding/landing/Landing.tsx#L216-L291). Đã xem [README hero](https://github.com/stablyai/orca/blob/5c723d9c7a6fa450a5903b1e208f5f2cf89199fe/docs/assets/readme-hero.jpg), phần desktop có sidebar theo host/repo/session, split chat và status bar phía dưới. Hero không hiện đầy đủ rail/panel tùy chọn và không tái hiện mọi trạng thái runtime.

## Split, review và rich work surfaces

```text
+-- TabGroupSplitLayout / TabGroupSplitNodeTree ----------------------+
| + TabGroupPanel ------------------+|+ TabGroupPanel --------------+ |
| | tabs: Chat / terminal ...       ||| tabs: browser/dev page      | |
| | Transcript / terminal body      ||| toolbar / embedded surface  | |
| | composer / approval            ||| or another split node      | |
| +---------------------------------+|+-----------------------------+ |
|  ------------------------ resize handle -------------------------- |
| + TabGroupPanel: file or diff / code / line annotation -----------+ |
+---------------------------------------------------------------------+

+-- review within workbench ------------------------------------------+
| Diff tab / editor                 | Native Chat / target agent      |
| changed lines + inline note       | prompt/response + composer      |
| note list + send action           | note context in conversation    |
+-----------------------------------+---------------------------------+
                   RightSidebar: Source Control / files / search...
```

Nguồn [TabGroupSplitLayout](https://github.com/stablyai/orca/blob/5c723d9c7a6fa450a5903b1e208f5f2cf89199fe/src/renderer/src/components/tab-group/TabGroupSplitLayout.tsx#L7-L33), [TabGroupSplitNodeTree / SplitNode](https://github.com/stablyai/orca/blob/5c723d9c7a6fa450a5903b1e208f5f2cf89199fe/src/renderer/src/components/tab-group/TabGroupSplitNodeTree.tsx#L12-L122), [RightSidebar](https://github.com/stablyai/orca/blob/5c723d9c7a6fa450a5903b1e208f5f2cf89199fe/src/renderer/src/components/right-sidebar/RightSidebar.tsx#L224-L388). Đã xem [split poster](https://github.com/stablyai/orca/blob/5c723d9c7a6fa450a5903b1e208f5f2cf89199fe/docs/assets/readme-features/split-anything.poster.jpg) và [diff poster](https://github.com/stablyai/orca/blob/5c723d9c7a6fa450a5903b1e208f5f2cf89199fe/docs/assets/readme-features/annotate-ai-diffs.poster.jpg). Poster xác nhận tab bars riêng và preview của công cụ khác nhau, cùng ghi chú đặt trên dòng diff ở poster thứ hai. Alignment cụ thể trong ASCII có thể thay theo split tree và scope.

## Trang do ActivePage định tuyến

```text
+-- chrome giữ theo AppChromeLayout ----------------------------------+
| Settings:    SettingsSidebar search / groups | active pane, rows    |
| TaskPage:    provider/project selector       | issue/PR and detail  |
| SkillsPage:  list/shared/filter              | detail, install      |
| Artifacts:   filter, list / load-more         | active share/detail  |
| Automations: list or run history             | editor/run detail    |
| Activity:    thread list                     | thread detail        |
| Space:       back/header                     | space manager        |
| Plugins:     PluginsSettingsSection         | catalog/installed    |
+---------------------------------------------------------------------+
        Đây là các layout thay thế tại main column, mỗi dòng là một view.
```

Nguồn [ActivePage](https://github.com/stablyai/orca/blob/5c723d9c7a6fa450a5903b1e208f5f2cf89199fe/src/renderer/src/app-shell/AppWorkspaceShell.tsx#L142-L169), [Settings](https://github.com/stablyai/orca/blob/5c723d9c7a6fa450a5903b1e208f5f2cf89199fe/src/renderer/src/components/settings/Settings.tsx#L15-L41), [TaskPage](https://github.com/stablyai/orca/blob/5c723d9c7a6fa450a5903b1e208f5f2cf89199fe/src/renderer/src/components/task-page/TaskPage.tsx#L44-L86), [SkillsPage](https://github.com/stablyai/orca/blob/5c723d9c7a6fa450a5903b1e208f5f2cf89199fe/src/renderer/src/components/skills/SkillsPage.tsx#L335-L409), [ArtifactsPage](https://github.com/stablyai/orca/blob/5c723d9c7a6fa450a5903b1e208f5f2cf89199fe/src/renderer/src/components/artifacts/ArtifactsPage.tsx#L131-L198), [AutomationsPage](https://github.com/stablyai/orca/blob/5c723d9c7a6fa450a5903b1e208f5f2cf89199fe/src/renderer/src/components/automations/AutomationsPage.tsx#L1-L7), [ActivityPrototypePage](https://github.com/stablyai/orca/blob/5c723d9c7a6fa450a5903b1e208f5f2cf89199fe/src/renderer/src/components/activity/ActivityPrototypePage.tsx#L309-L364), [WorkspaceSpacePage](https://github.com/stablyai/orca/blob/5c723d9c7a6fa450a5903b1e208f5f2cf89199fe/src/renderer/src/components/workspace-space/WorkspaceSpacePage.tsx#L7-L24), [PluginsPage](https://github.com/stablyai/orca/blob/5c723d9c7a6fa450a5903b1e208f5f2cf89199fe/src/renderer/src/components/plugins/PluginsPage.tsx#L5-L20).

## Onboarding, Settings remote, và overlays

```text
+-- OnboardingFlow ---------------------------------------------------+
| language         progress/steps        skip                          |
| step title       agent surface / agent / theme / integrations...    |
|                  step content / feedback                            |
|                                   Set up later / Continue           |
+---------------------------------------------------------------------+

+-- Settings remote --------------------------------------------------+
| nav search | Servers: name + pairing input | Add | active servers    |
| groups     | Temporary VM runtimes | Advanced | Share server        |
+---------------------------------------------------------------------+
  App overlay examples:
  [Search everything] query | grouped project/workspace/tab/file/actions
  [AddRepoDialog] repo/path, clone flow, progress/error
  [WorkspaceKanbanDrawer] workspace cards and status lanes
  [NativeChatApprovalCard] request context, option/response/error
```

Nguồn [OnboardingFlow](https://github.com/stablyai/orca/blob/5c723d9c7a6fa450a5903b1e208f5f2cf89199fe/src/renderer/src/components/onboarding/OnboardingFlow.tsx#L138-L337), [AddRepoDialog](https://github.com/stablyai/orca/blob/5c723d9c7a6fa450a5903b1e208f5f2cf89199fe/src/renderer/src/components/sidebar/project-admission/dialog/AddRepoDialog.tsx#L285-L365), [WorktreeJumpPalette](https://github.com/stablyai/orca/blob/5c723d9c7a6fa450a5903b1e208f5f2cf89199fe/src/renderer/src/components/worktree-jump/WorktreeJumpPalette.tsx#L19-L59), [Sidebar](https://github.com/stablyai/orca/blob/5c723d9c7a6fa450a5903b1e208f5f2cf89199fe/src/renderer/src/components/sidebar/index.tsx#L388-L406), [NativeChatApprovalCard](https://github.com/stablyai/orca/blob/5c723d9c7a6fa450a5903b1e208f5f2cf89199fe/src/renderer/src/components/native-chat/prompts/NativeChatApprovalCard.tsx#L62-L99). Đã xem [ảnh settings Remote Servers](https://github.com/stablyai/orca/blob/5c723d9c7a6fa450a5903b1e208f5f2cf89199fe/docs/site/public/docs/remote-server-add-client.png) cho vùng form pairing, empty server list và quản lý chia sẻ. [Toàn bộ manifest media desktop](../data/orca_docs_media.json) do lane docs thu thập.
