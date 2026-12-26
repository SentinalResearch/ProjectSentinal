# Approved dependencies

Add to this list (with a reason) before using a new package.
Fewer dependencies = easier to understand, faster builds, fewer surprises.

## In use now

| Crate | Used in | Why |
|---|---|---|
| `serde` | protocol | Serialize/deserialize wire types |
| `serde_json` | protocol | JSON wire format |
| `thiserror` | protocol | Readable error enums |
| `rusqlite` (`bundled`) | store | Local SQLite persistence with a consistent bundled SQLite/FTS5 build |
| `sysinfo` | daemon | Cross-platform CPU, RAM, and process-tree sampling |
| `nvml-wrapper` (optional) | daemon | NVIDIA utilization, VRAM, temperature, and per-process GPU memory |
| `regex` | watcher | Deterministic built-in and declarative output matching |
| `insta` (dev) | watcher | Reviewable Event snapshots from saved real-world logs |
| `sha2`, `hmac` | daemon; `sha2` also cli (the checksum of a downloaded model file, 2026-12-26) | Machine-link credential hashes and keyed pairing-code hashes (4.0, approved 2026-10-02) |
| `reqwest` (`rustls-tls`, `json`, `http2`, no default features) | daemon | Worker-to-control HTTPS for pairing exchange, heartbeat, refresh, and disconnect (4.0, approved 2026-10-02). `http2` (adds `h2` and `tokio-util`): APNs accepts only HTTP/2 (4.N, approved by the owner 2026-12-13) |
| `web-push-native` 0.5 (`vapid`, no defaults) | daemon | Pure-Rust RFC Web Push encryption and VAPID request construction for the control-owned Push gateway (4.D, approved 2026-10-06) |
| `jwt-simple` 0.12 (through `web-push-native`'s re-export, not a direct dependency) | daemon | ES256 provider tokens for APNs from the owner's `.p8` key (4.N, approved by the owner 2026-12-13). The same crate already signs VAPID tokens, so no new code is built |
| `base64ct` 1.8 | daemon | Strict base64url encoding/decoding for VAPID and browser Push key material (4.D, approved 2026-10-06) |
| `jiff` 1.0 (`std`, `tz-system`, `tzdb-zoneinfo`; no defaults) | daemon | When the clock of this Machine shows 21:00 or 8:00, also when summer time starts or ends (J3.3, approved by the owner 2026-12-26 as D4). Reads the time zone files of the system; nothing is bundled |
| `nix` 0.28 (`user`, `socket`, `signal`, `process`; no defaults) | daemon | Keepers (T5, approved 2026-11-24 as Q1): the peer UID of a keeper socket (`getpeereid` / `SO_PEERCRED`) and signals to a Session's process group, through safe wrappers (the workspace forbids `unsafe`). The same version `portable-pty` already builds; the `socket` feature adds the small `memoffset` crate |
| `ghostty-vt` `=0.9.0` (libghostty-vt 1.0.1) | terminal-engine (daemon, cli) | The authoritative screen of every Session (T2, approved by the owner 2026-11-12; build gate passed 2026-11-22), and the CLI's local copy that paints a window of another size (option B, owner 2026-12-09). Named only in `crates/terminal-engine/src/lib.rs`. It is a fork, by prabirshrestha (repository `gpui-cn`), of `Uzaaft/libghostty-rs` 0.2.2; the C library it links is the official libghostty-vt release, pinned by sha256. macOS links the release's prebuilt XCFramework; Linux builds the pinned source with Zig 0.17.1. Release builds fetch both first with `scripts/fetch-terminal-engine.sh` and then build offline. Adds about 1.2 MB to an Apple silicon binary and 2.0–2.4 MB to a Linux one. Replaced `vt100` |
| llama.cpp v1.1.1 (C++, MIT; not a crate) | engine | Runs Sentinal's fine-tuned models in the separate program `sentinal-engine` (approved by the owner 2026-12-26, `docs/MODEL_ENGINE_DESIGN.md`). Source pinned by commit and sha256 in `scripts/build-model-engine.sh`; built without its server, tools and downloads. The program is 11 MB on a Mac; Linux on x86_64 has two of 5.9 and 6.1 MB. On Linux, Zig 0.17.1 (the one that builds libghostty-vt) links musl (MIT) and LLVM's libc++ (Apache 2.0 with exceptions), so nothing of glibc (LGPL) is inside; the notices are in `engine/NOTICES.txt`; nothing is added to `sentinal` or `sentinald` |

## Approved for later milestones

| Crate | Milestone | Why |
|---|---|---|
| `tokio` | 1 | Async runtime for the daemon |
| `axum` | 1 | HTTP + WebSocket API |
| `portable-pty` | 1 | Spawn shells in a PTY (Linux + macOS) |
| `tracing`, `tracing-subscriber` | 1 | Logging |
| `clap` | 1 | CLI argument parsing |
| `zstd` | 1 | Compress scrollback logs |
| `ts-rs` | 0 | Generate TypeScript types from protocol |
| `toml` | 1 | Parse daemon TOML for daemon startup and installed CLI address discovery |
| `tokio-tungstenite` | 1/4.A | WebSocket client transport for `ta` and control-to-worker terminal routing |
| `futures-util` | 1/1c.1 | Async WebSocket handling for the CLI and bounded file streaming for the daemon package service |
| `tower` (dev) | 1 | Exercise Axum routes in-process without network sockets |
| `argon2` | 1.1 | Hash and verify the single owner's password with Argon2id |
| `@xterm/addon-unicode11` (web) | Terminal upgrade T1 | Current Unicode character widths in the web terminal, so emoji and wide symbols take the cells the program assumed |

## Web (Milestone 1+)
`vite`, `typescript`, `react`, `@xterm/xterm`, `@xterm/addon-fit`, `@xterm/addon-webgl`,
`@tanstack/react-query`, `vitest`, Testing Library, Playwright, `react-router-dom`
(client-side application routes), `@fontsource/archivo` and
`@fontsource/jetbrains-mono` (self-host the approved UI fonts),
`@axe-core/playwright` `4.14.0`, dev only (the 4.I accessibility audit in
`e2e/accessibility.spec.ts`, approved by the owner 2026-11-27; brings
`axe-core`; never shipped)

## iOS app (Milestone 4.N)
`SwiftTerm` `=1.99.4` (MIT, Miguel de Icaza) in `ios/Sentinal`: the phone terminal's
screen, text input, selection and scrollback (design §5, approved by the owner
2026-12-11). Pinned with `exactVersion` in the Xcode project; 1.99.4 was the newest
release at least two weeks old (2026-11-24). Its manifest also names `swift-png`
(Linux, Windows and WASM only, not linked on iOS) and `swift-argument-parser` (its
own tools, not linked), and runs its build-info plugin at build time, which is why
command-line builds pass `-skipPackagePluginValidation`. `SentinalKit` has no
dependencies.

## Release automation (GitHub Actions)
Build-time only; nothing here ships inside Sentinal. Each action is pinned to a
full commit SHA in `.github/workflows/release.yml`, and
`scripts/tests/release-workflow-test.sh` refuses an unpinned one.

| Action | Why |
|---|---|
| `actions/checkout` | Check out the tagged commit, without persisting credentials |
| `actions/setup-node` | Node 22 for the production PWA build (pnpm through corepack) |
| `actions/attest-build-provenance` | Sigstore-signed build provenance per artifact, verified by the control before publishing |
| `actions/upload-artifact`, `actions/download-artifact` | Move per-target artifacts to the release job |

The runners also use `musl-tools` (Ubuntu apt) to link the Linux musl targets.

**Release signatures** use OpenSSH's `ssh-keygen -Y sign/verify`, a system tool
(OpenSSH 8.2 or newer, preinstalled on macOS and Ubuntu); no crate is added.
The owner signs locally; CI never holds a signing key.

## Intelligence (V2)
`llama.cpp` (server), `fastapi`, `transformers`, `trl`, `peft`, `datasets`
