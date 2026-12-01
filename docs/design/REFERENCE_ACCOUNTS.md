# The reference app "AI Provider Accounts" - 1:1 replication spec

> Naming: `Ref`, `REF_` and `ref` stand for the reference app's own name wherever it is part of its identifiers, commands, paths or quoted UI copy. The prose says "the reference app".

Scope: Settings > AI Capabilities > AI Provider Accounts, plus every other place the reference app adds or switches accounts.
Audience: a developer rebuilding this in another app. English, terse.

## 0. Sources, version, citation key

| Item | Value |
|---|---|
| Upstream | the reference app (Electron + React + zustand, i18n via `t(key, 'English default')`) |
| Baseline used here | its stable release as installed on the dev machine (asar extracted to scratchpad only); version, commit and install path are not kept in the repo |
| Newer | A later release and the main branch head exist. HEAD adds Rename + plan labels (section 11). The next release does NOT contain Rename (`src/shared/managed-account-display-names.ts` 404 at the baseline and at the next release). |
| Copy check | The `t()` defaults under the accounts, status-bar, switch-dialog and lib dirs were grepped against the installed bundle `ref-asar/out/renderer/assets/*.js`. They match literally, except those that contain non-ASCII (`...` ellipsis, em dash, curly apostrophe, middle dot, arrow), which the bundle stores as `\uXXXX`. Spot checks of "Manage Accounts...", "Add Account...", "Current agy login . not saved", "Custom provider - no usage tracked." confirmed present escaped. |
| Not touched | No reference-app process run, no login/logout, no credential/token file opened. On-disk data was listed only. |

Citation key (all repo paths are at the baseline release unless marked HEAD):

| Prefix | Expands to |
|---|---|
| `A/` | `src/renderer/src/components/settings/accounts/` |
| `SB/` | `src/renderer/src/components/status-bar/` |
| `LIB/` | `src/renderer/src/lib/provider-accounts/` |
| `M/` | `src/main/` |
| `SH/` | `src/shared/` |

Copy conventions below: strings are verbatim except ASCII stand-ins for typographic glyphs. `{x}` = interpolation. In this doc: `...` = U+2026 ellipsis, ` - ` inside a sentence = U+2014 em dash, ` . ` = U+00B7 middle dot, `->` = U+2192 arrow, and the apostrophes in "this device's browser" and "this account's Codex files" are U+2019 (every other apostrophe is plain U+0027). Use the real glyphs in the replica.

---

## 1. The 14 things a replica must get right

1. Accounts are OPTIONAL. Section header says so. The reference app works on the user's own CLI login, called **System default**. System default is a permanent row that can never be removed or re-authed. (`src/renderer/src/components/settings/page/settings-capability-section-renderers.tsx:64-68`, `A/claude/accounts-pane-claude-section.tsx:180-225`)
2. Only two providers have real multi-account (isolated) support: **Claude** and **Codex**. OpenCode and Devin have "managed data" profiles. Antigravity is switching ONE shared login. Gemini, OpenCode Go, MiniMax, Grok, Cursor, GLM are usage-credential cards, not accounts. (`A/AccountsPane.tsx:322-378`)
3. Each Claude account = its own `CLAUDE_CONFIG_DIR` folder `<userData>/claude-profiles/<uuid>/home`. Each Codex account = its own `CODEX_HOME` folder `<userData>/codex-accounts/<uuid>/home`. System default injects nothing for Codex, and restores the user's own dir for Claude. (`M/claude-accounts/profiles/claude-profile-paths.ts:63`, `M/codex-accounts/runtime-home/routing/runtime-home-service-launch.ts:38-82`)
4. Sign-in is the vendor CLI, run by the reference app: `claude auth login --claudeai` (hidden, 10 min timeout) and `codex login` (3 min timeout) or `codex login --device-auth`. The reference app never handles passwords or tokens. (`M/claude-accounts/sign-in/claude-login-session.ts:6,69`, `M/codex-accounts/login/codex-login-session.ts:21,299`)
5. The row title is the account **email** (read from the folder's login after sign-in). No user-chosen name exists at the baseline release. Rename is HEAD-only. (`A/claude/accounts-pane-claude-section.tsx:310`, `A/codex/accounts-pane-codex-account-row.tsx:89`)
6. Selection is GLOBAL per runtime (host, and each WSL distro separately), never per workspace/tab/session. It affects NEW launches only. Running terminals keep their account. (`SH/managed-account-types.ts:66-69,140-143`, `A/accounts-pane-account-actions.ts:195`)
7. Add behaves differently: **Claude add does NOT select the new account** (toast says to select it). **Codex add DOES select it.** (`M/claude-accounts/sign-in/claude-account-registration.ts:113-135`, `M/codex-accounts/account-management/codex-account-registration.ts:235-243`)
8. Claude: an account whose folder holds no login is `needsSignIn`; its row is not selectable (button disabled) and the status bar greys it into a "Signed out" group with an inline "Sign in" action. (`A/claude/accounts-pane-claude-section.tsx:306`, `SB/AccountSwitchList.tsx:45-53`, `SB/ClaudeSwitcherForOwner.tsx:240-246`)
9. Codex: "needs re-auth" is derived live from rate-limit polling ("Codex reported this sign-in is out of date"), not stored. Row turns destructive-red. (`A/codex/accounts-pane-codex-account-row.tsx:44-68,104-111`)
10. Switching Claude while Claude is running in terminals triggers a policy: Ask (default) / Always restart / Never restart, with a restart-sessions dialog. Codex instead shows a per-terminal in-pane overlay "Account switched". (`LIB/claude-account-switch-sessions.ts:275-278`, `src/renderer/src/components/CodexRestartChip.tsx:126-157`)
11. Remove deletes the account's whole folder (credentials + that account's own history/MCP logins). Selected account falls back to System default. Folder-in-use failure keeps the account and shows a specific error. (`M/claude-accounts/selection/claude-account-selection.ts:145-178`, `A/accounts-pane-removal-dialogs.tsx`)
12. The status bar has a Claude chip and a Codex chip, each opening an account switcher (400 px card with usage bars per account and "Manage Accounts..." footer). Native Claude chat shows an "Add Account..." / "Switch Account" button. Every "manage" path deep-links to the same Settings section ids. (`SB/ClaudeSwitcherForOwner.tsx:289-343`, `SB/ProviderAccountChatButton.tsx:9-52`)
13. Accounts belong to the machine that runs the agent. For a Remote Ref Server the pane shows the SERVER's accounts, sign-in runs on the server, and the user finishes in the local browser via a link/code prompt. (`A/sign-in/HostAccountSignInPrompt.tsx`, `A/AccountsPane.tsx:121-145`)
14. Same account-management surface exists in the CLI (`ref account add|list|select|rm`) and the mobile app (read + switch only; add/re-auth says "from desktop Settings"). (`src/cli/specs/account.ts:5-70`, `mobile/src/accounts/MobileAccountsScreen.tsx:356`)

---

## 2. Navigation and page chrome

| Element | Exact value | Cite |
|---|---|---|
| Nav group | `AI Capabilities` (group id `capabilities`; sibling groups: Set Up, Workflows, Interface, Remote Hosts, Privacy & Security, Advanced, Experimental) | `src/renderer/src/components/settings/navigation/settings-navigation-foundations.ts:14-51` |
| Nav item title | `AI Provider Accounts` (id `accounts`, icon lucide `UserCog`, badge `Optional`) | `src/renderer/src/hooks/settings-navigation-capability-sections.ts:54-65` |
| Nav item description | `Optional account switching and usage setup for Claude, Codex, Gemini, OpenCode Go, MiniMax, and Grok.` | same, 57-60 |
| Nav order in group | Agents, **AI Provider Accounts**, Orchestration, Linear (only if connected), Computer Use (desktop only), Voice (desktop only) | same, 36-121 |
| Page `<h2>` | `AI provider accounts` (lowercase p, a). Note differs from nav title. | `src/renderer/src/components/settings/page/settings-capability-section-renderers.tsx:64` |
| Page description | `Optional. Ref works with your existing provider logins; add accounts only if you want Ref to help switch between them.` | same, 65-68 |
| Page chrome | `<h2>` 2xl semibold; description below; bottom border `border-border/60`, `pb-5`; content stack `space-y-6`; badge slot `text-2xs` | `src/renderer/src/components/settings/section-layout/SettingsSection.tsx:66-80` |
| Section stack | vertical `space-y-8` between provider groups | `.../SettingsSectionStack.tsx` |
| Doc anchor | `docs/settings#ai-provider-accounts` | `docs/site/content/docs/agents/codex-hot-swap.mdx` |

