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

This slice runs on demo data (the same Machines and Sessions as the PWA's
mock adapter). Answers and Ctrl-C change only the demo; nothing is sent.
Debug builds accept `--session <machine>/<id>` to open a Session at launch.

Fonts: SF Pro and SF Mono for now. Archivo and JetBrains Mono (OFL) are
bundled in a later slice.
