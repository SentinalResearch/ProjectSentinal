# Sentinal for iPhone

The native iOS app (ROADMAP milestone 4.N, design `docs/NATIVE_APP_DESIGN.md`).

- `SentinalKit/` — wire types and screen rules, no UI and no network.
  `swift test` runs on a Mac and decodes the JSON fixtures in
  `crates/protocol/tests/fixtures`, so a wire change fails here too.
- `Sentinal/` — the SwiftUI app. Files in this folder are picked up by the
  Xcode project automatically.
- `Sentinal.xcodeproj` — open it in Xcode 27 or later; the target is iOS 26.

```
just ios-check
```

runs both: the package tests, then a simulator build.

## Connecting

On first run the app asks for the control's Tailnet address
(`https://<control>.<tailnet>.ts.net`) and the owner password, like
`sentinal login`. The password is sent once and never stored; the control's
24-hour sign-in token is kept in the Keychain for this device only. Then:

- one `GET /api/v1/control/snapshot`, then the ordered `/api/v1/control/live`
  stream; a gap or `SNAPSHOT_REQUIRED` loads a new snapshot, a dropped
  connection retries with backoff, an ended sign-in returns to the connect
  screen;
- the words of a waiting question come from the owning Machine
  (`GET_EVENTS` for that one Event over its Session socket), never from the
  control's store;
- y / n and ^C go to the owning Machine as terminal frames, which the daemon
  audit-logs before the PTY sees them.

"Look around with demo data" uses the same Machines and Sessions as the PWA's
mock adapter; there answers and ^C change only the demo.

## Trying it against an isolated control

Debug builds also accept `http://127.0.0.1:<port>` (release builds take only
HTTPS on `*.ts.net` or a `100.64.0.0/10` address). To try the app without
your real control, run a throwaway control the way `web/playwright.config.mjs`
does: a `daemon.toml` with `bind = "127.0.0.1:7461"`, `isolated = true`,
`data_dir` and `config_dir` in a temporary folder, `[control] enabled = true`,
then `POST /api/v1/auth/setup` with its Machine token to set a test password.
The simulator reaches the Mac's `127.0.0.1` directly.

Debug builds accept `--session <machine>/<id>` to open a Session at launch and
`--demo` to start on demo data.

Fonts: SF Pro and SF Mono for now. Archivo and JetBrains Mono (OFL) are
bundled in a later slice.