If the settings host scope is unavailable the pane shows `SettingsHostScopeUnavailableNotice` instead. A WSL-hosted runtime renders the pane for the local desktop with `wslHostDistro` set (that host has no account services). (`settings-capability-section-renderers.tsx:32-65`)

---

## 3. Pane layout, top to bottom (baseline release)

Source of order: `A/AccountsPane.tsx:322-378` (`visibleSections`), wrapper `380-385`. Each item is a `SettingsGroup` (title OUTSIDE the card as `<h3> text-base font-semibold`, description `text-xs` muted, then a rounded card `rounded-xl border bg-card/50 px-5`). Search hides sections that do not match.

| # | Section | Shown when | Cite |
|---|---|---|---|
| 1 | OpenCode (managed data) + Devin (managed data), stacked in one `space-y-8` div | search empty, or query matches `/opencode|devin|account/i` | `AccountsPane.tsx:323-328` |
| 2 | Account location | Windows only (`wslSupportedPlatform`), and not remote scope, and not a WSL host | `:329-334` |
| 3 | **Claude** | always (search permitting) | `:335-337` |
| 4 | **Codex** | always | `:338-340` |
| 5 | Gemini CLI (legacy) | always | `:341-343` |
| 6 | Antigravity | always | `:344-352` |
| 7 | OpenCode Go | always | `:353-355` |
| 8 | MiniMax | always | `:356-364` |
| 9 | Grok (xAI) | always | `:365-367` |
| 10 | Cursor | always | `:368-370` |
| 11 | GLM Coding Plan | always | `:371-377` |

Watcher: on mount the pane subscribes `watchProviderAccounts(owner)`; snapshots update Claude and Codex rosters. Any failed provider is skipped (old state kept). Error toast: title `Could not load provider accounts.`, description = error message. (`AccountsPane.tsx:223-250`)

### 3.1 Account location (Windows only)

Cite `A/scope/accounts-pane-location-section.tsx:40-115`.

| Part | Copy / behavior |
|---|---|
| Setting title | `Account location` |
| Row description | `Choose which local environment to inspect and where new managed Claude and Codex accounts are added.` Replaced by `WSL is not available on this machine.` when runtime = wsl, WSL missing and not loading. |
| Search description | `Choose whether provider accounts are inspected and added in {value0} or WSL.` where `{value0}` = `Windows` |
| Control | segmented control, equal width: `Windows` / `WSL`. When WSL: a Select below it, default item `WSL default`, then each distro name. Loading label `Loading WSL`. |
| Save failure | `Account location could not be saved. Try again.` |
| Stored in | settings `localAccountRuntime: 'auto'|'host'|'wsl'` (default `auto`), `localAccountWslDistro` (`SH/global-settings-types.ts:168-170`, `SH/default-global-settings.ts:115-117`) |

Runtime label helpers (used inside prose and badges): `Windows` on Windows, else `This device` (lowercased to `this device` in sentences); `WSL`; `WSL {distro}`; `WSL default`. Cite `LIB/account-runtime-label.ts:10-21`, `A/scope/accounts-pane-runtime.ts:40-48`.

### 3.2 Claude card (exact layout)

Cite `A/claude/accounts-pane-claude-section.tsx` (line numbers below are for that file).

```
[Claude icon 16px] Claude                                                   (h3, 89-96)
Optional. The reference app can use your normal Claude login; add accounts only if you want quick switching without moving chat sessions.   (97-100)
+------------------------------------------------------------------------------------+
| Claude accounts   (SearchableSetting title; description:                           |
|   "Switching applies to the next Claude you start in any tab.")        (102-110)  |
|                                                                                    |
| Accounts                                         [ + Add account | v ]  [x Cancel]  | (111-170)
| Showing accounts for {runtime}. New accounts are added there.                      |
|                                                                                    |
| ( ) System default[: you@mail.com]                              [Active]           | (181-225)
|     Use your current {runtime} Claude login.                                       |
| [notice + Dismiss when systemDefaultIsSaved]                                       | (226-243)
| ( ) you@work.com   [Windows]  [Active]                                             | (259-384)
|     Org Name . Nov 16, 3:42 PM          [Sign in again | v] [Remove]                |
| ...                                                                                |
|                                                                                    |
| Claude usage polling                                         [switch]               | (388-394)
| When you switch accounts while Claude is running in terminals   [Ask v]             | (395-397)
+------------------------------------------------------------------------------------+
```

| Element | Spec |
|---|---|
| Group title | Claude icon + `Claude` |
| Setting "Claude accounts" | title `Claude accounts`; description `Switching applies to the next Claude you start in any tab.`; keywords claude, account, rate limit, status bar, quota (`102-110`) |
| Sub-label | `Accounts` (Label) + caption: local `Showing accounts for {value0}. New accounts are added there.`; remote `Showing accounts managed by {value0}. New accounts sign in there; you finish in this device's browser.` (`111-126`) |
| Add button | `Button variant=outline size=xs` with `Plus` icon (spinner `Loader2` while adding), text `Add account`. Inside a `ButtonGroup`. Disabled while any action runs, WSL capabilities loading, or the account runtime unavailable (`128-143`, `71`). |
| Add chevron | Second button in the same group, only if NOT remote scope AND `canOfferClaudeSignInLink(runtime)` (false for a Windows host that is not WSL). aria label `More sign-in options`; single menu item `Copy sign-in link instead`. (`144-150`, `SH/claude-sign-in-link.ts:3-10`, `A/claude/claude-sign-in-link-menu.tsx`) |
| Cancel | `Button variant=ghost size=xs` with `X` icon, text `Cancel`. Shown only while `adding` and when the remote prompt is not already showing its own Cancel. Calls `claudeAccounts.cancelPendingLogin()`. (`152-168`) |
| System default row | A full-width `<button>`, selects `accountId:null`. Title: `System default: {email}` when the host's own login email is known (host runtime only), else `System default`. Subtitle: `Use your current {value0} Claude login.` `Active` badge when no managed account is selected. Disabled only while busy/unavailable. (`181-225`, `61-62`) |
| "Copied login" notice | Shown only if System default email equals a saved account's email AND `systemDefaultMayBeCopied` AND not dismissed: `System default is signed in as {value0}, which is also a saved account. An earlier Ref version may have copied that login there. If it is not your own login, select System default and run claude /login.` + ghost `Dismiss` (sets `claudeCopiedSystemDefaultNoticeDismissed`). (`63-70`, `226-243`) |
| Empty state | dashed box (`border-dashed px-3 py-4 text-xs muted`). Local: `No managed Claude accounts for {value0}. Ref will use that environment's system default Claude login until you add one here.` Remote: `No managed Claude accounts on {value0}. It uses its system default Claude login; add accounts on that server.` (`244-257`) |
| Account row | See table 3.2a. |
| Usage polling setting | title `Claude usage polling`; description `Uses your Claude Code sign-in to check usage, credits, and inactive accounts. Turn off to use live terminal readings only.`; info button aria `About Claude usage polling`. Hidden in remote scope. Setting `claudeOAuthUsageEnabled`, default **true**. (`A/claude/claude-oauth-usage-setting.tsx`, `SH/default-global-settings.ts:252`) |
| Running-session policy | title `When you switch accounts while Claude is running in terminals`; description `Restarting continues each terminal conversation on the new account.`; Select options `Ask` / `Always restart` / `Never restart` (values `ask`/`restart`/`keep`, absent = ask). Hidden in remote scope. (`A/claude/claude-running-session-switch-setting.tsx`, `SH/claude-account-switch-settings.ts:1-6`) |

#### 3.2a Claude account row (baseline release)

Cite `accounts-pane-claude-section.tsx:259-384`.

