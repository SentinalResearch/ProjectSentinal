# Sentinal — next release (draft)

*Draft, 2026-11-26. Not released; the owner picks the version and ships it
with `just ship X.Y.Z`, then renames this file to `vX.Y.Z.md`.*

## Before you update

- Back up each Machine first (`sentinal backup create`). Backups no longer
  contain browser sign-ins, so restoring one means signing in again.
- Updating from 2.12.0 is the first update that keeps live terminals: the
  2.12.0 daemon has keepers. Check this with `top` running
  (`docs/progress/acceptance-v1.md`, step 1, last box).
- Open browsers sign in once more after this update, because 2.12.0 kept no
  sign-ins. After that, restarts and updates keep you signed in.

## New

### Stay signed in
- Restarting or updating the daemon no longer signs every browser and
  `sentinal login` out. Sign-ins still last 24 hours. They are kept as
  hashes only and never go into backups.
- **Sign out everywhere** in Settings → Account ends every sign-in at once,
  this browser included.

### Project pages on the control
- Sessions on other Machines now bring their project with them, so the
  control's project pages and `go #project` in the prompt work. Only the
  project's ID is sent (the name from `projects.toml` in lower case with
  dashes, like `ml-vision`), never its folder. Each Machine needs this
  release for its Sessions to show a project.

### Smaller database, lighter daemon
- History no longer grows forever. After 90 days, a finished Session keeps
  its name and state, but its Events and Commands go (from search and
  History too), along with its metrics. Old minute metrics and the
  control's old notification records also go. Running Sessions and
  notifications still waiting to be sent are never touched. Change the age
  with `[storage] history_max_age_days`; `sentinal doctor` shows it. On a
  Machine with a lot of history, the first clean-up after the update runs
  in the background for a while, in small steps.
- The daemon no longer re-reads every stored Session twice a second for the
  control, and a restart no longer re-sends every Session to it.
- A Session you did not name is called after the Command running in it,
  such as `python3 serve.py`, instead of "Session 4". Only the program and
  plain words are used, never options, values or paths.
- The phone's Session page no longer shows empty LOSS, GPU and VRAM cells
  for Sessions that have none, such as AI agents and web servers.
- Safer rollbacks: if you ever go back from a later release to this one,
  anything the later release stored that this one does not understand is
  skipped instead of breaking the dashboard, Machines, history or push.

## For developers

- `POST /api/v1/auth/browser/logout-all` (cookie) and
  `POST /api/v1/auth/logout-all` (bearer). No protocol types change;
  `PROTOCOL_VERSION` stays 1.
- `browser-sessions.json` (0600) beside `auth.json`: `{version: 2,
  password, sessions: [{id, token_sha256, created_at, expires_at}]}`. Design:
  `docs/BROWSER_SIGNIN_DESIGN.md`.
- `ProjectedSession.project_id` (optional, left out when absent). A 2.12
  control ignores it and a 2.12 worker never sends it, so mixed versions
  keep working. `PROJECTION_SCHEMA_VERSION` stays 1.
- `Session.current_command_label` and `ProjectedSession.current_command_label`
  (optional, left out when absent; `protocol::command_label`). Older
  controls and workers ignore or never send it.
- Store migration 017 adds indexes only (`events`, `commands`,
  `metrics_minute`, `control_notification_intents`, `push_deliveries`); an
  older build opens the database as before.
