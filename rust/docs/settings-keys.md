# The Swift app's preferences and where they went

Every key the Swift app keeps in its preferences (domain `com.sidpremkumar.clawban`), found with
`grep -rnE 'UserDefaults|@AppStorage' Sources/Clawban` and by following the constants those lines name. S8's importer
(`clawban_store::settings::prefs`) maps each one once; `KEYS` there is the same list, and a test compares the two.

- `settings.json` holds what someone chose. `ui-state.json` holds how the windows were left. Both have a `schema` of
  their own.
- `master` and `mate` in a key are the retired and internal names of the captain. The new fields say `captain`.
- The importer reads a file made by `defaults export com.sidpremkumar.clawban <file>`, never the one in
  `~/Library/Preferences`, which `cfprefsd` can leave behind the real values.

## Count

56 keys: 55 in this branch's `Sources/Clawban`, plus `missionMaxParallelStages`. The stage brief counted 54; counting
each computed key (`rexCustomArgs.<cli>`, `rexDefaultCLI.<role>`, `t3Model.<role>`) by itself gives 55.

`missionMaxParallelStages` came to `main` in #222, after the commit this port follows, so this branch's Swift sources
don't have it. It is mapped here all the same, because an installed copy can have it set, and
`MissionSettings::max_parallel` turns it into the domain's `MaxParallel`. The Settings screen for it is catch-up for a
later wave.

## Keys