| Part | Spec |
|---|---|
| Container | `flex rounded-md border px-3 py-2.5`. Active: `border-foreground/20 bg-accent/15`. Else `border-border/70 hover:border-border hover:bg-accent/8`. On narrow (`max-md`) the action cluster wraps under the text. |
| Main (left) | One `<button>`: selects this account (`select:<id>`). Disabled when busy OR `needsSignIn`. |
| Line 1 | account `email` (truncate, `text-sm font-medium`) + outline badge = runtime label (`Windows` / `This device` / `WSL {distro}`) + outline badge `Active` if selected. Badge style `h-4 rounded px-1.5 text-[10px] font-medium leading-none`. |
| Line 2 (`text-[11px]` muted) | `needsSignIn` -> `Sign in again to use this account`. Else `{organizationName} . {timestamp}` if org known, else `{timestamp}`. Timestamp = `lastAuthenticatedAt` via `toLocaleString(locale,{month:'short',day:'numeric',hour:'numeric',minute:'2-digit'})`, e.g. `Nov 16, 3:42 PM`. (`A/scope/accounts-pane-runtime.ts:98-108`) |
| Actions (right) | `ButtonGroup[ ghost xs "Sign in again" (RefreshCw, spinner while re-authing) + chevron menu "Copy sign-in link instead" (same visibility rule as Add) ]`, then ghost xs `Remove` (Trash2, hover text-destructive). All `h-6 px-2` muted. Sign-in-again and chevron are disabled in remote scope. "Sign in again" is shown on EVERY row, not just broken ones. |
| Not present | no Rename, no plan label, no per-row usage, no needs-reauth badge (only the line-2 text). |

### 3.3 Codex card (exact layout)

Cite `A/codex/accounts-pane-codex-section.tsx` and `A/codex/accounts-pane-codex-account-row.tsx`.

```
[OpenAI icon] Codex
Optional. The reference app can use your normal Codex login; add accounts only if you want quick switching in the reference app.
Each account keeps its own local sign-in context in the reference app. Account auth stays on this device.
+--------------------------------------------------------------------------------+
| Codex accounts  ("Manage which Codex account Ref uses for live rate limit fetching.")
| [! red banner: needs sign-in]            (only when active login is stale/missing)
| [! red banner: config sync problem]      (only when config sync is unhealthy)
| Accounts                                              [ + Add account ] [x Cancel]
| Showing accounts for {runtime}. New accounts are added there.
| [Codex opened this sign-in link... Copy link / Open]   (while a login URL is pending)
| ( ) System default   [Active] [Needs sign-in]
|     <email | Custom provider - no usage tracked. | Use your current {runtime} Codex login.>
| ( ) you@x.com  [Windows] [Active] [Needs re-auth]
|     <workspace> * Codex reported this sign-in is out of date * Nov 16, 3:42 PM
|                                             [Re-authenticate] [Remove]
+--------------------------------------------------------------------------------+
```

| Element | Spec |
|---|---|
| Group title | OpenAI icon + `Codex` |
| Description (2 lines) | line 1 `Optional. Ref can use your normal Codex login; add accounts only if you want quick switching in Ref.` line 2 local: `Each account keeps its own local sign-in context in Ref. Account auth stays on this device.` remote: `Each account keeps its own sign-in context on {value0}.` (`58-79`) |
| Setting | title `Codex accounts`; description `Manage which Codex account Ref uses for live rate limit fetching.` (`81-94`) |
| Auth banner | `rounded-md border-destructive/40 bg-destructive/5 text-xs text-destructive` + `AlertTriangle`. Copy: system default and no login found -> `No Codex sign-in was found for {value0}.` ; a managed account active -> `Codex reported that the active account needs a fresh sign-in. Re-authenticate it before starting new Codex sessions.` ; system default stale -> `Codex reported that the {value0} login needs a fresh sign-in. Sign in again before starting new Codex sessions.` (`96-118`) |
| Config-sync banner | same style. Four variants: `Ref could not read this account's Codex files just now, so settings may not be syncing. This usually clears on its own - antivirus or a backup tool briefly locks them.` (em dash) / `Codex is still using the settings it last synced because {value0} is missing. Restore that file to resume syncing.` / `... because {value0} is empty. That is expected while a synced folder finishes downloading.` / `... because {value0} could not be read. Check that file's permissions.` (`119-147`) |
| Add | Same Add button (no chevron; Codex has no copy-link menu). Disabled while busy/WSL loading/runtime unavailable. Cancel (ghost xs `X`) only while adding and no remote prompt. Calls `codexAccounts.cancelPendingLogin()`. (`148-211`) |
| Login link notice | Local scope only: `Codex opened this sign-in link in your browser. Copy it to finish signing in somewhere else - a private window, or another profile.` (em dash) with buttons `Copy link` (-> `Copied`), `Open`; copy failure `Could not copy the link.` (`A/codex/CodexLoginLinkNotice.tsx`, `A/codex/use-codex-pending-login-url.ts`) |
| System default row | button, selects `accountId:null`. Style: needs-sign-in -> `border-destructive/50 bg-destructive/5`; active -> active style. Title `System default`. Badges: `Active`, destructive `Needs sign-in`. Subtitle: if needs sign-in -> `No Codex sign-in was found for {value0}.` or `Codex reported this {value0} login is out of date.`; else OAuth email, or `Custom provider - no usage tracked.` for API-key auth, or `Use your current {value0} Codex login.` (`225-291`, `A/scope/accounts-pane-runtime.ts:19-38`) |
| Empty state | local: `No managed Codex accounts for {value0}. Ref will use that environment's system default Codex login until you add one here.` remote: `No managed Codex accounts on {value0}. It uses its system default Codex login; add accounts on that server.` (`292-305`) |
| Account row | table 3.3a |

#### 3.3a Codex account row

Cite `A/codex/accounts-pane-codex-account-row.tsx:59-188`.

| Part | Spec |
|---|---|
| Container | same as Claude; if needs re-auth -> `border-destructive/50 bg-destructive/5` (wins over active style) |
| Main button | selects account (`select:<id>`). Disabled only when busy (NOT disabled when needing re-auth). |
| Line 1 | `email`, runtime badge, `Active` outline badge, destructive `Needs re-auth` badge |
| Line 2 | parts joined by a faint `*` bullet: [workspace/identifier detail] , [`Codex reported this sign-in is out of date` if needs re-auth, red text] , [timestamp same format as Claude] |
| Detail rule | `workspaceLabel` if present; if two accounts share an email (case-insensitive) and workspaces are not all distinct, append the shortest unique id prefix (min 8 chars): `{workspace} . {id8}` or just `{id8}`. Display label elsewhere = `email (detail)`. (`LIB/codex-account-display-label.ts:12-47`) |
| Actions | ghost xs `Re-authenticate` (RefreshCw / spinner), ghost xs `Remove` (Trash2 / spinner while `remove:<id>`). Re-authenticate disabled in remote scope. |

Needs-re-auth derivation: `getCodexAccountAuthWarning({limits, target, runtime, activeAccountId, accountId})` returns `'missing-sign-in' | 'stale-sign-in'` from the live Codex rate-limit poll of the ACTIVE account. Not computed for non-active accounts or remote scope. (`A/codex/codex-account-auth-warning.ts`, row `44-53`) UNCONFIRMED: exact thresholds inside that function (file not read line by line).

### 3.4 Remove dialogs (baseline release)

Cite `A/accounts-pane-removal-dialogs.tsx`. Opened from each row's `Remove`; the target id + runtime slot are captured when the dialog opens so roster refresh cannot break restart diffing (`AccountsPane.tsx` comment near `removeCodexTarget`).

| | Claude | Codex |
|---|---|---|
| Title | `Remove Claude Account?` | `Remove Codex Account?` |
| Body | `Ref deletes this account's Claude folder and its sign-in from this computer. Chat history shared with System default stays. If it is selected, the next Claude you start uses System default.` | `Removing this account permanently deletes its managed Codex home, including all Codex session history and MCP logins stored inside. This cannot be undone. If the account is currently active, Ref falls back to the system default Codex login.` |
| Buttons | `Cancel`, `Remove account` | `Cancel`, `Remove account` |

### 3.5 Other provider cards (the baseline release, copy verbatim)

Layout of each: `SettingsGroup` (title + description outside card) with rows. Per-row JSX for these was only skimmed; the copy is exact, finer layout UNCONFIRMED.

