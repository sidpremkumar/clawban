| Setting | Key | At first | What it does |
| --- | --- | --- | --- |
| Beta updates | `app.betaUpdates` | false | Offers every build, not only the released ones. |
| Badge on the Dock icon | `app.dockBadge` | true | Counts the cards that wait for you. |
| Record timings | `app.perfTimings` | false | Writes how long things take to the log in Diagnostics. |
| Board for quick tasks | `app.quickAddBoard` | .None | Unset, it is the first personal board. |
|  | `app.tourSeen` | false | Whether Getting Started was shown. |
| Effects | `appearance.effects` | true | The captain's living claw and its crew in every theme, and the glow, the rain and the little creature of Blood and Hemo. Without them a theme keeps its colors and fonts. |
| Cards at work stand out | `appearance.loudWorkingCards` | false | Colors the whole card while its agent works, and a light runs round it. |
| Appearance | `appearance.mode` | .System | Light, dark, or as the Mac is. |
| Column colors | `appearance.roleColors` | Map.new() | A hex color by the column's role. |
| Color columns by status | `appearance.statusColors` | false |  |
| Use Linear's status colors | `appearance.syncLinearStatusColors` | true |  |
| Theme | `appearance.theme` | "sync" | `sync` follows T3 Code's. |
| Instructions for every captain | `captain.instructions` | "" | Each captain reads them when it starts. |
| Make a board each morning | `dueToday.auto` | false |  |
| Include overdue issues | `dueToday.includeOverdue` | false |  |
| Instructions for its captain | `dueToday.instructions` | "" |  |
| Start its captain | `dueToday.startCaptain` | true |  |
| Grafana address | `grafana.url` | "" | The token is a secret and not in this file. |
| Enable Hex | `hex.enabled` | false | While it is off, Clawban neither looks for Hex nor starts it. |
| Relays | `iphone.relays` | "" | The addresses of your relays, with commas between them. docs/relay.md says how to set one up. |
| Teams | `linear.teamKeys` | [] | The keys of the teams Clawban knows, such as ENG. |
| Open Linear issues in | `links.linear` | .None | Unset, it goes by which apps are there. |
| Address for pull requests | `links.pullRequestTemplate` | "" | With {owner}, {repo} and {number} in it. |
| Open pull requests in | `links.pullRequests` | .None | Unset, it goes by which apps are there. |
| Open agents in | `links.sessions` | .Clawban |  |
| Stages at once | `missions.maxParallelStages` | 0 | 0 is no choice and counts as 4; 12 at most. |
| Agent personas | `personas.items` | .None | Named roles for agents: the words each gets, its default model, and its medallion. |
| Remind me after | `reminders.afterHours` | 4 | Hours that a card has waited for you. |
| Remind me of waiting cards | `reminders.waitingThreads` | true |  |
| Actions | `review.actions` | .None | Commands for a pull request. Unset, each board has its own. |
| Review bots | `review.bots` | ["cursor"] | Logins whose comments are a bot's. |
| PRs per chunk | `review.chunkSize` | 50 | How many pull requests to load per repository or search before loading more. |
| Enable Reviews | `review.enabled` | true | While it is off, Clawban hides Reviews and stops fetching pull request lists from GitHub. |
| GitHub filter | `review.filter` | "" | Extra GitHub search terms added to Reviews, such as -author:app/dependabot or label:needs-review. |
| Merge by | `review.mergeMethod` | .Squash |  |
| Reviews scope | `review.scope` | .AllOpen | Which open pull requests to fetch from your boards' repositories. |
| Arguments for Antigravity | `rex.arguments.agy` | [] |  |
| Arguments for Claude Code | `rex.arguments.claude` | [] |  |
| Arguments for Codex | `rex.arguments.codex` | [] |  |
| Captains run in | `rex.defaultCli.captain` | .Claude |  |
| Cards run in | `rex.defaultCli.card` | .Claude |  |
| Minions run in | `rex.defaultCli.minion` | .Claude |  |
| Use Rex | `rex.enabled` | false |  |
| Repositories | `rex.localRepos` | [] |  |
| Packs | `skills.selectedPacks` | [] | The packs that go into the prompt of each agent Clawban starts. |
| Trusted repositories | `skills.trustedRepos` | [] | Folders whose `.claude/skills` may go into a prompt. Of any other none does. |
| Model | `t3.model` | .None | Unset, it is T3 Code's own choice. |
| Model for each role | `t3.models` | no_models() | Unset, it is the model above. |
| Provider | `t3.provider` | .None |  |
| Push to talk | `voice.holdKey` | .Option | The key that you hold to speak. |
| Speak acknowledgements | `voice.spokenAcks` | true | Says a few words when it has heard you. |
| Speech to text | `voice.sttBackend` | .Apple | What writes down what you say. |
| Speech model | `voice.sttModel` | .Default | Local model for whisper.cpp or MLX Audio. |
| Text to speech | `voice.ttsBackend` | .Apple | What reads answers to you. |
| Speech voice | `voice.ttsVoice` | .Default | Local voice for MLX Audio. |
