# Web → Mac/iPhone parity

Every screen and feature of the web app (`web/src/routes/app/`), and where it
stands in the native apps. Work down the batches in order; tick items here and
in `AGENTS.md` §6 as they land. "Web file" is where to read how it behaves.

Status: ✅ ported · 🟡 partly · ⬜ not yet

## Batch 1: navigation and everything read-only (done)

| Feature | Web file | Status | Notes |
| --- | --- | --- | --- |
| Glass shell, live island, back history | `shell/GlassShell.tsx`, `LiveIsland.tsx`, `sheetStack.ts` | ✅ | Back is a stack, not sliding sheets |
| Places menu (Overview, History, Recipes, Machine, Hidden) | `shell/PlacesMenu.tsx`, `navPlaces.ts` | ✅ | |
| Dashboard: "N need you.", runs, needs-you rows, lane | `dashboard/GlassDashboard.tsx`, `components/RunCards.tsx` | ✅ | |
| Done section | `dashboard/DoneSection.tsx` | ✅ | |
| Lane head resources (CPU · RAM · GPU) | `dashboard/GlassDashboard.tsx` | ✅ | From pushed `MACHINE_METRICS` |
| Session page: title, state, health, big %, bar | `SessionDetailPage.tsx`, `SessionTopBlock.tsx` | ✅ | |
| Session: time left, pace, usual time | `data/estimate.ts` | ✅ | Tiles; the web shows loss/GPU/VRAM tiles for training |
| Session: running command | `SessionTopBlock.tsx` | ✅ | `COMMAND_UPDATED` |
| Session: Commands list | `SessionCommands.tsx` | ✅ | `GET_HISTORY` for the Session |
| Session: Events | `EventsList.tsx` | ✅ | `GET_EVENTS` + live `EVENT` |
| Session: agent chat | `components/AgentChatView.tsx` | ✅ | `GET_CHAT`, refreshed on Session updates |
| Session: Health rows and evidence | `HealthPanel.tsx`, `HealthCard.tsx` | 🟡 | Rows yes; the health chart no |
| History page with search | `HistoryPage.tsx` | ✅ | `GET_HISTORY` / `SEARCH_COMMANDS` |
| Recipes page | `RecipesPage.tsx` | 🟡 | List only; running is batch 2 |
| Machine page: resources, hardware, daemon | `MachinePanel.tsx`, `ResourceBars.tsx` | ✅ | |
| Hidden Sessions page | `HiddenSessionsPage.tsx` | 🟡 | List only; restore is batch 2 |
| Sign in | `routes/auth/` | ✅ | Password or this Mac's token file |

## Batch 2: actions (they change Sessions: confirm first, daemon audits)

| Feature | Web file | Status | Wire |
| --- | --- | --- | --- |
| Answer y / n on a WAITING prompt | `dashboard/GlassDashboard.tsx` (`NeedsRow`) | ⬜ | Terminal input bytes (`sendBytes`) |
| Prompt choices (numbered menus) | `components/PromptChoices.tsx` | ⬜ | `ANSWER_PROMPT {session_id, event_id, option}` |
| Hide / restore / delete a Session; "Hide N finished" | `SessionRemoveActions.tsx`, `useSessionRemoval.ts` | ⬜ | `DISMISS_SESSION`, `RESTORE_SESSION`, `DELETE_SESSION` |
| Ctrl‑C with confirm (≥ 30 s) | `InterruptConfirm.tsx`, `phone/interrupt.ts` | ⬜ | Byte 0x03 |
| Kill with confirm | `InterruptConfirm.tsx` | ⬜ | `KILL` |
| Run a recipe (form, confirm) | `RecipesPage.tsx`, `recipeRules.ts` | ⬜ | `RUN_RECIPE` |
| Searchable output toggle | `SessionDetailPage.tsx` | ⬜ | `SET_OUTPUT_SEARCH` |
| Group a Session | `SessionTopBlock.tsx` | ⬜ | `SET_GROUP` |
| New Session | `NewSession.tsx` | ⬜ | `CREATE_SESSION` |

## Batch 3: terminal

| Feature | Web file | Status | Notes |
| --- | --- | --- | --- |
| Attach a terminal (read, then type) | `terminal/TerminalPane.tsx`, `useRealTerminalSession.ts` | ⬜ | `ATTACH` / `DETACH` / `RESIZE`, binary frames; SwiftTerm (new dependency, say why) |
| History replay, resume tags, prior parts | `terminal/priorParts.ts`, `resumeTags.ts`, `ResumeHistory.tsx` | ⬜ | `ATTACH {history: true}` |
| Key bar (Ctrl‑C, Esc, Tab, arrows) | `keybar.tsx` | ⬜ | |
| Phone terminal keyboard | `phone/PhoneTerminal.tsx`, `MOBILE_GLASS_SPEC.md` §4 | ⬜ | |
| Split view | `SplitViewPage.tsx`, `SplitPane.tsx` | ⬜ | |

## Batch 4: the prompt (⌘K) and search

| Feature | Web file | Status | Notes |
| --- | --- | --- | --- |
| Prompt bar and grammar (`go`, `y/n`, `run`, `find`, `split`, `kill`) | `shell/PromptBar.tsx`, `promptGrammar.ts`, `usePromptActions.tsx` | ⬜ | Deterministic, no AI |
| Suggestions | `Suggestions.tsx` | ⬜ | `COMPLETE` |
| Search across Sessions, Commands, output | `data/api/` search | ⬜ | `SEARCH` |
| Island inbox | `shell/IslandInbox.tsx` | ⬜ | |

## Batch 5: more Machines, Projects, Agents

| Feature | Web file | Status | Notes |
| --- | --- | --- | --- |
| Several Machines through the control | `data/api/index.ts` (control live), `MachinesTab.tsx` | ⬜ | `/api/v1/control/live` projection |
| Machine filter on the dashboard | `dashboard/GlassDashboard.tsx` | 🟡 | One Machine only for now |
| Project page | `ProjectPage.tsx` | ⬜ | |
| Agents page (agent Sessions, tokens) | `AgentsPage.tsx`, `AgentsTab.tsx` | ⬜ | |
| Health and metrics charts | `HealthChart.tsx`, `MetricsChart.tsx` | ⬜ | `GET_MACHINE_METRICS {range}` → `MACHINE_METRICS_HISTORY` |
| Resume history | `ResumeHistory.tsx` | ⬜ | |

## Batch 6: settings

| Tab | Web file | Status |
| --- | --- | --- |
| Account (change password, sign out everywhere) | `AccountTab.tsx` | ⬜ |
| Notifications (rules, journal) | `NotificationsTab.tsx` | ⬜ |
| Machines (add, pairing requests, worker updates, release) | `MachinesTab.tsx`, `AddMachineDialog.tsx`, `PairingRequestsCard.tsx`, `WorkerUpdatesCard.tsx`, `ControlReleaseCard.tsx` | ⬜ |
| Agents (tokens) | `AgentsTab.tsx` | ⬜ |
| Diagnostics | `DiagnosticsTab.tsx` | ⬜ |
| Simulation (dev only) | `SimulationTab.tsx` | ⬜ (probably never; it is a web dev tool) |

## Native only (no web equivalent)

Menu bar extra ✅ · local notifications ⬜ · Live Activities (F11) ⬜ ·
Keychain sign-in ✅ · `--snapshot` renders ✅