| Card | Group title / description | Controls and states | Cite |
|---|---|---|---|
| OpenCode, Devin (managed data) | title = `OpenCode` / `Devin`. Description: `Add accounts by running this command in a terminal on the Ref host. Selection applies to new explicit agent launches on that host; direct SSH relay and Windows-hosted WSL launches use their own credentials.` | Buttons: `Copy add account command` (-> `Copied`), `Refresh accounts`. Hint `If accounts do not appear, update or restart the Ref host.` Row `System default` with button `Active`/`Select`. Each account: label, `Active` secondary badge or `Select`, `Remove`. Remove dialog `Remove managed account?` / `Stop agents using this profile first. Removal deletes its saved credentials and conversation data. Your system login stays unchanged.` buttons `Cancel`, `Remove`. | `A/providers/ManagedDataAccountsSection.tsx:91-238` |
| Gemini CLI (legacy) | `Gemini CLI (legacy)`; `Keep existing Gemini CLI sessions available. Gemini credentials do not sign you into Antigravity.` | switch `Use Gemini CLI credentials`: `Extracts OAuth credentials from your local Gemini CLI installation to authenticate with Google. This uses credentials issued to the Gemini CLI app, not Ref. May break if Google updates the CLI. Use at your own risk.` Setting `geminiCliOAuthEnabled`, default false. | `A/providers/accounts-pane-gemini-section.tsx`, `SH/default-global-settings.ts:251` |
| Antigravity | `Antigravity`; `Run agy to sign in, then save the login here. To add another account, run /logout in agy and sign in again. Applies to new agy sessions.` (Windows variant: `... Selecting applies to the host default agy credential.`) | `Refresh accounts`; list rows with `Saved Google account`, `Active`, `Save`, `Remove`; `Current agy login`, `Current agy login . not saved`, `agy didn't report an email . not saved`; `Not signed in` / `Run agy on this host to sign in` / `Sign-in help`; `Loading accounts...`; `Couldn't load agy accounts` + `Retry`; `Refresh usage`; `Usage unknown: not read yet`; `The native account changed. Select a saved account again before launching agy.` Also has a "Chat runtime" sub-row. Semantics: ONE shared login swapped on select, not parallel accounts. | `A/providers/AntigravityAccountsSection.tsx`, `A/providers/AntigravityTerminalAccountRows.tsx`, `docs/site/content/docs/agents/antigravity-accounts.mdx` |
| OpenCode Go | `OpenCode Go`; `Configure OpenCode Go provider settings.` | `OpenCode Go session cookie` textarea (placeholder `auth=...; __Host-console_session=...`, `Clear`), `OpenCode Go workspace id` (placeholder `wrk_... (leave blank for automatic lookup)`) | `A/providers/accounts-pane-opencode-section.tsx` |
| MiniMax | `MiniMax`; `Configure MiniMax usage tracking for your account.` | `Open console`, `Credentials not set`, `MiniMax endpoint` select `Overseas (platform.minimax.io)` / `China (platform.minimaxi.com)`, `Advanced` (group id override, usage model names default `general`) | `A/usage/MiniMaxAccountsSection.tsx` |
| Grok (xAI) | `Grok (xAI)`; `Shows weekly credit usage from your Grok CLI sign-in (session file ~/.grok/auth.json).` | states `Loading...`, `Signed in`, `Not signed in to Grok CLI` + `In a terminal, run grok login, then click Refresh usage here.`, expired text; `Refresh usage`; `Weekly credits`, `Monthly usage`, `Resets {when}` | `A/providers/GrokAccountsSection.tsx` |
| Cursor | `Cursor`; `Shows your Cursor plan usage from the sign-in already on this computer. Ref only reads it - it never changes your Cursor login.` | `Signed in`, `No Cursor sign-in found on this computer`, `Refresh usage`, `Plan usage`, `Plan`, `Cursor dashboard` link | `A/providers/CursorAccountsSection.tsx` |
| GLM Coding Plan | `GLM Coding Plan`; `Track Z.AI or Zhipu (BigModel) GLM Coding Plan usage in the status bar. Save the plan API key here - no ZCode CLI setup needed.` | `Plan site` (`Zhipu . BigModel (open.bigmodel.cn)` / `Z.AI (z.ai)`), `API key` + `Save` / `Replace` / `Forget key`, `Get API key` link, `Plan usage` | `A/usage/ZcodePlanAccountsSection.tsx` |

---

## 4. Visual tokens to copy

| Token | Value |
|---|---|
| Account row | `rounded-md border px-3 py-2.5`, `gap-3`, `transition-colors` |
| Row states | active `border-foreground/20 bg-accent/15`; idle `border-border/70 hover:border-border hover:bg-accent/8`; error `border-destructive/50 bg-destructive/5` |
| Title | `text-sm font-medium truncate` |
| Subtitle | `text-[11px] text-muted-foreground truncate` (error: `text-destructive`) |
| Badge | outline, `h-4 rounded px-1.5 text-[10px] font-medium leading-none`; runtime badge `text-foreground/70`, Active `text-foreground/80`; error badge `variant=destructive` |
| Action buttons | `variant=ghost size=xs h-6 px-2 text-muted-foreground`; Remove hover `text-destructive`; icons `size-3` (`RefreshCw`, `Trash2`, `Plus`, `X`, `Loader2 animate-spin`) |
| Group card | `rounded-xl border border-border bg-card/50 shadow-xs px-5`, rows separated by `border-t border-border` (`.../SettingsGroup.tsx:36-69`) |
| Group header | outside the card, `px-1`, `h3 text-base font-semibold leading-tight`, description `text-xs text-muted-foreground`, optional right action |
| Banner | `rounded-md border border-destructive/40 bg-destructive/5 px-3 py-2 text-xs text-destructive`, `AlertTriangle size-3.5` |
| Empty box | `rounded-md border border-dashed border-border/70 px-3 py-4 text-xs text-muted-foreground` |
| Toasts | `sonner` (`toast.info`, `toast.error`, `toast.success`, `toast.warning`) |

---

## 5. Flows

### 5.1 Add Claude account

Trigger: `Add account` (or chevron > `Copy sign-in link instead`). UI action id `adding`. Cite UI `accounts-pane-claude-section.tsx:73-87`, runner `A/accounts-pane-account-actions.ts:156-239`.

1. Button shows spinner, all row buttons disabled (`claudeAction !== 'idle'`). A `Cancel` ghost button appears.
2. Renderer calls `claudeAccounts.add({runtime, wslDistro, copyLink})` (remote scope: `addClaudeAccountOnHost`).
3. Main `ClaudeAccountRegistration.signIn` (`M/claude-accounts/sign-in/claude-account-registration.ts:43-66`): new `uuid`, `prepareAccountFolder` creates `<userData>/claude-profiles/<uuid>/home` (`M/claude-accounts/profiles/claude-profile-paths.ts:63`).
4. Runs `claude auth login --claudeai` with env `CLAUDE_CONFIG_DIR=<that home>` (plus `BROWSER=<helper>` in copy-link mode), hidden, **600 000 ms** timeout (`claude-login-session.ts:6,69`, `claude-command-process.ts:230-245`). Claude itself opens the browser; user signs in with the account they want (private window for a second account).
5. Copy-link mode: the reference app points `BROWSER` at a tiny sh helper `.ref-sign-in-browser` inside the account folder that writes the URL to a `.link` file; the reference app waits up to 60 s for it, copies the URL to the clipboard, toasts `Sign-in link copied. Open it in a private window to sign in with a different account.` (failure `Could not copy the link.`) and keeps waiting for the login to finish. Only POSIX hosts and WSL (`canCopyClaudeSignInLink`). (`M/claude-accounts/sign-in/claude-sign-in-browser.ts:10-16,46-48`, `SH/claude-sign-in-link.ts`)
6. `finish()` reads the identity from the folder's state file (`claudeStateFile`). No login -> error. Duplicate (same email + org + runtime scope) -> folder deleted and error `This Claude account is already added.` (`:100-111`).
7. Persists `ClaudeManagedAccount {id,email,organizationUuid,organizationName,managedAuthPath,managedAuthRuntime,wslDistro,wslLinuxAuthPath,authMethod:'subscription-oauth',createdAt,updatedAt,lastAuthenticatedAt}` into settings `claudeManagedAccounts` (`:113-130`). Does NOT change the selection.
8. Any failure: the unfinished folder is deleted (`:56-65`), original error rethrown.
9. UI: roster refreshed, settings refetched (local scope). `switched` is false, action is `adding`, so toast `info` **title `Claude account updated.`** description `Account added. Select it to use it for the next Claude you start.` (`accounts-pane-account-actions.ts:189-221`)

