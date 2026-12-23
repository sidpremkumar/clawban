# The Swift app's preferences and where they went

Every key the Swift app keeps in its preferences (domain `com.sidpremkumar.clawban`), found with
`grep -rnE 'UserDefaults|@AppStorage' Sources/Clawban` and by following the constants those lines name. The Swift files named
here are in the tag `v0.1.509`. S8's importer (`clawban_store::settings::prefs`) maps each one once; `KEYS` there is the same list, and a test compares the two.

- `settings.json` holds what someone chose. `ui-state.json` holds how the windows were left. Both have a `schema` of
  their own.
- `master` and `mate` in a key are the retired and internal names of the captain. The new fields say `captain`.
- The importer reads a file made by `defaults export com.sidpremkumar.clawban <file>`, never the one in
  `~/Library/Preferences`, which `cfprefsd` can leave behind the real values.

## Count

57 keys, each with its own row below. Two were added after the plan was written: `missionMaxParallelStages` and
`clawban.dockBadgeEnabled`.

| Count | What it counts |
| --- | --- |
| 54 | The plan's figure, from the S8 stage brief. This repo has no list of the keys behind it, so which of the 55 it missed isn't known. |
| 55 | The keys in the Swift sources at b0cd3ab, the commit this port follows: 46 single keys, and the 9 members of the three families below, each counted by itself. |
| 57 | Those 55, `missionMaxParallelStages` and `clawban.dockBadgeEnabled`. |

Three groups of keys are one name with an ending per role or CLI. Counting each group once would give 49 at b0cd3ab and 51
now, so neither 54 nor 55 is a count of families.

| Family | Members |
| --- | --- |
| Rex arguments, `rexCustomArgs.<cli>` | `rexCustomArgs.agy`, `rexCustomArgs.claude`, `rexCustomArgs.codex` |
| Rex default CLI, `rexDefaultCLI.<role>` | `rexDefaultCLI.card`, `rexDefaultCLI.mate`, `rexDefaultCLI.minion` |
| T3 model of a role, `t3Model.<role>` | `t3Model.agent`, `t3Model.mate`, `t3Model.minion` |

`t3Model` without an ending is a single key: the default the three roles fall back to.

`missionMaxParallelStages` came to `main` in #222, after b0cd3ab, and reached this branch's Swift sources with the merge in
#239. `MissionSettings::max_parallel` turns it into the domain's `MaxParallel`. The Settings screen for it is catch-up for
a later wave. `clawban.dockBadgeEnabled` came in #258.

## Keys

The Swift source is a file under `Sources/Clawban` and the name that holds the key. The Rust setting is a field of
`Settings` or `UiState` in `clawban_store::settings`.