| Key | Type | Default | Owner feature | New home |
| --- | --- | --- | --- | --- |
| `boardScrollX` | dictionary: board id to number | empty | Board | `ui-state.json` `boards.scrollX` |
| `cardPanelWidth` | number | 400 (340 to 900) | Card panel | `ui-state.json` `panels.card` |
| `clawban.bridgeGroupByBoard` | bool | false | Bridge | `ui-state.json` `bridge.groupByBoard` |
| `clawban.remindAfterHours` | integer | 4 | Reminders | `settings.json` `reminders.afterHours` |
| `clawban.remindWaitingThreads` | bool | true | Reminders | `settings.json` `reminders.waitingThreads` |
| `clawbanAppearanceMode` | text: light, dark, system | system | Appearance | `settings.json` `appearance.mode` |
| `ClawbanBetaUpdates` | bool | false | Updates | `settings.json` `app.betaUpdates` |
| `clawbanCustomRoleColors` | dictionary: column role to hex colour | empty | Appearance | `settings.json` `appearance.roleColors` |
| `clawbanSyncLinearStatusColors` | bool | true | Appearance | `settings.json` `appearance.syncLinearStatusColors` |
| `clawbanThemeSelection` | text: sync or a theme id | sync | Appearance | `settings.json` `appearance.theme` |
| `completedBoards.collapsed` | bool | true | Sidebar | `ui-state.json` `collapsed.completedBoards` |
| `dueToday.auto` | bool | false | Due Today | `settings.json` `dueToday.auto` |
| `dueToday.includeOverdue` | bool | false | Due Today | `settings.json` `dueToday.includeOverdue` |
| `dueToday.instructions` | text | empty | Due Today | `settings.json` `dueToday.instructions` |
| `dueToday.startMaster` | bool | true | Due Today | `settings.json` `dueToday.startCaptain` |
| `gettingStarted.seen.v2` | bool | false | Getting Started tour | `settings.json` `app.tourSeen` |
| `grafanaURL` | text | empty | Grafana | `settings.json` `grafana.url` |
| `linearOpenTarget` | text: donzo, linearApp, browser | unset: by installed apps | Links | `settings.json` `links.linear` |
| `linearTeamKeys` | list of text | empty | Linear sync | `settings.json` `linear.teamKeys` |
| `loudWorkingCards` | bool | false | Appearance | `settings.json` `appearance.loudWorkingCards` |
| `masterInstructions` | text | empty | Captain | `settings.json` `captain.instructions` |
| `masterPanelStates` | JSON as data: board id to panel state | empty | Captain panel | `ui-state.json` `boards.captainPanels` |
| `masterPanelWidth` | number | 380 (300 to 4000) | Captain panel | `ui-state.json` `panels.captain` |
| `mcpSessionAutoRestarts` | dictionary: thread id to list of times | empty | MCP sessions | dropped: the Swift app's record of the MCP sessions it restarted |
| `mcpSessionLastRestartAt` | dictionary: thread id to time | empty | MCP sessions | dropped: the Swift app's record of the MCP sessions it restarted |
| `mcpSessionsRestartedForBuild.v2` | dictionary: thread id to build | empty | MCP sessions | dropped: the Swift app's record of the MCP sessions it restarted |
| `missionMaxParallelStages` | integer | 0: no choice, so 2 (at most 12) | Missions | `settings.json` `missions.maxParallelStages` |
| `perfTimingsEnabled` | bool | false | Diagnostics | `settings.json` `app.perfTimings` |
| `prOpenCustomTemplate` | text | empty | Links | `settings.json` `links.pullRequestTemplate` |
| `prOpenTarget` | text: browser, linearApp, donzoCode, custom | unset: by installed apps | Links | `settings.json` `links.pullRequests` |
| `quickAddBoard` | text: board id | empty: first personal board | Quick Add | `settings.json` `app.quickAddBoard` |
| `review.actions` | JSON as text: list of actions | unset: the board's own list | PR review | `settings.json` `review.actions` |
| `review.bots` | text: logins with commas between | cursor | PR review | `settings.json` `review.bots` |
| `review.chatWidth` | number | 400 | PR review | `ui-state.json` `panels.reviewChat` |
| `review.mergeMethod` | text: squash, merge, rebase | squash | PR review | `settings.json` `review.mergeMethod` |
| `rexCustomArgs.agy` | list of text | empty | Rex | `settings.json` `rex.arguments.agy` |
| `rexCustomArgs.claude` | list of text | empty | Rex | `settings.json` `rex.arguments.claude` |
| `rexCustomArgs.codex` | list of text | empty | Rex | `settings.json` `rex.arguments.codex` |
| `rexDefaultCLI.card` | text: claude, codex, agy | claude | Rex | `settings.json` `rex.defaultCli.card` |
| `rexDefaultCLI.mate` | text: claude, codex, agy | claude | Rex | `settings.json` `rex.defaultCli.captain` |
| `rexDefaultCLI.minion` | text: claude, codex, agy | claude | Rex | `settings.json` `rex.defaultCli.minion` |
| `rexEnabled` | bool | false | Rex | `settings.json` `rex.enabled` |
| `rexLocalRepos` | JSON as data: list of repos | empty | Rex | `settings.json` `rex.localRepos` |
| `rexOnboardingBannerDismissed` | bool | false | Rex | `ui-state.json` `dismissed.rexBanner` |
| `sessionLinkOpenTarget` | text: clawban, agentApp | clawban | Links | `settings.json` `links.sessions` |
| `sidebarActiveAgentsCollapsed` | bool | false | Sidebar | `ui-state.json` `collapsed.activeAgents` |
| `sidebarWidth` | number | 230 (200 to 420) | Sidebar | `ui-state.json` `panels.sidebar` |
| `statusColors` | bool | false | Appearance | `settings.json` `appearance.statusColors` |
| `suggestedMates.collapsed` | bool | false | Sidebar | `ui-state.json` `collapsed.suggestedCaptains` |
| `suggestedMates.dismissed` | list of Linear project ids | empty | Sidebar | `ui-state.json` `dismissed.suggestedCaptains` |
| `t3Model` | text | empty: T3's default | T3 models | `settings.json` `t3.model` |
| `t3Model.agent` | text: provider/model | empty: `t3Model` | T3 models | `settings.json` `t3.models.agent` |
| `t3Model.mate` | text: provider/model | empty: `t3Model` | T3 models | `settings.json` `t3.models.captain` |
| `t3Model.minion` | text: provider/model | empty: `t3Model` | T3 models | `settings.json` `t3.models.minion` |
| `t3Provider` | text | empty: T3's default | T3 models | `settings.json` `t3.provider` |
| `uiZoom` | number | 1 (0.7 to 1.8) | Window | `ui-state.json` `zoom` |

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
leaves them alone. One of them is a choice the user can make in Settings: Sparkle's `SUEnableAutomaticChecks`. It
belongs to the updater, so the stage that builds the Rune updater's settings has to pick it up.

`AppleInterfaceStyle` also shows up in the search: the app reads it from the system's global domain and never sets it.