Cancel: `claudeAccounts.cancelPendingLogin()`; the cancelled run resolves as `Claude sign-in was cancelled.` which the UI treats as non-error (no toast). Remote cancel can fail with toast `Could not reach the server to cancel yet.` (`A/sign-in/account-add-cancel-target.ts`, `LIB/provider-account-action-errors.ts:75-77`).

Errors (toast `error`, title `Claude account update failed.`, description = cleaned message with Electron IPC prefixes stripped): default `Claude sign-in failed. Please try again.`, `Sign in to this Claude account again before selecting it.`, `This Claude account is already added.`, `Choose a WSL distro before signing in.`, `That Claude account belongs to a different runtime.` (`LIB/provider-account-action-errors.ts:54-66`, `SH/claude-sign-in-link.ts:1`, `M/claude-accounts/selection/claude-account-selection.ts:25-29,196,205`).

### 5.2 Re-authenticate Claude

Row button `Sign in again` (or chevron > copy link). Action id `reauth:<id>`. Same login pipeline but `prepareAccountFolder` reuses the SAVED account's folder and runtime (`claude-account-registration.ts:68-74`). Updates identity/timestamps in place; no duplicate check for saved accounts (`!saved && ...` at `:100`). Toast: none unless the selection changed; errors as above. Disabled in remote scope.

### 5.3 Select Claude account / System default

Trigger: click the row button (or System default). Action `select:<id>` / `select:system`. Cite `claude-account-selection.ts:180-235`.

1. Refused with `Sign in to this Claude account again before selecting it.` if `needsSignIn` or the folder holds no login. Refused with `That Claude account belongs to a different runtime.` on runtime mismatch.
2. Write `activeClaudeManagedAccountId` and `activeClaudeManagedAccountIdsByRuntime` (`{host: id|null, wsl: {<distroKey>: id|null}}`). For a WSL target the legacy single id stays the host value (`:216-219`).
3. `runtimeAuth.syncForCurrentSelection(target)` rewrites the pointer file `<userData>/claude-profiles/selected-host` (contains the absolute account home path; empty/missing = System default). On error the previous selection is restored and the error rethrown (`:221-232`).
4. Usage refresh kicks off (failures never undo the switch).
5. UI: if the active id changed -> `handleRunningClaudeSessionsAfterSwitch` (5.7). If it returns `'show-confirmation'` -> `toast.info` title `Claude account updated.` description `{previous} -> {next}. The next Claude terminal you start uses it. Running Claude terminals keep their account.` (labels from `getClaudeAccountLabel`: email, `System default`, or fallback `Claude account`). (`accounts-pane-account-actions.ts:188-218`, `LIB/claude-account-label.ts`)

How a terminal picks the account: every new reference-app terminal gets env `REF_CLAUDE_PROFILE_POINTER=<userData>/claude-profiles/selected-host` and, if the user had one, `REF_CLAUDE_USER_CONFIG_DIR=<their CLAUDE_CONFIG_DIR>`; when the selection is already resolved it also gets `CLAUDE_CONFIG_DIR=<home>` and `REF_CLAUDE_INJECTED_CONFIG_DIR=<home>` (`M/claude-accounts/profiles/routing/claude-profile-router.ts:262-298`, env names `SH/claude-profile-routing.ts:2-8`). A `claude` shell function (bash/zsh, fish, PowerShell variants) is installed in the pane; on each `claude` invocation it re-reads the pointer file and runs the real binary with `CLAUDE_CONFIG_DIR` set to that folder (creates it `mkdir -m 700` if missing). An explicit `CLAUDE_CONFIG_DIR` set by the user in that pane wins; empty pointer restores `REF_CLAUDE_USER_CONFIG_DIR` or unsets the var. This is why switching affects the "next Claude you start in any tab", including already-open tabs. (`SH/claude-shell-function.ts:1-65`). Auth env vars `ANTHROPIC_API_KEY`, `ANTHROPIC_AUTH_TOKEN`, `CLAUDE_CODE_OAUTH_TOKEN`, `AWS_BEARER_TOKEN_BEDROCK` are stripped from launch env when routing to a managed account so they cannot override it (`M/claude-accounts/runtime-auth/environment.ts:8-13`; the exact condition for stripping is UNCONFIRMED).

Terminals opened before the Claude-account update show a banner `This terminal was opened before Ref's Claude account update, so claude here uses System default's login.` with `Open new terminal` and a help dialog `Why claude here doesn't use the selected account`. (`src/renderer/src/components/terminal-pane/provider-notices/claude-account-shell/ClaudeOldTerminalBanner.tsx`)

### 5.4 Remove Claude account

Row `Remove` -> dialog 3.4 -> `Remove account`. Cite `claude-account-selection.ts:145-178`.

1. Clear the account from every runtime selection (if it was selected the active id becomes null = System default).
2. `syncForCurrentSelection` so new launches stop using the folder.
3. Delete the folder `<userData>/claude-profiles/<uuid>` (`claude-account-folder.ts:162-191`). If deletion fails: account is KEPT in settings and error `Ref couldn't delete this Claude account's folder. Quit any Claude running in this account, then remove it again.`
4. Remove from `claudeManagedAccounts`, resync (removes pointer when last), evict usage cache, refresh usage.
5. Shared history stays: per-account homes link shared chat history with System default (`M/claude-accounts/profiles/setup/claude-profile-history.ts`, `claude-profile-sharing.ts`). Exact sharing mechanism UNCONFIRMED (not read).

### 5.5 Add Codex account

Trigger `Add account`, action id `adding`. Cite `M/codex-accounts/account-management/codex-account-registration.ts:63-78,192-271`.

1. `managedHomes.create(uuid, target)` -> `<userData>/codex-accounts/<uuid>/home` plus marker file `.ref-managed-home` (`M/codex-accounts/managed-homes/codex-managed-home-path.ts:37-41,102-108`).
2. `prepareManagedHomeForLogin`: mirrors the user's real `~/.codex/config.toml` into the new home; refuses if the config uses a non-OAuth provider (`assertOAuthAccountAddAllowed`).
3. Runs `codex login` (local) or `codex login --device-auth` (headless/remote host sign-in), with env `CODEX_HOME=<managed home>`, timeout **180 000 ms** (`codex-login-session.ts:21,299-311`). Browser link on stderr; renderer shows `CodexLoginLinkNotice`. On Windows the login runs in its own console (`buildWindowsHostInteractiveLoginSpawn`, `SH/windows-interactive-login-spawn.ts:28-57`) because it reads paste-code/device-auth prompts; whether that console is visible: UNCONFIRMED. On WSL it first checks Codex exists in the distro.
4. Reads identity (`email`, `providerAccountId`, `workspaceLabel`, `workspaceAccountId`) from the home. No email -> error `Codex login completed, but Ref could not resolve the account email.`
5. Persists `CodexManagedAccount` into `codexManagedAccounts` AND **sets it as the selected account** for its runtime (`activeCodexManagedAccountId` for host, `...IdsByRuntime`) (`:216-243`). Does not de-duplicate by email (two workspaces under one email are legitimate; hence the id-suffix disambiguation).
6. Rollback on failure: settings restored, runtime home resynced, managed home deleted unless "proof" the login finished (`removeUnlessUnproven`).
7. Quota refresh of outgoing account starts in background.
8. UI: no success toast. The restart logic (5.8) runs because `action === 'adding'`.

Errors: toast title `Codex account update failed.`, description cleaned: timeout -> `Codex sign-in took too long to finish. Please try again.`; 502/gateway -> `Codex sign-in is temporarily unavailable. Please try again in a minute.`; `Codex login failed: x` -> `x`; default `Codex sign-in failed. Please try again.` Cancellation is silent. (`LIB/provider-account-action-errors.ts:5-52`)

### 5.6 Re-authenticate / select / remove Codex

| Action | Behavior | Cite |
|---|---|---|
| Re-authenticate (`reauth:<id>`) | syncs config into the home, runs login in a **staging dir** `<home>/<staging>` (copying `config.toml`), imports auth only after a successful login (because `codex login` deletes existing auth first), re-reads identity, updates email/workspace/timestamps, keeps the previous selection (re-selects it only if `activateIfSelectionWasEmpty`), refreshes quota | `codex-account-registration.ts:101-190` |
| Select (`select:<id>` / `select:system`) | writes `activeCodexManagedAccountId(+IdsByRuntime)`; launch home resolves per section 6; no toast on success | `M/codex-accounts/account-management/codex-account-selection.ts:75-156` |
| Remove (`remove:<id>`) | deletes the managed home (session history + MCP logins inside); if selected falls back to System default | `codex-account-selection.ts`, dialog 3.4 |

