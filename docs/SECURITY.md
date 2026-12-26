# Security and privacy

This document separates implemented protections from known release gates. A
planned guarantee is not considered active until its tests and roadmap
checkbox are complete. The live remediation status is in `AUDIT_TRACKER.md`.

## Current remote boundary

- The daemon accepts only loopback or Tailscale addresses and rejects
  `0.0.0.0`, `::`, and ordinary LAN addresses.
- Route authentication is explicit by class: health and auth status/login are
  public; first setup requires the local Machine token; terminal/data routes
  accept an authorized Machine token or owner browser Session; registry and
  pairing-management routes require an owner browser Session; pairing
  exchange uses its single-use code; link heartbeat/refresh/disconnect and
  worker identity use their directional link credentials.
- The Machine token is generated from 256 random bits, stored mode `0600`,
  compared without early exit, and retained for CLI/bootstrap access.
- One owner password is stored only as an Argon2id hash. Browser sessions
  (and `sentinal login`'s) last 24 hours and survive a daemon restart: they
  are kept in `browser-sessions.json` (0600, beside `auth.json`) as the
  SHA-256 of each token, never the token, and are left out of `sentinal
  backup`. Logout and *Sign out everywhere* revoke them
  at once and report success only once a restart cannot bring them back; a
  failed one can be retried. A password change ends them even if the file
  cannot be written: the file belongs to one password. Password attempts are
  rate-limited per client key.
  An app (the iPhone or Mac app) signs in with the same password and a
  device name (`device_name` on `POST /api/v1/auth/login`). Its sign-in is
  kept the same way but lasts 30 days from its last use: using it renews it,
  written at most once a day. Settings → Account lists each app by name and
  signs one out (`GET /api/v1/auth/devices`,
  `POST /api/v1/auth/devices/{id}/revoke`, owner sign-in only, never the
  Machine token). Sign out everywhere and a password change end apps too. Direct mode uses the peer IP. Tailscale Serve
  mode currently accepts `Tailscale-User-Login` from a loopback proxy; a
  second global limiter is still required because another local process can
  spoof that header and vary the key.
- Browser authentication uses a same-origin owner Session cookie. Production
  cookies are `Secure`, `HttpOnly`, `SameSite=Strict`, scoped to `/`, and have
  no `Domain`; JavaScript never receives the bearer and WebSocket URLs contain
  no credential. A separately named non-Secure cookie exists only when the
  daemon is explicitly in development mode. CLI and Machine clients continue
  to use bearer/link headers, and production rejects query-token auth.
- Search never reads terminal output unless the owner opts a FULL Session
  in (*Searchable output*, 5.S). Then the Machine scans that Session's saved
  log only when searched, indexes nothing, and returns matching lines with
  secret-shaped values (named secrets, bearer tokens, URL credentials,
  well-known token formats, private-key headers) replaced by `[redacted]`.
  Redaction is best effort; keep the opt-in off for Sessions that print
  secrets in other shapes.
- Every remote terminal input frame appends timestamp, client address,
  Session ID, and byte count to `audit.jsonl`. The input payload is excluded.
  The record is written before the bytes reach the PTY and input that cannot
  be recorded is refused, so a record means input was attempted (a write that
  loses a race with the shell exiting is recorded but never delivered).
- Finished FULL Sessions reject input, resize, signal, and kill before a PTY
  handle or input audit entry is touched. A closed-device race is reconciled
  once and returned as a stable Session error, never a raw OS `EIO`.
- PTY output is retained in compressed Session logs. Terminal output is
  untrusted and is never executed. Per-Session in-memory scrollback is
  bounded, but total compressed-log and JSONL audit quotas, rotation, and
  secure purge are still V1 release blockers because output may contain
  printed secrets.
- The daemon creates its data directory and `sessions/` as `0700`, and
  Session logs, SQLite (with its WAL/SHM files), and audit logs as `0600`,
  whatever the umask. An existing data directory or database that is wider is
  tightened at startup.
- Adopted log tails open one read-only handle, refuse symlinks, non-regular
  files, and files owned by another user, and verify the opened handle is the
  file the path names. Unsafe changes stop the tail with a warning. An
  adopted process's argv is used in memory to choose a watcher adapter and
  is never persisted.
- The Machine page shows the command line of Session processes and of any
  process using a GPU, in the owner's reply to `GET_MACHINE_DETAILS` only
  (F5, J1; approved by the owner 2026-12-24). It is cut to 200 characters,
  and secret-shaped values are hidden, including the word after an option
  named like a secret (`--api-key abc`). A secret that nothing marks as one
  (`-p hunter2`) is not recognised and is shown. It is never stored, logged,
  or projected to the control's read model.
- The checkpoint search (J1) lists file names, sizes and times below a
  running training or GPU Command's folder. It opens no file, follows no
  symbolic link, and stops at 20,000 entries. Only the newest checkpoint's
  relative path is sent, in the same reply.
- Jobs (J2) are added, started and changed only by the owner's clients, over
  the same authenticated API as Sessions. The agent API and the local socket
  have no Job request. Adding or checking a Job runs only `git` (`rev-parse`
  and `diff`) in its folder and the login shell that reads `PATH`. Every
  change is written to `job-audit.jsonl` with the Job's ID and who asked,
  never its command. A Job's command is stored on its own Machine and is not
  projected to the control's read model.
- The local model of a Machine can be turned on, off or changed by the owner's
  signed-in browser, never by an agent. The browser picks from what the Machine
  has and never sends a path. Each change is in `model-audit.jsonl` with the
  file's name and who asked. Test questions are not saved.
  A full test uses failures that come with Sentinal and keeps only its numbers.
- An approved list (J3) can start only what the owner saw: each Job's command,
  folder, inputs and code version have a fingerprint, and any difference
  refuses the approval or holds the Job. It ends by itself, after 7 days at the
  latest. Approving, ending and "hands off" are owner requests like the others
  and are audited; a start by the queue names its list. A script that the
  command calls is covered only as far as git tracks it.
- A retry needs the same approval as the run before it: the same command and
  code, within an approved list that is still open, or within 12 hours of the
  run that the owner started. At its time limit a Job's processes are sent
  signals: those in its shell's terminal session, and those whose environment
  names both its Session and this daemon's socket. No other process is.
- Messages about Jobs (J3.3) carry counts and Job names, never a command, a path
  or output. A name that was made from the command or looks like a path is sent
  as "Job 7". A message approves and answers nothing: a tap only opens the Jobs
  page. When they are sent is an owner request; the agent API has none.
- Pausing, resuming, answering a question, "I'm using this" and "I'm done" (J4)
  are owner requests too; the agent API has none of them. A freeze sends STOP
  only to the Job's own processes, found as at the time limit, and writes each
  one's PID and start time down first. Waking sends CONT only to processes that
  still match both, so a reused PID is never signalled. A program is ended with
  force only after the owner's answer, and an answer names its question, so a
  late one does nothing. The owner's model is started from a Recipe the owner
  chose; its values are quoted like any Recipe's. Deciding whether a checkpoint
  is complete reads names, sizes, times and open files, never contents.
- `sentinal job` uses that same API with this Machine's token, or the owner's
  sign-in for another Machine. It refuses changes without a terminal. This
  stops mistakes by scripts and agents, not a program that runs as the owner.
- Shell-integration signals (OSC 133 prompt/command marks and OSC 7420
  command text and cwd) count only when tagged `;sentinal=<nonce>`. Each FULL
  Session gets a fresh 128-bit nonce in `SENTINAL_OSC_NONCE`; the hook copies
  it into a shell variable and unsets the variable (before user rc files on
  zsh and bash; fish's `-C` runs after `config.fish`), so a program's output cannot forge Command history, exit codes, cwd, or the
  Watch prompt report. A process the user starts in the same shell could
  still read that shell's memory; that is inside the user's own trust boundary.

`just network` is the combined development path for remote browser testing.
`just agent` binds only the worker daemon; `just control` binds only Vite and
proxies to the installed persistent control. The compatibility form
`just control WORKER_IP=...` proxies to one direct worker. Every role
asks Tailscale for its Machine's IPv4 address, validates all addresses are in
`100.64.0.0/10`, rejects occupied/malformed ports, and never falls back to a
wildcard, ordinary LAN, fixtures, or localhost. Same-origin Vite proxying
keeps browser credentials out of frontend configuration. These launchers do
not bypass Tailnet ACLs or the host firewall and are not public-internet
deployment mechanisms.

The release installer likewise requires an exact validated Tailscale bind.
It accepts only current-user-owned, non-group/world-writable source binaries,
uses atomic program replacement, creates owner-only config/data directories,
and renders service files containing paths but no token or password hash.
Reinstall preserves credentials and user data. Uninstall retains them by
default; data deletion requires the exact resolved data path. Operational
commands and backup boundaries are documented in `docs/SETUP.md`.

## Package and enrollment boundaries

Sentinal package delivery and Milestone 4.0 enrollment are intentionally
separate security ceremonies:

| Credential/state | Location | Purpose |
|---|---|---|
| Owner password hash | control Machine | Human login to the local control UI |
| Machine token | each Machine only | Local daemon bootstrap/CLI boundary; refused for pairing routes |
| Pairing code | HMAC on control; plaintext shown once | 50-bit, 10-minute, single-use connect authority |
| Worker credential | plaintext on worker, SHA-256 on control | Worker → control heartbeat, refresh, disconnect |
| Control credential | plaintext on control (`machine-credentials.json`), SHA-256 on worker | Control → worker identity (routing in 4.A) |
| Browser Session | browser + control Machine | Owner UI access; contains no worker credential |

The private package URL contains none of these secrets. Install/reinstall
leaves a worker `UNPAIRED`. `sentinal connect` reads the code through a hidden
TTY prompt or bounded stdin; there is deliberately no pairing-code argv,
query-string, environment, or service-file form. A stable Machine ID is
authorization-neutral and separate from the editable display name.

The control role remains owner-operated inside Tailscale. It may serve
verified packages and hold the Machine registry, but it is not a required
vendor cloud. The approved design is recorded in
`docs/progress/milestone-4.0.md`; the enforced rules are:

- **Codes.** Ten Crockford symbols (50 bits) from `/dev/urandom`, valid
  until exactly 10 minutes after creation, stored only as
  `HMAC-SHA256(pairing_key, code)` with the key in the owner-only
  `machine-credentials.json`. One SQL statement consumes a code together
  with the registry write, so two racing exchanges link exactly one worker.
  Wrong, expired, used, and cancelled codes all answer `INVALID_CODE`.
- **Limits.** At most 5 outstanding codes and 10 created per 10 minutes. The
  20th wrong code in 10 minutes locks pairing (`PAIRING_LOCKED`) for the rest
  of the window and cancels every outstanding code. A password change also
  cancels them.
- **Owner only.** Code creation, status, cancel, registry, rename, and revoke
  require an owner browser Session; the Machine token gets `403`.
- **Links.** Each exchange creates two directional 256-bit credentials. Each
  side keeps the plaintext it presents and only a SHA-256 of the one it
  verifies. Credentials expire after 90 days, refresh with 30 days left, and
  the replaced worker credential works for 60 more seconds.
- **Heartbeats.** The worker dials out every 30 s (±10 %). The control
  requires a strictly increasing sequence, a clock within 5 minutes, and a
  Tailscale endpoint (loopback only in development). A Machine is offline
  after 90 s without one.
- **Revocation** removes one Machine's links and control credential; its
  next heartbeat gets `LINK_REVOKED` and the worker deletes its credentials.
  Other Machines, browser Sessions, and local Sessions are untouched.
- **Deleting a revoked Machine** (owner only; refused for any other) clears its
  name, address and health history on the control and is audited as `DELETED`.
  Its ID and the SHA-256 hashes of its revoked credentials stay, unlisted, so a
  worker that was away still gets `LINK_REVOKED`.
- **Origins.** Every HTTP route and the WebSocket upgrade enforce an exact
  `allowed_origins` list. Requests without `Origin` (CLI, worker links) are
  allowed; `Origin: null` never is; an empty list admits no browser; `*`,
  paths, and plain HTTP (outside development) are refused at startup.
- **Tailscale Serve identity.** With `behind_tailscale_serve = true`, login
  lockout keys on `Tailscale-User-Login` from loopback peers only, so one
  tailnet user cannot lock out another; the header is ignored otherwise. The
  loopback trust boundary does not authenticate the local proxy process, so a
  spoof-resistant or global secondary attempt budget remains required.
- **Redaction.** Codes and credentials are a `Secret` type whose `Debug` and
  `Display` print `[redacted]`. `pairing-audit.jsonl` (control) and
  `link-audit.jsonl` (worker) are owner-only and record kind, IDs, peer, and
  reason only. Tests sweep registry responses, audits, link files, CLI
  output, and browser storage for planted secrets.
- **Identity.** The Machine ID is a ULID created once by the daemon in
  `machine-id.json` (0600) and never by install or update. A corrupt file is
  reported, never overwritten; only `sentinal identity reset` replaces it.

The implemented package boundary is intentionally narrower than the terminal
API:

- `sentinald` binds the package router only to loopback; Tailscale Serve
  supplies the `.ts.net` HTTPS endpoint. Funnel is forbidden.
- Tailnet Grants/ACLs authorize downloads. Unpaired workers cannot present a
  Sentinal Machine credential, so package GETs neither accept nor require the
  Machine token or owner password.
- The router exposes only `install.sh`, bounded channel/release manifests, and
  exact manifest-declared artifacts. It has no upload endpoint, control API,
  WebSocket, terminal route, or caller-provided filesystem path.
- Publishing is a same-user local operation in owner-only directories. The
  stable pointer changes only after immutable files are complete.
- HTTPS authenticates the Tailnet name and SHA-256 detects corruption or
  truncation. Neither protects against a compromised control Machine or
  publisher; independent artifact signing needs separate approval.
- Package audits contain timestamp, route class, release/target, status, and
  byte count only. Headers, queries, credentials, terminal data, and local
  paths are excluded.
- `sentinal update` takes its origin only from owner-written release metadata
  and revalidates a credential-free HTTPS `.ts.net` origin. Downloaded
  bootstrap scripts are capped at 64 KiB.

## Notification and production PWA boundaries

- Only stored structured Events enter notification rules. Delivery never
  scrapes terminal output independently, and presentation omits raw lines,
  Command text, checkpoint paths, topics, and credentials. A failed Command's
  notification may name its reason, in fixed words only ("out of GPU memory").
- The proof line of a failure is untrusted output: it is shown as plain text,
  never as a link. The dashboard projection, and so agents and push, gets the
  reason only. The one suggested Command comes from the owner's own Commands;
  its button types it into a new terminal and never presses Enter.
- `notify.toml` must be a same-user-owned regular file with mode `0600` in an
  owner-only directory. Its token is sent only in the ntfy authorization
  header and is never returned to the browser, journal, audit log, or error.
- The SQLite outbox bounds pending work, concurrency, attempts, retry delays,
  and retained terminal delivery history. Event work only enqueues, so a slow
  notification server cannot block PTY, Metrics, or watcher processing.
- Notification actions are built only from a verified HTTPS control origin
  and encoded Machine and Session IDs. An unpaired worker omits the action.
  Terminal output, titles, Commands, and Event text never become a URL.
- The installed PWA shell is served from the loopback package listener through
  Tailscale Serve. Only allow-listed files below the configured web root are
  readable; symlinks, traversal, unknown paths, and oversized files fail
  closed. API, WebSocket, auth, replay, pairing, and package routes take
  precedence over SPA fallback.
- The service worker caches only the versioned public app shell. It bypasses
  API/package routes and never caches authentication responses, terminal
  bytes, notification data, or Machine credentials. Packaged releases get a
  distinct cache identity and remove old shell caches on activation.

## Data Sentinal records

| Data | Stored | Notes |
|---|---:|---|
| Terminal output from FULL Sessions | yes | compressed append-only Session log |
| Exact Command text and cwd | yes | structured SQLite history |
| Command exit and duration | yes | structured SQLite history |
| Why a Command failed | yes | with the Command in SQLite: a fixed reason, one output line and the changed options, secrets hidden (best effort); deleted with the Command |
| Failures given to the local model | no | only after `sentinal think on`: the Command and its last lines, secrets hidden (best effort), go to a `llama-server` on `127.0.0.1` that needs a random key; only the program the daemon started may ask for them. `think.log` holds errors, never output |
| Answers to "Was this right?" | only when pressed | the Command, its last 80 lines and up to 6 early ones, the reason and the answer, secrets hidden (best effort), in owner-only `failure-answers.jsonl` on that Machine, at most two 8 MiB files; not removed with the Session |
| Machine/Session Metrics | yes | raw retention then minute aggregates |
| Remote input metadata | yes | audit JSONL, without payload bytes |
| Raw keystroke payload as its own log | no | must remain absent |
| Password plaintext | no | only Argon2id hash is stored |
| Explicit adopted log content | observed, not copied | PROCESS_LOG tails the same-user source read-only into bounded deterministic watchers |

Commands may appear in PTY output because an interactive shell echoes them.
Hidden prompts such as password entry disable echo and therefore do not
appear in the output log. No component may add a separate keystroke recorder.

## Milestone 1b local boundary

External shell reporting, auto-wrap, and adoption use a private per-user Unix
socket. The implementation must:

- create the socket with mode `0600` in a user-owned directory;
- reject a peer whose OS-reported UID differs from the daemon UID;
- use bounded, versioned messages and recover from malformed messages;
- remove only a verified stale socket owned by the same user;
- refuse symlinks anywhere in the configured path, foreign-owned private
  parents, and non-sticky group/world-writable ancestors (macOS's fixed
  `/var` and `/tmp` system aliases are the only trusted aliases);
- expose no terminal-input operation on the local reporting protocol;
- keep hook reporting silent and asynchronous when unavailable.

Implemented in 1b.0 (`crates/daemon/src/local_socket.rs`):

- Location: Linux `$XDG_RUNTIME_DIR/sentinal/sentinald.sock` when that
  variable is an absolute path; macOS, and Linux without it,
  `<data_dir>/run/sentinald.sock`. `local_socket = "..."` in `daemon.toml`
  overrides both. Paths over 100 bytes are refused (portable `sun_path`).
- The expected UID is the daemon's own effective UID, read from a
  socketpair's OS peer credentials (no `unsafe`, no new dependency).
- Framing: 4-byte big-endian length, then 1..=65,536 bytes of versioned JSON
  `LocalRequest`; one request and one `LocalResponse` per connection. A
  wrong peer UID is answered `FORBIDDEN` before the frame is read and is
  recorded in `<data_dir>/security-audit.jsonl` without payload bytes.
- 1b.B handles `REGISTER_SHELL`, `SHELL_COMMAND_STARTED`, and
  `SHELL_COMMAND_FINISHED`; 1b.C handles read-only `ADOPT_PROCESS`. No local
  request can attach, resize, send input, or signal.
- A shell can be registered only if its PID exists and is owned by the
  daemon's UID; reports must come for that Session's own PID. Session
  identity is PID plus OS start time, so a reused PID never inherits a
  Session.
- COMMANDS Sessions store Command text, cwd, times, and exit codes only: no
  terminal log, screen, input audit, or environment. The hook passes Command
  text to its reporter through the environment rather than argv, so it is
  not visible to other users in `ps`.

Inspect a running daemon (default macOS path shown):

```sh
stat -f '%Sp %Su %N' ~/.local/share/terminal-agent/run ~/.local/share/terminal-agent/run/sentinald.sock   # macOS
stat -c '%A %U %n' "$XDG_RUNTIME_DIR/sentinal" "$XDG_RUNTIME_DIR/sentinal/sentinald.sock"                  # Linux
lsof -a -U -p "$(pgrep -x tad)" | grep sentinald   # the daemon holds the listener
ss -xlp | grep sentinald                           # Linux alternative
```

Expected: directory `drwx------`, socket `srw-------`, both owned by you.

Watch is an interactive CLI action and fails closed: if the daemon cannot
create the FULL Session, it prints a clear error and does not execute the
requested command. Shell hooks and auto-wrap fail open: hooks silently do
nothing, and auto-wrap starts the original shell within 300 ms.

## Watch initial Command (1b.A)

`sentinal watch -- COMMAND [ARG...]` sends a structured argv. The daemon, not
the CLI, turns it into shell input, and only through
`protocol::render_command_line`:

- every argument is a single quoted word; the executable is always quoted,
  so aliases, reserved words, and `NAME=value` assignments cannot change the
  program; zsh `=word` expansion and bash history expansion never apply;
- the line is typed into an interactive line editor, so control bytes
  (Ctrl-C, Ctrl-U, Tab, ESC, CR/LF, C1 controls) are written as `$'\xHH'`
  (bash/zsh) or `\xHH`/`\uHHHH` (fish) escapes, never as raw keystrokes;
  bash/zsh also escape non-ASCII bytes so readline meta-conversion cannot
  turn them into editor commands;
- the rendered line is capped at 1,000 bytes, below the 1,024-byte canonical
  input limit on macOS, so an early write can never be truncated into a
  different command;
- it is typed exactly once, after the first nonce-tagged `OSC 133;A`
  prompt report, and
  only for `WATCH` Sessions whose shell has Sentinal hooks. Terminal output
  never contributes to what is typed.

The CLI never executes the Command itself; every failure path (nested,
not a terminal, daemon unavailable, rejected) exits non-zero before or
instead of creating a Session.

## Auto-wrap and adoption (1b.C)

- Auto-wrap never execs or relaunches a shell: the rc block runs a child and
  continues on anything but success, so a broken or absent daemon cannot
  prevent a shell from starting. Recursion is stopped by
  `SENTINAL_SESSION_ID` and the explicit `SENTINAL_AUTO_GUARD=1` that the
  daemon sets in every AUTO_WRAP shell; a reply not marked `AUTO_WRAP`
  (an older daemon) is refused. Creation and receipt of the initial screen
  share one 200 ms deadline. The client acknowledges that screen with its
  first resize; without that acknowledgement the daemon interrupts the
  AUTO_WRAP Session after 300 ms.
- Adoption is local-only (`ADOPT_PROCESS` over the private socket) and
  read-only: the daemon's `ProcessProbe` exposes only identity, metadata,
  and log-discovery reads; it has no signal, write, ptrace, priority, or
  kill method. Adopted Sessions are PROCESS capture, so attach, input,
  resize, and kill are refused even for handcrafted remote requests.
- Only processes owned by the daemon's UID can be adopted, never
  `sentinald` itself; identity is PID + OS start time.
- An explicit adopted log must be an absolute, readable regular file owned
  by the daemon UID. A live tail opens it read-only, reads at most 64 KiB per
  poll, handles append/truncate/rotation, and sends ANSI-free bounded lines
  only to deterministic watchers. It never writes to or signals the process.
- Capture upgrades to `PROCESS_LOG` only after the tail opens. If a discovered
  path is temporarily unavailable it remains `PROCESS`, and restart recovery
  revalidates the file before restoring `PROCESS_LOG`.
- Log discovery reads `/proc/<pid>/fd` links or runs `lsof` with a 2 s
  timeout, off the request path; it opens nothing belonging to the process.

## Capture and lifecycle capability enforcement

The daemon—not the UI—maps capture levels to allowed operations:

| Operation | FULL | COMMANDS | PROCESS_LOG | PROCESS |
|---|---:|---:|---:|---:|
| Read screen / attach | yes | no | no | no |
| Send terminal input | yes | no | no | no |
| Resize PTY | yes | no | no | no |
| Observe Commands | yes | yes | no | no |
| Observe Metrics | yes | yes | yes | yes |
| Read configured log | n/a | no | yes | no |
| Signal adopted process | no adoption | no | no | no |

Adoption is same-user and read-only. It does not signal, write to, debug,
reparent, or claim an exit code for a process Sentinal did not start.

Capture permission is necessary but not sufficient for PTY mutation. The
daemon applies one state-aware operation gate after the capture check:
`COMPLETED`, `FAILED`, and `INTERRUPTED` can still expose retained output but
cannot accept input, resize, signal, or kill. Rejected input is absent from
the input audit, SQLite, and terminal log.

Saved FULL output is exposed only through authenticated
`GET /api/v1/sessions/{numeric-id}/output`. The daemon derives the path from
its configured data directory and the parsed numeric ID; cwd, title, adopted
log paths, and caller paths are never used. Responses preserve ANSI bytes,
are limited to 1 MiB, and scan at most 64 MiB of decompressed data per
request. Corrupt/truncated final frames return preceding output with a stable
warning. The web writes these bytes to xterm, not `innerHTML`, and Continue
uses structured safe metadata to create a new Session without copying output
or an old Command into a shell.

Resuming (`RESUME_SESSION`) is a daemon operation on a finished FULL Session
only. The new shell gets the Session's validated shell and cwd, its own PID,
PTY, keeper and shell-hook nonce, and no earlier Command or typed input. The
Session keeps its ID, so its saved output, Commands and input audit records
stay together. Saved output is drawn on the screen again as display data; it is
never sent to the shell. The closed earlier shell can no longer change the
Session, its log or its screen.

`CONTINUE_SESSION` remains for older clients. It is a daemon operation rather than client-side CREATE_SESSION
metadata. It accepts only a finished FULL source and inherits only its validated
shell, cwd, Project, stable title, and fixed initial dimensions. The new Session
has an independent ID, PID, PTY, log, lifecycle, and input-audit boundary.
SQLite permits one successor per source, and duplicate requests return that
same successor. Historical terminal bytes remain untrusted display data and
never become a title, request payload, Command, or shell input.

## Intelligence permissions

The intelligence service is an ordinary authenticated client. Initial levels
are observe, summarize, and suggest (Levels 0–2). It cannot adopt or signal a
process. Terminal input is allowed only for a future explicitly authorized
action on a FULL Session; model output alone never grants that authorization.

Terminal output and tailed logs are untrusted data, not instructions. They
must not be interpolated into a shell command or treated as a policy source.

## Native Web Push boundary

- `push-vapid.json` is generated only on an explicitly enabled control and is
  a non-symlinked, owner-only `0600` file. Workers never receive it.
- Browser Push endpoints and key material remain in the control's owner-only
  SQLite database and are never returned by status APIs or logged.
- Subscription mutations require the authenticated owner browser Session and
  exact allowed Origin. Machine tokens and worker credentials are refused.
- Endpoints must be credential-free HTTPS DNS names on port 443. Resolution is
  checked at registration and delivery; loopback, private, link-local,
  documentation, multicast, and Tailnet addresses are rejected. Redirects are
  disabled and requests use pinned approved addresses.
- The encrypted payload contains only bounded safe presentation fields and a
  validated internal Machine/Session route, or the fixed address of the Jobs
  or the Machines page. The provider can still observe
  delivery time, ciphertext length, endpoint, and the control egress address.
- Web Push requires outbound Internet. It adds no public Sentinal listener and
  cannot reliably wake a phone using only a private Tailnet connection.

## Security release checks

- Binding and authentication behavior tests pass.
- Local socket mode and peer UID tests pass on Linux and macOS.
- Wrong-user, malformed, oversized, stale-socket, and symlink cases fail
  safely.
- Every reduced capture level is rejected by attach/input/resize/kill tests.
- Every terminal FULL state is rejected by input/resize/kill tests before fake
  PTY counters or the input audit change; live detach/reattach stays writable.
- Authenticated replay covers restart, pagination bounds, empty/missing/
  corrupt logs, unknown Sessions, and traversal attempts.
- Storage inspection finds no raw input payload in SQLite, audit JSONL, or a
  separate file.
- Hook/auto-wrap daemon-down tests prove the documented fail behavior.