| Key | Type | Default | Owner feature | New home | Swift source | Rust setting |
| --- | --- | --- | --- | --- | --- | --- |
| `boardScrollX` | dictionary: board id to number | empty | Board | `ui-state.json` `boards.scrollX` | `Services/BoardScrollMemory.swift` `key` | `UiState.boards.scroll_x` |
| `cardPanelWidth` | number | 400 (340 to 900) | Card panel | `ui-state.json` `panels.card` | `Services/PanelWidth.swift` `card` | `UiState.panels.card` |
| `clawban.bridgeGroupByBoard` | bool | false | Bridge | `ui-state.json` `bridge.groupByBoard` | `Views/BridgeView.swift` `groupKey` | `UiState.bridge.group_by_board` |
| `clawban.dockBadgeEnabled` | bool | true | Bridge | `settings.json` `app.dockBadge` | `Services/DockBadge.swift` `enabledKey` | `Settings.app.dock_badge` |
| `clawban.remindAfterHours` | integer | 4 | Reminders | `settings.json` `reminders.afterHours` | `Services/YourTurnFocus.swift` `hoursKey` | `Settings.reminders.after_hours` |
| `clawban.remindWaitingThreads` | bool | true | Reminders | `settings.json` `reminders.waitingThreads` | `Services/YourTurnFocus.swift` `enabledKey` | `Settings.reminders.waiting_threads` |
| `clawbanAppearanceMode` | text: light, dark, system | system | Appearance | `settings.json` `appearance.mode` | `Services/T3ThemeSync.swift` `appearanceDefaultsKey` | `Settings.appearance.mode` |
| `ClawbanBetaUpdates` | bool | false | Updates | `settings.json` `app.betaUpdates` | `Services/UpdateController.swift` `betaDefaultsKey` | `Settings.app.beta_updates` |
| `clawbanCustomRoleColors` | dictionary: column role to hex colour | empty | Appearance | `settings.json` `appearance.roleColors` | `Services/T3ThemeSync.swift` `customRoleColorsKey` | `Settings.appearance.role_colors` |
| `clawbanSyncLinearStatusColors` | bool | true | Appearance | `settings.json` `appearance.syncLinearStatusColors` | `Services/T3ThemeSync.swift` `syncLinearStatusColorsKey` | `Settings.appearance.sync_linear_status_colors` |
| `clawbanThemeSelection` | text: sync or a theme id | sync | Appearance | `settings.json` `appearance.theme` | `Services/T3ThemeSync.swift` `selectionDefaultsKey` | `Settings.appearance.theme` |
| `completedBoards.collapsed` | bool | true | Sidebar | `ui-state.json` `collapsed.completedBoards` | `Services/BoardCompletion.swift` `collapsedKey` | `UiState.collapsed.completed_boards` |
| `dueToday.auto` | bool | false | Due Today | `settings.json` `dueToday.auto` | `Services/DueToday.swift` `autoKey` | `Settings.due_today.auto` |
| `dueToday.includeOverdue` | bool | false | Due Today | `settings.json` `dueToday.includeOverdue` | `Services/DueToday.swift` `overdueKey` | `Settings.due_today.include_overdue` |
| `dueToday.instructions` | text | empty | Due Today | `settings.json` `dueToday.instructions` | `Services/DueToday.swift` `instructionsKey` | `Settings.due_today.instructions` |
| `dueToday.startMaster` | bool | true | Due Today | `settings.json` `dueToday.startCaptain` | `Services/DueToday.swift` `mateKey` | `Settings.due_today.start_captain` |
| `gettingStarted.seen.v2` | bool | false | Getting Started tour | `settings.json` `app.tourSeen` | `Models/GettingStarted.swift` `seenKey` | `Settings.app.tour_seen` |
| `grafanaURL` | text | empty | Grafana | `settings.json` `grafana.url` | `Services/GrafanaClient.swift` `urlKey` | `Settings.grafana.url` |
| `linearOpenTarget` | text: donzo, linearApp, browser | unset: by installed apps | Links | `settings.json` `links.linear` | `Services/LinearOpener.swift` `targetKey` | `Settings.links.linear` |
| `linearTeamKeys` | list of text | empty | Linear sync | `settings.json` `linear.teamKeys` | `Services/LinearSync.swift` `teamKeysKey` | `Settings.linear.team_keys` |
| `loudWorkingCards` | bool | false | Appearance | `settings.json` `appearance.loudWorkingCards` | `Views/Theme.swift` `loudWorkingKey` | `Settings.appearance.loud_working_cards` |
| `masterInstructions` | text | empty | Captain | `settings.json` `captain.instructions` | `Models/Models.swift` `globalKey` | `Settings.captain.instructions` |
| `masterPanelStates` | JSON as data: board id to panel state | empty | Captain panel | `ui-state.json` `boards.captainPanels` | `Models/MatePanelState.swift` `key` | `UiState.boards.captain_panels` |
| `masterPanelWidth` | number | 380 (300 to 4000) | Captain panel | `ui-state.json` `panels.captain` | `Services/PanelWidth.swift` `mate` | `UiState.panels.captain` |
| `mcpSessionAutoRestarts` | dictionary: thread id to list of times | empty | MCP sessions | dropped: the Swift app's record of the MCP sessions it restarted | `Services/AgentMonitor.swift` `autoRestartsKey` | none |
| `mcpSessionLastRestartAt` | dictionary: thread id to time | empty | MCP sessions | dropped: the Swift app's record of the MCP sessions it restarted | `Services/AgentMonitor.swift` `lastRestartKey` | none |
| `mcpSessionsRestartedForBuild.v2` | dictionary: thread id to build | empty | MCP sessions | dropped: the Swift app's record of the MCP sessions it restarted | `Services/AgentMonitor.swift` `restartedBuildKey` | none |
| `missionMaxParallelStages` | integer | 0: no choice, so 2 (at most 12) | Missions | `settings.json` `missions.maxParallelStages` | `Models/Missions.swift` `maxParallelStagesKey` | `Settings.missions.max_parallel_stages` |
| `perfTimingsEnabled` | bool | false | Diagnostics | `settings.json` `app.perfTimings` | `Services/PerfTimings.swift` `enabledKey` | `Settings.app.perf_timings` |
| `prOpenCustomTemplate` | text | empty | Links | `settings.json` `links.pullRequestTemplate` | `Services/PROpener.swift` `templateKey` | `Settings.links.pull_request_template` |
| `prOpenTarget` | text: browser, linearApp, donzoCode, custom | unset: by installed apps | Links | `settings.json` `links.pullRequests` | `Services/PROpener.swift` `targetKey` | `Settings.links.pull_requests` |
| `quickAddBoard` | text: board id | empty: first personal board | Quick Add | `settings.json` `app.quickAddBoard` | `Views/SettingsView.swift` `quickAddBoard` | `Settings.app.quick_add_board` |
| `review.actions` | JSON as text: list of actions | unset: the board's own list | PR review | `settings.json` `review.actions` | `Models/PRReview.swift` `storageKey` | `Settings.review.actions` |
| `review.bots` | text: logins with commas between | cursor | PR review | `settings.json` `review.bots` | `Models/PRReview.swift` `storageKey` | `Settings.review.bots` |
| `review.chatWidth` | number | 400 | PR review | `ui-state.json` `panels.reviewChat` | `Views/PRReviewBoardView.swift` `chatWidth` | `UiState.panels.review_chat` |
| `review.mergeMethod` | text: squash, merge, rebase | squash | PR review | `settings.json` `review.mergeMethod` | `Views/PRDetailView.swift` `methodRaw` | `Settings.review.merge_method` |
| `rexCustomArgs.agy` | list of text | empty | Rex | `settings.json` `rex.arguments.agy` | `Services/CLIModelCatalog.swift` `customArgsKey(for:)` | `Settings.rex.arguments.agy` |
| `rexCustomArgs.claude` | list of text | empty | Rex | `settings.json` `rex.arguments.claude` | `Services/CLIModelCatalog.swift` `customArgsKey(for:)` | `Settings.rex.arguments.claude` |
| `rexCustomArgs.codex` | list of text | empty | Rex | `settings.json` `rex.arguments.codex` | `Services/CLIModelCatalog.swift` `customArgsKey(for:)` | `Settings.rex.arguments.codex` |
| `rexDefaultCLI.card` | text: claude, codex, agy | claude | Rex | `settings.json` `rex.defaultCli.card` | `Services/CLIModelCatalog.swift` `defaultCLICardKey` | `Settings.rex.default_cli.card` |
| `rexDefaultCLI.mate` | text: claude, codex, agy | claude | Rex | `settings.json` `rex.defaultCli.captain` | `Services/CLIModelCatalog.swift` `defaultCLIMateKey` | `Settings.rex.default_cli.captain` |
| `rexDefaultCLI.minion` | text: claude, codex, agy | claude | Rex | `settings.json` `rex.defaultCli.minion` | `Services/CLIModelCatalog.swift` `defaultCLIMinionKey` | `Settings.rex.default_cli.minion` |
| `rexEnabled` | bool | false | Rex | `settings.json` `rex.enabled` | `Services/AgentRuntime.swift` `rexEnabledKey` | `Settings.rex.enabled` |
| `rexLocalRepos` | JSON as data: list of repos | empty | Rex | `settings.json` `rex.localRepos` | `Services/LocalRepoStore.swift` `storageKey` | `Settings.rex.local_repos` |
| `rexOnboardingBannerDismissed` | bool | false | Rex | `ui-state.json` `dismissed.rexBanner` | `Views/ContentView.swift` `rexBannerDismissed` | `UiState.dismissed.rex_banner` |
| `sessionLinkOpenTarget` | text: clawban, agentApp | clawban | Links | `settings.json` `links.sessions` | `Services/AgentSearch.swift` `key` | `Settings.links.sessions` |
| `sidebarActiveAgentsCollapsed` | bool | false | Sidebar | `ui-state.json` `collapsed.activeAgents` | `Views/ContentView.swift` `collapsed` | `UiState.collapsed.active_agents` |
| `sidebarWidth` | number | 230 (200 to 420) | Sidebar | `ui-state.json` `panels.sidebar` | `Services/PanelWidth.swift` `sidebar` | `UiState.panels.sidebar` |
| `statusColors` | bool | false | Appearance | `settings.json` `appearance.statusColors` | `Views/Theme.swift` `statusColorsKey` | `Settings.appearance.status_colors` |
| `suggestedMates.collapsed` | bool | false | Sidebar | `ui-state.json` `collapsed.suggestedCaptains` | `Services/SuggestedMates.swift` `collapsedKey` | `UiState.collapsed.suggested_captains` |
| `suggestedMates.dismissed` | list of Linear project ids | empty | Sidebar | `ui-state.json` `dismissed.suggestedCaptains` | `Services/SuggestedMates.swift` `dismissedKey` | `UiState.dismissed.suggested_captains` |
| `t3Model` | text | empty: T3's default | T3 models | `settings.json` `t3.model` | `Services/T3Client.swift` `modelDefaultsKey` | `Settings.t3.model` |
| `t3Model.agent` | text: provider/model | empty: `t3Model` | T3 models | `settings.json` `t3.models.agent` | `Services/T3Models.swift` `T3ThreadRole.defaultsKey` | `Settings.t3.models.agent` |
| `t3Model.mate` | text: provider/model | empty: `t3Model` | T3 models | `settings.json` `t3.models.captain` | `Services/T3Models.swift` `T3ThreadRole.defaultsKey` | `Settings.t3.models.captain` |
| `t3Model.minion` | text: provider/model | empty: `t3Model` | T3 models | `settings.json` `t3.models.minion` | `Services/T3Models.swift` `T3ThreadRole.defaultsKey` | `Settings.t3.models.minion` |
| `t3Provider` | text | empty: T3's default | T3 models | `settings.json` `t3.provider` | `Services/T3Client.swift` `providerDefaultsKey` | `Settings.t3.provider` |
| `uiZoom` | number | 1 (0.7 to 1.8) | Window | `ui-state.json` `zoom` | `Views/UIZoom.swift` `key` | `UiState.zoom` |

## Dropped

The three `mcpSession…` keys record which running threads the Swift app has restarted to give them its MCP server, and
when, so that it doesn't restart them over and over. They describe that server and that app's build numbers. The port's
MCP stage starts its own record.

## Retired before this port

Older builds left keys that no current one reads, and an installed copy can still have them: `toolbarGuideSeen`,
`gettingStarted.seen` and `mcpSessionsRestartedForBuild`. They aren't in the count, and the import's report names them
as not recognised.

## Not the app's own

macOS and Sparkle keep keys of their own in the same domain (`NS…`, `Apple…`, `SU…`). The importer counts them and
leaves them alone. Two of them are choices the user can make in Settings: Sparkle's `SUEnableAutomaticChecks` (look for
updates) and `SUAutomaticallyUpdate` (install them when the Mac is idle or the app quits; the Swift app's was a checkbox
in Sparkle's window). They belong to the updater, which reads and writes the same keys.

`AppleInterfaceStyle` also shows up in the search: the app reads it from the system's global domain and never sets it.