How a Codex session picks the account: launch asks `prepareForCodexLaunch`; a managed host account returns its own `<userData>/codex-accounts/<uuid>/home` (set as `CODEX_HOME`); System default returns `null` so `CODEX_HOME` is left uninjected (the user's real `~/.codex`); legacy fallback is the shared `<userData>/codex-runtime-home/home`. (`runtime-home-service-launch.ts:38-82`, `runtime-home-service-paths.ts`) Codex chats (structured sessions) follow the CURRENT selection on their next message; terminals keep the home they launched with (`docs/site/content/docs/agents/codex-hot-swap.mdx`). Cross-account history sharing is a setting `codexShareHistoryAcrossAccounts` (absent = on) (`SH/global-settings-types.ts:384`); no UI for it in this pane at the baseline release (UNCONFIRMED where, if anywhere, it is exposed).

### 5.7 Claude: running terminals after a switch

Cite `LIB/claude-account-switch-sessions.ts` (policy `275-278`, outcomes `97-260`), dialog `src/renderer/src/components/ClaudeAccountSwitchDialog.tsx`, tree `ClaudeAccountSwitchSessionTree.tsx`.

| Policy | Behavior |
|---|---|
| `keep` (`Never restart`) | return `show-confirmation` (the plain toast from 5.3) |
| `restart` (`Always restart`) | restart eligible running sessions automatically; toast `Restarting 1 Claude session on {account}` / `Restarting {count} Claude sessions on {account}`; leftovers: `1 other session wasn't moved.` / `{count} other sessions weren't moved.` with action `Review`; shared-pane warning `1 Claude session stays on {previous} because another pane has the same conversation open. Restarting could reopen the other pane's conversation.` (plural form exists); unchecked terminals `Couldn't check 1 terminal for Claude. If Claude is running there, it stays on {previous} until restarted.` |
| `ask` (default; a switch made elsewhere, e.g. phone, is treated as `restart`) | modal dialog |

Dialog copy: title `Switched to {account}`; body `{count} Claude sessions are still running on {previous}. Restarting continues each conversation on {next}. Busy sessions wait for idle before restarting.`; review variant `{count} other Claude sessions weren't moved to {next}.`; checkbox `Don't ask again (restart automatically)` with hint `You can turn this off in Settings -> AI Provider Accounts.` (arrow glyph); buttons `Keep as is`, `Restart session` / `Restart {count} sessions`. Session tree: list label `Claude sessions to restart`; groups `Running on {account}`, `Not on {account}`, `Can't move`; reasons `WSL terminal`, `Uses your own Claude folder`, `Account unknown`, `Can't resume`, `Also open in another pane`; select-all aria `Select all sessions in {group}`; row status `Working` / `Idle`; row label fallback `Claude session`. "Don't ask again" writes `claudeAccountSwitchRunningSessions: 'restart'` (`claude-account-switch-sessions.ts:80-90`).

### 5.8 Codex: stale terminals after a switch

After add, select (when the active id changed), re-auth of the active account, or remove-of-active, `markLiveCodexSessionsForRestart` flags live Codex panes that launched on the old account (`A/accounts-pane-account-actions.ts:86-121`, `LIB`-adjacent `src/renderer/src/lib/agent-session/accounts/codex/codex-session-restart.ts:138-216`). Two surfaces:

| Surface | Copy | Cite |
|---|---|---|
| In-pane overlay (`role=dialog`, centered card `max-w-[30rem]`, `RefreshCw` icon) | eyebrow `Account switched`; title `Codex is still signed in as {previous}`; body `Restart this session to use {next}. It stays on the previous account until you do.`; buttons `Keep old account` (outline, also on Escape/backdrop) and `Restart` (primary, `RefreshCw`). Focus goes to the dialog, never to Restart. Label fallbacks `System default`, `Codex account`. | `src/renderer/src/components/CodexRestartChip.tsx:61-157`, `codex-session-restart.ts:255-264` |
| Status bar | `{count} Codex sessions are still on the old account.` / `Visible sessions restart now. Others restart when their worktree becomes active.` / buttons `Restart Session`, `Restart {value0} Sessions` | `SB/StatusBarAccountControls.tsx` |

Notices are restored after app restart for daemon PTYs that kept old env (`markRestoredStaleCodexSessionsForRestart`, `codex-session-restart.ts:219`). Dismiss also forgets the persisted pane record (`codexAccounts.forgetStalePanes`).

### 5.9 Remote Ref Server scope

When the settings host scope is a remote environment (`isRemoteAccountScope`): rosters, add, select, remove run on the SERVER; local settings untouched (`accounts-pane-account-actions.ts:71-75,174-176`).

| Change | Detail |
|---|---|
| Header caption | `Showing accounts managed by {server}. New accounts sign in there; you finish in this device's browser.` |
| Extra row | `ProviderHostScopeControl` with label prefix `Account scope`, server name fallback `the remote server` (`AccountsPane.tsx:121-145`) |
| Sign-in UI | `HostAccountSignInPrompt` replaces the local link notice. States: `Starting sign-in on {host}...`, `Open this page on this device and sign in. The account is saved on {host}.` with `Copy link` / `Open`; paste-code flow: `After you sign in, the page shows a code. Paste it here.` + `Continue`; device-auth flow: `Enter this code on that page:` + `Copy code`; `Finishing sign-in on {host}...`; `Copied`, `Could not copy`; `Cancel`. (`A/sign-in/HostAccountSignInPrompt.tsx`) |
| Disabled | `Sign in again` / `Re-authenticate` and chevron disabled; usage-polling and running-session policy hidden |

### 5.10 WSL runtime scope (Windows)

`Account location` picks where accounts are inspected/added. Accounts are tagged `managedAuthRuntime`/`managedHomeRuntime` = `host|wsl` + `wslDistro`; rows show a runtime badge; each distro has its own selection slot (`__default__` key for "WSL default"). WSL Claude homes live inside the distro; pointer is `~/<relative>` resolved by the guest shell. Status bar shows an `AccountRuntimeToggle` (host vs distros) above the account list. (`SB/status-bar-claude-accounts.ts:72-140`, `SB/status-bar-codex-accounts.ts:76-140`, `SH/agent-launch/startup/agent-launch-account-env.ts:1-14`)

---

## 6. Other places accounts appear or can be switched

| # | Surface | What | Cite |
|---|---|---|---|
| 1 | Status bar > Claude chip | Opens a menu (aria `Open Claude details and account switcher`). Variant `account`, 400 px wide, opens upward. Contents: top toggle (aria `Claude usage runtime`; host / WSL distros; hidden in chat mode), identity card, account list, footer. | `SB/ClaudeSwitcherForOwner.tsx:289-343`, `SB/ProviderDetailsMenu.tsx:92-139` |
| 1a | Identity card | Provider icon + name, `Updated {time}` or `Not yet updated`, bordered card with the ACTIVE account label (`System default` fallback) and the usage panel | `SB/ProviderIdentityCard.tsx:9-52` |
| 1b | Account list | Heading `Claude Account` with right-aligned column headers `Used`/`Left` (per user setting) and `Reset`. Rows: check icon column (active), label (email or `System default`), optional second line (`Sign in again to use this account`), inactive-account usage bars on the right. Click selects. Active row is disabled (no-op). Max height `min(300px,40vh)`, scrolls. | `SB/AccountSwitchList.tsx:12-43`, `SB/AccountSwitchRowItem.tsx:7-56` |
| 1c | Signed-out group | Accounts needing sign-in are listed under a `Signed out` heading with an inline `Sign in` action (local only); `Sign in to see usage` copy exists in inline usage. Sign-in runs the same re-auth as Settings. | `SB/AccountSwitchList.tsx:46-53`, `SB/ClaudeSwitcherForOwner.tsx:174-191`, `LIB/claude-account-sign-in.ts` |
| 1d | Footer | `Manage Accounts...` -> `openSettingsTarget({pane:'accounts', sectionId:'accounts-claude'})` + `openSettingsPage()`. When the ONLY row is the already-shown active account, the list collapses and the footer becomes `Add another account...` (UserPlus icon) with the same target. | `SB/AccountSwitchList.tsx:59-93`, `SB/ClaudeSwitcherForOwner.tsx:321-334` |
| 1e | Select failure | toast `Claude account update failed.` + description. After a successful switch the same running-session handling as 5.7 runs. | `SB/ClaudeSwitcherForOwner.tsx:120-172` |
| 2 | Status bar > Codex chip | Same pattern; aria `Open Codex details and account switcher`; usage-runtime aria `Codex usage runtime`; heading `Codex Account`; rows from `buildCodexStatusSwitchGroups` (`System default` first, then `getCodexAccountDisplayLabel` + detail line); deep link `sectionId:'accounts-codex'`. Stale-session strip from 5.8. | `SB/CodexSwitcherMenu.tsx`, `SB/status-bar-codex-accounts.ts:76-140` |
| 3 | Status bar > Usage roster panel | Footer panel titled `Usage` (`all agents`), `Refresh rate limits`, `Detailed`/`Compact` toggle, `Usage details & history`, each provider as a drill-in submenu, `Manage Accounts...`, per-provider `Sign in` | `SB/UsageRosterPanel.tsx` |
| 4 | Status bar empty state (no provider configured) | Title `Agent usage limits`; body `Connect your AI provider accounts to see their usage in real time and easily switch between accounts.`; `Supports:` list; primary `Connect an account`; secondary `Configure usage tracking`; `Hide from status bar`. Remote host variant: `Usage on {host}`, `No usage on {host}`, `Open {host} accounts`. | `SB/StatusBarUsageEmptyCta.tsx` |
| 5 | Native Claude chat (Chat UI) | Usage-limit strip: `Continue this chat without waiting:` then a full-width outline xs button that is **`Add Account...`** when 1 or fewer signed-in accounts (opens Settings at `accounts-claude` with `hostScope` of the chat's host and `intent:'native-accounts'`), else **`Switch Account`** (opens the switcher). Also `Hand Off to Another Agent`. If the chat cannot move: toast `This chat cannot move to another account. Hand it off to another agent instead.` Provider is hard-coded `'claude'`; no Codex equivalent here. | `SB/ProviderAccountChatButton.tsx:9-76`, `src/renderer/src/components/native-chat/usage/NativeChatUsageLimitActions.tsx`, `SB/ClaudeSwitcherForOwner.tsx:229-238` |
| 6 | Antigravity chat sign-in | Separate sign-in from `agy`; opens Settings > AI Provider Accounts > Antigravity. Strings `Starting sign-in...`, `Finishing sign-in...` | `src/renderer/src/components/provider-accounts/open-antigravity-sign-in-settings.ts` |
| 7 | Usage error text | `The selected Claude account needs you to sign in again. Open Settings > AI Provider Accounts, or choose System default.` | `SB/usage-error-copy.ts:201` |
| 8 | Mobile app | Screen title `Accounts`, header action `Refresh accounts`; sections include `System default`, accounts, `Other agents`; switch failure toast `Could not switch account`; `Host not found`; footer `Add or re-authenticate accounts from desktop Settings -> Accounts.`; confirm `Use reset`. | `mobile/src/accounts/MobileAccountsScreen.tsx:127,153,200,273,307,315,356,367` |
| 9 | CLI | `ref account add|list|select|rm` (section 8) | `src/cli/specs/account.ts` |
| 10 | Feature wall card | `UsageAccountsCard` in onboarding/feature wall | `src/renderer/src/components/feature-wall/agents-orchestration/UsageAccountsCard.tsx` |
| 11 | AI Vault sidebar | Account directory index (native + saved) | `src/renderer/src/components/right-sidebar/ai-vault/accounts/` |

NOT found in the baseline release source (grep of `claudeManagedAccounts|codexManagedAccounts|claudeAccounts.|codexAccounts.|AccountsState` in renderer): a command-palette entry for accounts, an account picker in the workspace-creation dialog, or an account item in a session/tab context menu. Absence is UNCONFIRMED (a different identifier could exist).

All deep links funnel through `openSettingsTarget({pane:'accounts', repoId:null, sectionId:'accounts-claude'|'accounts-codex', [hostScope, intent:'native-accounts']})` then `openSettingsPage()` (`SB/use-status-bar-controller.ts`, `SB/CodexSwitcherMenu.tsx` tail). Section ids come from `A/accounts-search.ts:7-13`.

---

## 7. Data model and storage

### 7.1 Settings (persisted in the app's global settings store)

| Key | Type | Default | Cite |
|---|---|---|---|
| `claudeManagedAccounts` | `ClaudeManagedAccount[]` | `[]` | `SH/global-settings-types.ts:315`, `SH/default-global-settings.ts:212` |
| `activeClaudeManagedAccountId` | `string|null` (host selection) | `null` | `:316`, `:213` |
| `activeClaudeManagedAccountIdsByRuntime` | `{host:string|null, wsl:Record<distroKey,string|null>}` | absent | `:317` |
| `claudeCopiedSystemDefaultNoticeDismissed` | bool | absent | `:319` |
| `claudeOAuthUsageEnabled` | bool | `true` | `:379`, `default-global-settings.ts:252` |
| `claudeAccountSwitchRunningSessions` | `'ask'|'restart'|'keep'` | absent = ask | `SH/claude-account-switch-settings.ts` |
| `codexManagedAccounts` | `CodexManagedAccount[]` | `[]` | `:311`, `default-global-settings.ts:209` |
| `activeCodexManagedAccountId` | `string|null` | `null` | `:312`, `:210` |
| `activeCodexManagedAccountIdsByRuntime` | `{host,wsl:{}}` | `{host:null,wsl:{}}` | `:313`, `:211` |
| `codexShareHistoryAcrossAccounts` | bool | absent = on | `:384` |
| `geminiCliOAuthEnabled` | bool | `false` | `:377`, `default-global-settings.ts:251` |
| `localAccountRuntime` / `localAccountWslDistro` | `'auto'|'host'|'wsl'` / string | `'auto'` / `null` | `:168-170` |
| `managedAccountDisplayNames` | map | HEAD only | HEAD `M/claude-accounts/selection/claude-account-selection.ts:41` |

### 7.2 Account records (`SH/managed-account-types.ts`)

```
ClaudeManagedAccount   {id: uuid, email, managedAuthPath, managedAuthRuntime?: 'host'|'wsl', wslDistro?, wslLinuxAuthPath?,
                        authMethod: 'subscription-oauth'|'unknown', organizationUuid?, organizationName?,
                        createdAt, updatedAt, lastAuthenticatedAt}                       (:71-84)
ClaudeManagedAccountSummary  = above minus paths, plus needsSignIn?:true, runsOnSystemDefault?:true, home?: string   (:86-103)
CodexManagedAccount    {id: uuid, email, managedHomePath, managedHomeRuntime?, wslDistro?, wslLinuxHomePath?,
                        providerAccountId?, workspaceLabel?, workspaceAccountId?, createdAt, updatedAt, lastAuthenticatedAt}   (:17-30)
Codex/ClaudeRateLimitAccountsState {accounts[], activeAccountId, activeAccountIdsByRuntime?, +Claude: systemDefaultEmail?,
                        systemDefaultOrganizationUuid?, systemDefaultHome?, systemDefaultMayBeCopied? ; +Codex: systemDefault?: CodexSystemDefaultIdentity}   (:58-64,120-131)
CodexSystemDefaultIdentity {hasAuth, authKind: 'oauth'|'api-key'|'none', email, providerAccountId, workspaceLabel}   (:46-56)
```

`needsSignIn` is computed (folder holds no login). `activeAccountId === null` means System default. Credentials/tokens are NEVER in settings; they live inside the vendor CLI's own folder.

### 7.3 Disk layout (Windows example; `<userData>` = `%APPDATA%\ref` in this install)

| Path | Contents | Cite |
|---|---|---|
| `<userData>/claude-profiles/<uuid>/home/` | the account's `CLAUDE_CONFIG_DIR` (vendor files) | `claude-profile-paths.ts:63` |
| `<userData>/claude-profiles/<uuid>/profile.json`, `settings-sync.json` | Reference-app bookkeeping (seen in dir listing; contents not opened) | listing only |
| `<userData>/claude-profiles/selected-host` | pointer file; absolute path of the selected home, empty = System default | `claude-profile-router.ts:74` |
| `<userData>/claude-accounts/`, `claude-runtime-auth/`, `claude-observed-config-dirs.json` | legacy/auxiliary (copy-based switching era, observed config dirs) | listing only, UNCONFIRMED semantics |
| `<userData>/codex-accounts/<uuid>/home/` (+ `.ref-managed-home`) | the account's `CODEX_HOME` | `codex-managed-home-path.ts:37-41,102-108` |
| `<userData>/codex-runtime-home/{home, migration-v1.json, shared-runtime-auth-provenance.json, system-default-auth.json, trust-grant-ledger.json}` | shared legacy runtime home + bookkeeping | `runtime-home-service-paths.ts`, listing |
| `<userData>/codex-pane-accounts.json` | persisted pane -> launch account records (used to restore restart notices) | listing; purpose inferred from `forgetStalePanes` |
| `<userData>/profiles/local-default/ref-data.json` | the settings store holding the keys in 7.1 | listing only, UNCONFIRMED exact nesting |

### 7.4 How each CLI is pointed at an account

| Provider | Per-account mechanism | System default |
|---|---|---|
| Claude | env `CLAUDE_CONFIG_DIR=<userData>/claude-profiles/<uuid>/home` (+ `REF_CLAUDE_INJECTED_CONFIG_DIR` same value, `REF_CLAUDE_PROFILE_POINTER`, `REF_CLAUDE_USER_CONFIG_DIR`) resolved by the pane's `claude` shell function from `selected-host` at each invocation | pointer empty: restore `REF_CLAUDE_USER_CONFIG_DIR` or unset `CLAUDE_CONFIG_DIR` |
| Codex | env `CODEX_HOME=<userData>/codex-accounts/<uuid>/home` fixed at launch | `CODEX_HOME` not injected (`~/.codex`) |
| OpenCode / Devin | private XDG dirs per managed profile (opencode 2: `opencode auth login --standalone`; devin: `devin auth login --force-manual-token-flow`) | system login unchanged |
| Antigravity | writes the chosen saved login into `agy`'s own credential store; verifies `agy` reports it | none ("Antigravity has no system default" for select) |

---

## 8. CLI parity (`ref account ...`)

Cite `src/cli/specs/account.ts:5-70`.

| Command | Usage | Notes |
|---|---|---|
| add | `ref account add [--agent claude|codex|opencode|devin] [--label <name>] [--integration <id>] [--method <id>] [--answer <key=value>]... [--json]` | default agent `claude`; runs `claude login` / `codex login` in THIS terminal; Codex uses device authorization; Antigravity not addable here (save from `agy` login in Settings) |
| list | `ref account list [--agent claude|codex|opencode|devin|antigravity] [--json]` | `system` = the provider's own login |
| select | `ref account select --agent <a> --account <id|email|label|system>` | email shared by several accounts is refused, pass the id; applies to launches after it |
| rm / remove | `ref account rm --agent <a> --account <id|email|label>` | destructive; deletes saved credentials (and OpenCode/Devin conversation data); stop its agents first; System credentials never removed |

---

## 9. Error and empty state catalogue

| Situation | Where | Copy |
|---|---|---|
| Roster load failed | toast.error | `Could not load provider accounts.` |
| Claude action failed | toast.error | title `Claude account update failed.` + cleaned message |
| Codex action failed | toast.error | title `Codex account update failed.` + cleaned message |
| User cancelled sign-in | none | silent (matches `Claude sign-in was cancelled.` / Codex cancelled constant) |
| Claude sign-in generic | description | `Claude sign-in failed. Please try again.` |
| Folder in use on remove | description | `Ref couldn't delete this Claude account's folder. Quit any Claude running in this account, then remove it again.` |
| Select broken Claude account | description | `Sign in to this Claude account again before selecting it.` |
| Duplicate Claude | description | `This Claude account is already added.` |
| Codex timeout | description | `Codex sign-in took too long to finish. Please try again.` |
| Codex gateway | description | `Codex sign-in is temporarily unavailable. Please try again in a minute.` |
| Codex no email | description | `Codex login completed, but Ref could not resolve the account email.` |
| Remote cancel too early | toast | `Could not reach the server to cancel yet.` |
| Account location save | inline | `Account location could not be saved. Try again.` |
| Empty Claude/Codex roster | dashed box | section 3.2 / 3.3 |
| Status-bar nothing configured | CTA card | section 6 row 4 |
| Switched Claude (policy keep/ask-dismissed) | toast.info | `Claude account updated.` + `{prev} -> {next}. The next Claude terminal you start uses it. Running Claude terminals keep their account.` |

---

## 10. Replica checklist (the usual mistakes)

- Do not require accounts. Always render the `System default` row first, always selectable, never removable.
- Row primary text is the email; secondary is `org . date`; do not invent plan/usage chips in the Settings row (usage is in the status bar).
- Claude and Codex are different: Claude add does not select, shows the toast; Codex add selects, shows no toast but arms the stale-terminal prompt. Claude has the copy-link chevron and policy setting; Codex has neither but has the login-link notice.
- "Sign in again" / "Re-authenticate" appear on every managed row, not only broken ones.
- Selection scope is per runtime, global to the machine, new launches only. Never model it per workspace/session.
- Accounts are folders owned by the vendor CLI; the app stores only metadata (email, org/workspace, timestamps, folder path) and a selection pointer.
- Deleting an account deletes its folder; never touch System default's folder/login.
- The status-bar switcher and Settings are two views of one state; both end in the same `selectAccount` call and the same post-switch handling.

---

## 11. Deltas in main HEAD (newer than the installed build)

Cite HEAD files under `src/renderer/src/components/settings/accounts/`.

| Change | Detail |
|---|---|
| Rename | Per-row ghost button `Rename` (`account-rename-button.tsx:47`) opens dialog: title `Rename account`, description `Only the name Ref shows changes. Leave it blank to show {email}.`, label `Display name`, buttons `Reset to default`, `Cancel`, `Save` (`account-rename-dialog.tsx:48-89`). Stored in `managedAccountDisplayNames`. Row title becomes the display name and the email moves to line 2 ("a named row keeps its sign-in email visible", `claude/accounts-pane-claude-account-row.tsx:57-60`). |
| Plan labels | Claude row line 2 = `joinAccountDetails([organizationName, plan, namedEmail, timestamp])` using observed plan (`getObservedAccountPlan`, `claude-account-row.tsx:58,119-131`). |
| Claude row split | Row extracted to `claude/accounts-pane-claude-account-row.tsx`. |
| Remove copy | Claude: `Ref deletes this account's own Claude folder and the sign-in saved in it on {host}. Your System default login and chat history shared with it stay. If it is selected, the next Claude you start uses System default.` Codex: `Ref deletes this account's Codex folder on {host}, including its sign-in, MCP logins and any Codex history stored only in that folder. This cannot be undone. If it is selected, the next Codex you start uses System default.` |

---

## 12. UNCONFIRMED / not verified

| Item | Why |
|---|---|
| Status-bar chip (collapsed) visual: exact segment layout, icon-only vs bar modes | only the menu/popover code was read; `StatusBarProviderSegment`/`ProviderSegment` not opened |
| Codex status-bar switcher menu internals beyond the target builder and strings | `CodexSwitcherMenu.tsx` only skimmed |
| Per-row JSX of Antigravity, Grok, Cursor, MiniMax, OpenCode Go, GLM cards | copy extracted, layout not read |
| Whether the Windows Codex login console window is visible | not run; spawn uses `cmd /c start /wait powershell -EncodedCommand ...` with `windowsHide:true` (`SH/windows-interactive-login-spawn.ts:42-56`) |
| Conditions under which Claude auth env vars are stripped | list read, condition (`stripAuthEnv`) not traced |
| Claude shared-history mechanism between account folders | files named, not read |
| Exact persisted nesting of settings in `ref-data.json` | file not opened (may hold credentials/other data) |
| `getCodexAccountAuthWarning` thresholds | not read line by line |
| Command palette / workspace-create / session-menu account entries | grep found none; absence not proven |
| Whether Rename shipped in a release after the next release | HEAD only as of 2026-11-17 |
| Mobile accounts screen layout beyond strings | only strings extracted |
