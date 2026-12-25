# Setup and two-Machine acceptance

Workers run `sentinald`. Since Milestone 4.0 one owner-selected control
Machine also keeps a registry of enrolled workers: each worker is connected
explicitly with `sentinal connect` and a one-time code, and gets a permanent
Machine ID, an editable display name, and its own revocable credential. This
is not a cloud service. Milestone 4.A aggregation routes each browser action
through the control daemon to the worker that owns the selected Session; the
browser authenticates only to the control origin.

## Prerequisites and Tailnet policy

Both Machines need:

- an active Tailscale connection in the same Tailnet;
- a Tailscale IPv4 address in `100.64.0.0/10`;
- a Tailnet ACL and host firewall that permit the control Machine to reach
  worker TCP port `7420`, and test devices to reach control TCP port `5173`;
- Rust stable and cached Cargo dependencies to build the worker from source;
- Node.js and `pnpm` on the control Machine to run the development UI.

Check each address with `tailscale ip -4` and connectivity with
`tailscale ping <worker-name-or-IP>`. Do not open the daemon or Vite ports to
an ordinary LAN or the public internet. Sentinal rejects wildcard, non-
Tailscale, and malformed addresses; it never silently falls back to one.

## Install a worker

From a checked-out source tree on the worker:

```console
$ just install-worker --bind 100.x.y.z
```

With no `--bind`, the installer asks Tailscale for this Machine's address.
It builds offline with Cargo's cached dependencies, installs `sentinal` and
`sentinald` under `~/.local/bin`, copies the approved shell-hook assets, writes
`~/.config/terminal-agent/daemon.toml` only when absent, and enables the
native user service. Add `~/.local/bin` to `PATH` if necessary.

Preview without building, writing, or invoking a service manager:

```console
$ just install-worker --bind 100.x.y.z --dry-run
```

For a prebuilt release directory containing `bin/sentinal`,
`bin/sentinald`, and `shell/`, run:

```console
$ scripts/install-worker.sh install --release-dir /absolute/release --bind 100.x.y.z
```

`--prefix /absolute/path` relocates program and rendered service files;
`--no-service` installs without touching launchd or systemd. Source binaries
must be regular executable files owned by the current user and not writable
by a group or others.

Default installed paths:

| Item | macOS and Linux |
|---|---|
| CLI and daemon | `~/.local/bin/sentinal`, `~/.local/bin/sentinald` |
| Config/token/password hash | `~/.config/terminal-agent/` |
| SQLite/logs/audit/runtime | `~/.local/share/terminal-agent/` |
| Shell-hook package assets | `~/.local/share/sentinal/shell/` |
| Production PWA assets | `~/.local/share/sentinal/web/` |
| macOS service | `~/Library/LaunchAgents/dev.sentinal.sentinald.plist` |
| Linux service | `~/.config/systemd/user/sentinald.service` |

### `sentinal` in every terminal

With the default prefix, the installer adds `~/.local/bin` to `PATH` in a
marked block (`# >>> sentinal path >>>`) in `~/.zshrc`, `~/.bashrc` (macOS:
`~/.bash_profile`), `~/.profile` when it exists, and
`~/.config/fish/conf.d/sentinal.fish`. Each new terminal finds `sentinal`;
the one you installed from needs `export PATH="$HOME/.local/bin:$PATH"` or a
restart. Uninstall removes the block. `SENTINAL_NO_MODIFY_PATH=1` skips it.

### macOS: Desktop and Documents permission prompts

macOS asks before any program reads `~/Desktop`, `~/Documents`, or
`~/Downloads`. A Session that starts in one of them, for example from your
phone, waits on that dialog until someone clicks Allow at the Mac.

Release binaries are ad-hoc signed, and macOS remembers an ad-hoc program by
its hash, so every update looked like a new app and asked again. On macOS the
installer now signs `sentinal` and `sentinald` with a local identity,
"Sentinal Local Code Signing". It creates that identity in the login keychain
on the first install, with no prompt. Signed this way, macOS remembers a
grant across updates. If the keychain is locked, for example during an
install over SSH, the programs stay ad-hoc signed, and the next install at the
Mac signs them. `SENTINAL_NO_MACOS_SIGNING=1` turns signing off.

To stop the prompts for good, grant access once, at the Mac:

1. Open System Settings → Privacy & Security → Full Disk Access.
2. Click **+**, press ⌘⇧G, and enter `~/.local/bin/sentinald`.
3. Turn it on, then restart the daemon: `sentinal restart`.

Check the signature with `codesign -dr - ~/.local/bin/sentinald`. It should
name `dev.sentinal.sentinald` and a certificate leaf.

## Private Tailnet package delivery

Milestone 1c.1 supports one owner-selected control Machine serving verified
worker releases. The package role is a second, loopback-only HTTP listener in
the existing `sentinald`; it is not another agent or a public cloud service.
Tailscale Serve terminates Tailnet HTTPS and proxies to the listener. Never
enable Funnel for this service.

The control Machine needs `cargo`, `tar`, `gzip`, a SHA-256 tool
(`sha256sum` or `shasum`), Tailscale with MagicDNS/HTTPS enabled, and a
Tailnet Grant allowing only the intended owner/worker identities to reach
control TCP port 443. Build each target on a toolchain that actually supports
it; missing cross-target toolchains fail rather than producing a false build:

```console
control$ just package-worker 0.0.1 aarch64-apple-darwin dist
control$ just package-worker 0.0.1 x86_64-unknown-linux-musl dist-linux
```

Supported targets are `x86_64-unknown-linux-musl`,
`aarch64-unknown-linux-musl`, and `aarch64-apple-darwin`. Intel Macs are not
supported. Publish every artifact for one version together:

```console
control$ scripts/publish-worker-release.sh publish \
  --version 0.0.1 \
  --package-dir "$HOME/.local/share/terminal-agent/packages" \
  --artifact "$PWD/dist/sentinal-worker-0.0.1-aarch64-apple-darwin.tar.gz" \
  --artifact "$PWD/dist-linux/sentinal-worker-0.0.1-x86_64-unknown-linux-musl.tar.gz"
```

The publisher validates target, size, and SHA-256; installs immutable files
first; and atomically moves `stable` last. Reusing a version with different
bytes is refused. An interruption cannot partially advance stable.

After each publish the publisher keeps the newest 5 releases plus the one
`stable` points at. It deletes older manifests, signatures, and artifacts,
so rollback reaches the last 5 releases. Set `SENTINAL_PACKAGE_KEEP` to change
the number, or run `publish-worker-release.sh prune --package-dir DIR` alone.

Workers follow the control's channel. The control publishes what its release
policy follows (`sentinal release policy … --channel beta` includes
pre-releases) to the one worker channel, so every worker gets what the control
runs.

Enable the package role in the control Machine's existing
`~/.config/terminal-agent/daemon.toml` using real absolute values:

```toml
[packages]
enabled = true
listen = "127.0.0.1:7422"
directory = "/Users/OWNER/.local/share/terminal-agent/packages"
public_base_url = "https://sentinal-control.TAILNET.ts.net"
max_artifact_bytes = 268435456
web_root = "/Users/OWNER/.local/share/sentinal/web"
```

The daemon rejects plain HTTP, URL paths/ports/credentials, non-`.ts.net`
names, and a package listener that is not loopback. Restart `sentinald`, then:

```console
control$ tailscale serve --bg --https=443 http://127.0.0.1:7422
control$ tailscale serve status
```

Use the reviewable installation form first:

```console
worker$ curl --proto '=https' --tlsv1.2 --fail --silent --show-error \
  --output install-sentinal.sh \
  https://sentinal-control.TAILNET.ts.net/install.sh
worker$ less install-sentinal.sh
worker$ sh install-sentinal.sh
```

The convenience form is:

```console
worker$ curl -fsSL https://sentinal-control.TAILNET.ts.net/install.sh | sh
```

The bootstrap selects an exact OS/architecture, disables redirects, checks
the declared compressed length and SHA-256, refuses unsafe archive entries,
and only then calls the offline installer. It starts the user service and
ends with:

```text
Sentinal worker installed and running
State: UNPAIRED
Next: create a code in the control under Settings → Machines → Add Machine, then run:
  sentinal connect https://sentinal-control.TAILNET.ts.net
```

Installation never pairs: no code or credential is in the script, the
package, the service file, or the update path. Enroll the worker explicitly
(see Enroll a worker). Inspect and update without pairing:

```console
worker$ sentinal doctor
worker$ sentinal update --check
worker$ sentinal update
```

A worker that cannot reach its control: `sentinal doctor` says whether
`sentinald` answers, listens on its Tailscale address, reaches the control,
and whether it has been exiting and why. `sentinald` waits for its Tailscale
address after login, wake, or a network change instead of exiting, so
connecting Tailscale is enough; `sentinal restart` restarts it by hand.

An accidental downgrade is refused. For an explicit rollback, the control
owner moves stable to an existing immutable release, then the worker confirms
that exact version:

```console
control$ just rollback-worker 0.0.1 \
  "$HOME/.local/share/terminal-agent/packages"
worker$ sentinal update --rollback 0.0.1
```

Reinstall/update preserves configuration, credentials, SQLite, Session logs,
audits, adapters, and recipes. A service-start failure restores the previous
program bundle. Live terminals held by a keeper (every terminal started on
2.12.0 or later) keep running through the restart.

Package manifests/scripts are capped at 64 KiB, artifacts at 256 MiB, and
eight artifact streams may run concurrently. Ranges and arbitrary paths are
refused. `<data_dir>/packages/package-audit.jsonl` contains only timestamp,
route, release/target, status, and byte count—never headers, queries,
credentials, or terminal data.

### Release signing (owner, once per release)

Every release is signed by the owner, outside CI, with an SSH key whose public
half is pinned in `packaging/release-keys/allowed_signers`. That file is
compiled into `sentinald` and embedded in every `install.sh`. With no key
pinned, every install, publish, and update fails closed.

**One-time key setup:**

```console
owner$ ssh-keygen -t ed25519-sk -C sentinal-release-primary -f ~/.ssh/sentinal-release   # hardware key
owner$ ssh-keygen -t ed25519    -C sentinal-release-backup  -f /secure/offline/sentinal-release-backup
```

- If you have no hardware key, use `ssh-keygen -t ed25519` with a passphrase
  for the primary key.
- Add one line per key to `packaging/release-keys/allowed_signers`:
  `sentinal-release namespaces="sentinal-release" <type> <base64 key> <comment>`.
- Commit that file. Never commit, upload, or copy a private key to CI or the control.

**For each release, one command (recommended):**

```console
owner$ echo 'key=~/.ssh/sentinal-release' > .release.local   # once; gitignored
owner$ just ship 0.2.2
```

`just ship` (`scripts/ship-release.sh`) does the following:
1. Pushes `main` and tags `v0.2.2`. It refuses uncommitted changes and any
   branch but `main`.
2. Waits for the GitHub build.
3. Downloads the draft into `dist/release-v0.2.2`.
4. Signs `SHA256SUMS` with your key. `sign-release.sh` checks every file
   against it first; your key may ask for its passphrase or a touch.
5. Uploads `SHA256SUMS.sig` and publishes the release as the latest normal
   release.

Every step is skipped when already done, so re-run it after an interruption.
Signing stays on your machine on purpose: a key in GitHub Actions would let
anyone who can change a workflow sign releases.

**The same steps by hand:**
1. `.github/workflows/release.yml` builds every target, attaches GitHub build
   provenance, renders `install.sh` with the pinned keys, and leaves an
   **unsigned draft**.
2. On your own machine:

```console
owner$ gh release download v0.1.18 --dir /tmp/v0.1.18
owner$ scripts/sign-release.sh --dir /tmp/v0.1.18 --key ~/.ssh/sentinal-release
owner$ gh release upload v0.1.18 /tmp/v0.1.18/SHA256SUMS.sig --clobber
```

3. Publish it as the latest normal release (not a pre-release, which
   `latest` URLs and the stable channel skip):
   `gh release edit v0.1.18 --draft=false --prerelease=false --latest`.
   `sign-release.sh` checks every listed file before signing, and refuses a
   key that is not pinned.

### Releases from GitHub (control)

On the control (no git checkout needed; the release tools ship with every
release under `~/.local/share/sentinal/tools`):

```console
control$ sentinal release check            # newest release signed by a pinned key
control$ sentinal release update           # confirm, publish, install, health check
control$ sentinal release rollback 0.1.17  # explicit, signed, audited
control$ sentinal release policy           # notify (default) · auto · off, and channel
```

Behaviour:
- `check` only offers a release whose `SHA256SUMS` verifies against the pinned
  keys. An unsigned or wrongly signed release is reported as "found but not
  signed" and never offered.
- `update` asks for confirmation (`--yes` for automation). It runs the bundled
  receive tool, then requires the restarted daemon to answer
  `/api/v1/health` within 60 s (`--health-timeout`).
- If the health check fails, the control moves the channel back and
  reinstalls the previous signed release automatically, then reports
  "Rolled back".
- Results and the policy are stored owner-only in the data directory
  (`release-watch.json`, `release-policy.json`).
- `just receive-release` (below) remains for recovery from a checkout.

The dashboard shows the same under **Settings → Machines → Control release**:
- the installed release and the newest signed one, with Check now;
- the policy and channel;
- **Update control**, which asks first and states how many live terminals
  the update ends.

The daemon runs the update detached (its own `systemd-run --user` unit on
Linux), so it survives the restart. The page follows it through to
"Updated" or a rollback alert.

With Web Push enabled, the control sends one notice per new signed release
and per update result, which opens Settings → Machines.

Under **Automatic when idle**, the control updates itself inside the
maintenance window (default 03:00–05:00 local) only when no live FULL Session
runs. It never retries a version that rolled back.

From a checkout, the equivalent low-level command is:

```console
control$ just receive-release 0.1.18
```

This downloads every supported target and `SHA256SUMS.sig`, then checks:
- the **owner signature** against the pinned keys;
- each archive's SHA-256 and `BUILD.json`;
- `gh attestation verify` (GitHub CLI 2.49 or newer).

It then publishes the release, with its signed `SHA256SUMS` and signature, to
the Tailnet package channel, moving `stable` last, and updates the control's
own programs.

Workers keep updating from the control with `sentinal update`. Its
`install.sh` verifies the same owner signature with `ssh-keygen` (OpenSSH 8.2
or newer), independently of the control's HTTPS origin, so workers never
contact GitHub.

| Option | Effect |
|---|---|
| `--skip-provenance` | Skips only GitHub provenance (with a warning) |
| `--no-self-update` | Only publishes |

`--hash-only` no longer exists; the owner signature is always required.

For development or an emergency rotation, set `extra_release_keys =
"/abs/path"` under `[packages]` in `daemon.toml`. The file must be owner-only,
not group- or world-writable, contain only key lines, and be at most 8 KiB. Its
keys are added to the compiled-in pin.

**First control (no control exists yet).** Each release ships a signed
`install.sh`:

```console
host$ curl -fsSLO https://github.com/SentinalResearch/ProjectSentinal/releases/latest/download/install.sh
host$ sh install.sh
```

It verifies the owner signature before installing. For the review-first path,
also download `SHA256SUMS` and `SHA256SUMS.sig`, check them with
`ssh-keygen -Y verify -f packaging/release-keys/allowed_signers -I
sentinal-release -n sentinal-release -s SHA256SUMS.sig < SHA256SUMS`, then
compare `install.sh`'s SHA-256 before running it.

## Enroll a worker

### Make one Machine the control

On the Machine you choose as control, after installing:

```console
control$ sentinal setup        # choose 1) Create my Sentinal control
```

It previews and then writes the configuration below, enables linger, adds the
Tailscale Serve routes, and publishes worker packages. The manual equivalent,
for reference or recovery, is to add to its `daemon.toml`:

```toml
bind = "127.0.0.1:7420"                 # published only through Tailscale Serve
behind_tailscale_serve = true           # lockout keys on Tailscale-User-Login
allowed_origins = ["https://sentinal-control.TAILNET.ts.net"]
control_read_model = true               # bounded dashboard projection (default)

[control]
enabled = true
public_url = "https://sentinal-control.TAILNET.ts.net"
```

For rollback or diagnosis, set the top-level `control_read_model = false` and
restart the control. Workers then receive a disabled projection directive,
the projection HTTP resources return `404`, and the PWA uses its bounded
60-second direct-query compatibility path. Existing projection tables are
preserved, so setting it back to `true` resumes synchronization without
deleting worker or control data. This switch never changes which worker owns
terminal bytes or authorizes a live action.

Publish the API next to the package role and check it:

```console
control$ tailscale serve --bg --https=443 --set-path /api http://127.0.0.1:7420/api
control$ tailscale serve status
control$ curl --fail https://sentinal-control.TAILNET.ts.net/api/v1/health
```

The `/` mapping serves the installed production PWA and package resources
from port 7422; `/api` takes precedence and goes to the authenticated daemon
API. This is the supported phone/PWA deployment. Vite remains a development
tool and is not used for production or real-device acceptance.

`allowed_origins` lists exact browser origins. An empty list admits no
browser at all (the CLI and worker links still work). `*`, `null`, paths,
and plain-HTTP origins are refused unless `development = true`, which only
the `just` launchers write.

`[control] display_name` (written by `sentinal setup`) is the name workers see
when they look for controls. `GET /api/v1/discovery` answers, without
authentication, only on the control: the name, control Machine ID, origin,
release, protocol range, and pairing methods. It is limited to 60 answers a
minute control-wide and is `Cache-Control: no-store`.

Tailnet ACL (grants) for the intended devices only:

```json
{"src": ["autogroup:owner"], "dst": ["tag:sentinal-control"], "ip": ["443"]},
{"src": ["tag:sentinal-worker"], "dst": ["tag:sentinal-control"], "ip": ["443"]},
{"src": ["tag:sentinal-control"], "dst": ["tag:sentinal-worker"], "ip": ["7420"]}
```

### Connect a worker

**With approval (recommended):** on the installed worker run `sentinal setup`
and choose *Connect to my existing Sentinal*. It lists the controls it finds on
the Tailnet; pick yours. The worker prints four words, for example
`squid · thistle · otter · arrow`. In the control's dashboard, Settings →
Machines shows *Waiting for approval*, with the same words and the node's
Tailscale identity. Press **Approve** on the row whose words match. The worker
prints `Connected as "…"`. Requests expire after 10 minutes. Ctrl-C on the
worker withdraws its request.

**With a one-time code** (an older control, or no discovery):

1. In the control UI, open Settings → Machines → **Add Machine**. It shows a
   one-time code (10 minutes, one use) and a command without the code.
2. On the already-installed worker:

   ```console
   worker$ sentinal connect https://sentinal-control.TAILNET.ts.net --name "RTX PC"
   Machine ID: 01J9Z3K8V6Q2T7M4X5C0RNB8DA
   Pairing code: [hidden input]
   Connected as RTX PC
   ```

   For automation, pipe the code instead: `sentinal connect URL --code-stdin`.
   A code in argv, a URL, or the environment is always refused.
3. The dialog switches to Connected and the Machine appears in the list.

Manage it afterwards:

```console
worker$ sentinal connection status          # exit 0 connected, 1 not, 3 unreachable, 4 revoked
worker$ sentinal disconnect                 # keeps the Machine ID
worker$ sentinal identity reset             # only for a corrupt or unwanted ID
```

Rename and Revoke live in Settings → Machines and act on the Machine ID;
display names may repeat. Revoking one Machine never affects another, the
owner's browser Session, or the revoked Machine's local Sessions. A revoked
or disconnected worker reconnects with a new code and keeps its ID and name.

A revoked Machine can then be deleted: Settings → Machines → Delete. It leaves
the list, and its health history on the control goes with it. Nothing on the
Machine itself is deleted. If it is paired again later, it is listed as new.

The Machine ID is created once, at the daemon's first start, in
`~/.config/terminal-agent/machine-id.json` (mode 0600). Reinstall and update
never replace it. If it is corrupt, the daemon keeps serving local Sessions,
refuses Machine links, and `sentinal identity reset` replaces it explicitly.

**Upgrading an existing install:** `daemon.toml` is preserved, so browsers
are refused until you add `allowed_origins` (for the `just control` proxy in
development: `development = true` and `allowed_origins =
["http://CONTROL_IP:5173"]`).

## Configure real notifications

Notification configuration is Machine-local and independent from package,
owner-login, and Machine-link credentials. On every control or worker Machine
that should deliver notifications, create the default file without putting a
token in argv or shell history:

```console
$ umask 077
$ mkdir -p ~/.config/terminal-agent
$ $EDITOR ~/.config/terminal-agent/notify.toml
$ chmod 600 ~/.config/terminal-agent/notify.toml
```

Use this shape, entering the real values only in the editor:

```toml
server = "https://ntfy.example"
topic = "PRIVATE_TOPIC"
token = "OPTIONAL_PRIVATE_TOKEN"
```

The file and its parent must belong to the current user; the file must be a
regular non-symlink with mode `0600`. Production requires HTTPS. A missing
file reports `unavailable`; an unsafe or invalid file reports `invalid` with a
redacted field-level diagnostic. `sentinald` reloads a valid change without
requiring a restart and keeps the last known-good configuration if a later
edit is invalid.

Settings → Notifications shows each Machine's configuration state, server
origin, topic, whether a token is configured, and bounded delivery history.
It never returns the token. Delivery states distinguish `queued`, `retrying`,
`delivered`, `permanently failed`, `deduplicated`, `rule disabled`, and
`not configured`. Previews are explicitly labelled; ntfy and the phone OS
control final lock-screen layout and colors.

Test the real pipeline with a normal watched Command rather than a fabricated
UI Event:

```console
$ sentinal watch -t "Notification success" -- sh -c 'exit 0'
$ sentinal watch -t "Notification failure" -- sh -c 'exit 7'
$ sentinal watch -t "Waiting check" -- sh -c 'printf "Continue? [y/N] "; read answer'
```

For repeatable production acceptance from a source checkout, the equivalent
dependency-free examples are:

```console
$ bash scripts/run-notification-demo.sh success
$ bash scripts/run-notification-demo.sh failure
$ bash scripts/run-notification-demo.sh waiting
$ bash scripts/run-notification-demo.sh training
```

They create ordinary FULL Sessions and feed the normal Command/watcher/Event
pipeline; they do not call notification APIs or insert Events directly. The
launcher stages the selected program in an owner-only temporary runtime
directory before starting Watch. This keeps a launchd-owned macOS worker out
of privacy-protected source checkouts such as `~/Desktop`, which it cannot read
merely because Terminal.app can. The watched shell starts in `$HOME`; only the
demo executable and training checkpoint use the private runtime directory.
Checkpoint and progress rules are off by default and must be enabled for that
Session when those categories are under test.

Detach with `Ctrl+J` after starting the waiting test. A finished Command notifies
for a `sentinal watch` job, and in any other Session (a dashboard shell, a
hooked terminal, or an auto-wrapped shell) only when it ran at least 60 s,
so short commands such as `ls` never notify. The stored structured
Event drives delivery; notification text never copies the terminal line or
Command. Retriable timeout/connection/`429`/`5xx` results use four total
attempts with bounded backoff and survive daemon restart in SQLite. Permanent
`4xx` responses stop. Delivery work is bounded to four concurrent requests.

Back up `notify.toml` only through a credential-safe secret backup. To disable
notifications without exposing it, move or delete that exact file and verify
Settings reports unavailable. Never paste it into logs or bug reports.

## Production PWA install, update, and recovery

The worker release includes `web/dist`, and the installer atomically installs
it under `~/.local/share/sentinal/web`. Configure `[packages].web_root` to that
absolute directory and open the `.ts.net` HTTPS origin on the phone. Use the
browser's Add to Home Screen/Install action; login uses a Secure HttpOnly
cookie, not browser storage or a WebSocket query token.

The service worker caches only the public shell. Navigation is network-first,
and an available update shows an explicit Refresh action. Package rollback
restores the previous complete shell. If a phone retained a broken shell,
remove the installed PWA/site data and reopen the HTTPS origin; no Session
output or authentication data is meant to exist in Cache Storage.

## First start and authentication

The daemon creates an owner-only Machine token on first start. There is no
default password. On the control, `sentinal setup` asks for the owner
password at a hidden prompt (twice) and sets it with that token. You never
see or copy the token; re-running setup asks again until a password exists.

Why a token at all: until a password exists, the setup page is reachable by
anyone on your Tailnet. Requiring the token, which only a shell on the control
can read, means only you can claim the dashboard.

Manual fallback (the dashboard's setup page asks for the Machine token):
read it only in a private terminal on the control:

```console
$ cat ~/.config/terminal-agent/token
```

Do not print or copy the token or password hash into logs, screenshots, bug
reports, or shared shell history. The password plaintext is never stored;
`auth.json` contains an Argon2id hash. `browser-sessions.json` beside it
keeps sign-ins across restarts, as hashes only; backups leave it out, and
deleting it signs every browser, app and terminal out.

An installed `sentinal` with no explicit `--url` reads the bind from
`~/.config/terminal-agent/daemon.toml`, so local worker commands reach the
Tailscale-bound daemon. `--url` and `SENTINAL_URL` remain explicit overrides.

## Development launch roles

For a combined same-Machine development setup:

```console
$ just network
```

For a two-Machine test, run only the daemon on the worker:

```console
worker$ just agent
```

This source-tree role uses a temporary daemon config. In another worker
terminal, point the CLI at the printed daemon URL explicitly:

```console
worker$ SENTINAL_URL=ws://100.x.y.z:7420/api/v1/ws \
  sentinal watch -t "Handoff test" -- python3 -u scripts/examples/long_job.py
```

On the control Machine, select exactly that worker:

```console
control$ just control WORKER_IP=100.x.y.z
```

`just control WORKER_IP=...` starts no local daemon and always forces
`VITE_DATA=api`, even if the caller exported `VITE_DATA=mock`. It prints the
control URL and selected worker. None of these commands falls back to
fixtures or localhost. Use `--dry-run` to inspect each role.

For the normal persistent multi-Machine control, configure the installed
daemon with `[control]` as above and run:

```console
control$ just control
```

With no `WORKER_IP`, the launcher requires an installed config with the
control role enabled, reads its loopback or Tailscale bind, and starts only
the real-data Vite dashboard. This avoids running a second daemon against the
same Session store and private Unix socket. For compatibility, an explicit
`WORKER_IP` equal to the current Machine also resolves to that installed
control instead of trying its loopback-only daemon through the Tailscale IP.

## Service operations

Linux user service:

```console
$ loginctl show-user "$USER" -p Linger
$ sudo loginctl enable-linger "$USER" # once, when the result was Linger=no
$ systemctl --user status sentinald.service
$ journalctl --user -u sentinald.service --since today
$ systemctl --user restart sentinald.service
```

The systemd user manager must remain active after logout for a worker to be
persistent. On distributions where `loginctl show-user "$USER" -p Linger`
reports `Linger=no`, enable lingering once with the command above. Otherwise
closing the last login can stop `sentinald` and interrupt every live FULL
Session even though the service itself is enabled.

macOS user agent:

```console
$ launchctl print "gui/$(id -u)/dev.sentinal.sentinald"
$ tail -F ~/.local/share/terminal-agent/sentinald.stderr.log
$ launchctl kickstart -k "gui/$(id -u)/dev.sentinal.sentinald"
```

The installer renders service files with actual installed paths. It never
embeds the Machine token or password hash. The files under `packaging/` are
reference templates, not substitutes for installer rendering.

## Upgrade

Re-run the install command from the new checkout or release directory.
Binaries are atomically replaced where the platform permits. Existing
`daemon.toml`, token, password hash, SQLite database, Session logs, adapters,
and recipes are preserved.

```console
$ just install-worker --bind 100.x.y.z
```

The user service restarts. Terminals held by a keeper keep running and are
picked up again when `sentinald` starts; one without a keeper (started before
2.12.0, or with `SENTINAL_KEEPERS=0`) is interrupted, and its saved output
remains available.

For a worker installed from the Tailnet package service, prefer `sentinal
update --check` and `sentinal update`; both reuse the stored verified control
origin. Re-running the original curl command is also an update.

## Storage limits

Saved terminal output and audit files are bounded. Defaults need no config:

```toml
# daemon.toml (optional)
[storage]
session_log_max_bytes = 4294967296   # all saved Session logs together (4 GiB)
session_log_max_age_days = 90        # finished Sessions' logs older than this go
history_max_age_days = 90            # stored history older than this goes
```

- One Session's saved log stops at 1 GiB with a marker; the live terminal is
  unaffected.
- Finished Sessions' logs are deleted oldest first, when the daemon starts and
  then daily. A running Session's log is never deleted.
- Past `history_max_age_days`, a finished Session keeps its name and state
  but loses its Events and Commands (they leave search and History), and
  minute metrics and the control's old notification records go too. A
  running Session keeps everything; a notification still waiting to be
  sent is kept. Checked at start and then daily.
- Each audit file (`*.jsonl`) rotates at 16 MiB, keeping three older copies.
- `sentinal doctor` prints current use on its `Storage:` line.

To free space now, lower a limit and restart the daemon. Zero is rejected.

## Autocomplete ranking

Completion (`COMPLETE`, Milestone 5.A) ranks each distinct Command line that
starts with what you typed. The formula is in `crates/protocol/src/complete.rs`;
its weights can be tuned, and the defaults need no config:

```toml
# daemon.toml (optional)
[complete]
frecency_weight = 1.0   # × successful runs × 0.5 ^ (days since last run / half_life_days)
half_life_days = 7.0
project_bonus = 10.0    # × share of runs inside the current project
cwd_bonus = 5.0         # × share of runs in the current directory
success_bonus = 2.0     # × share of runs that succeeded
failure_penalty = 10.0  # × share that failed (only when failures are included)
recipe = 1.0            # flat score of a matching Recipe
```

Commands that never succeeded are not offered unless asked for. Negative
weights, a zero half-life, and unknown keys are rejected.

### Projects

A Session belongs to a project when its directory is inside the project's
root. The longest root wins, so projects can nest, and symlinks are resolved.
Completion ranks the current project's Commands first. List projects in
`~/.config/terminal-agent/projects.toml` and restart the daemon:

```toml
[[project]]
name = "ML Vision"
root = "~/work/ml/vision"

[[project]]
name = "Work"
root = "/srv/work"
```

The project ID is the name in lower case with dashes (`ml-vision`). Entries
with an empty name, a relative root, or a repeated name are skipped with a
warning in the daemon log.

## Backup and inspection

Stop or quiesce the daemon before a filesystem-level backup, then copy both
`~/.config/terminal-agent/` and `~/.local/share/terminal-agent/` while
preserving permissions. The first contains credentials; the second contains
the database and potentially sensitive terminal output.

Useful metadata-only checks:

```console
$ curl --fail http://100.x.y.z:7420/api/v1/health
$ sqlite3 ~/.local/share/terminal-agent/terminal-agent.sqlite3 '.tables'
$ find ~/.local/share/terminal-agent/sessions -type f -name '*.log.zst' -print
$ jq -c '{timestamp,client,session_id,byte_count}' \
    ~/.local/share/terminal-agent/audit.jsonl
```

The remote-input audit is metadata only: time, client, Session ID, and byte
count, never the input bytes. Do not dump the SQLite rows or compressed
Session output in routine diagnostics. Use the bounded authenticated replay
API from `docs/CLI.md` when output inspection is required.

Inspect the local ingress without revealing request payloads:

```console
mac$ stat -f '%Sp %Su %N' ~/.local/share/terminal-agent/run \
  ~/.local/share/terminal-agent/run/sentinald.sock
linux$ stat -c '%A %U %n' "$XDG_RUNTIME_DIR/sentinal" \
  "$XDG_RUNTIME_DIR/sentinal/sentinald.sock"
```

## Uninstall

Programs and the user service are removed while config, credentials, SQLite,
logs, adapters, and recipes remain:

```console
$ just uninstall-worker
```

Preview with `just uninstall-worker --dry-run`. Data deletion is a separate,
exact-path confirmation:

```console
$ just uninstall-worker \
  --data-dir "$HOME/.local/share/terminal-agent" \
  --delete-data "$HOME/.local/share/terminal-agent"
```

The installer displays the exact preserved or deleted paths. It never removes
config when deleting data.

## Two-host acceptance checklist

Record both OS versions, both Tailscale IPv4 addresses, the commit, and every
command in `docs/progress/milestone-1c.md`.

1. On the worker, install/start `sentinald`; verify its public health route
   from the control Machine.
2. On the control Machine, run `just control WORKER_IP=<worker-IP>`, set the
   owner password with the private bootstrap token, and confirm no `MOCK`
   badge or fixture Sessions appear.
3. On the worker, start
   `sentinal watch -t "Handoff test" -- python3 -u scripts/examples/long_job.py`.
4. Detach with `Ctrl+J` (or the legacy `Ctrl-\`, then `d`), or close that
   terminal. Confirm the process and Session remain live in the browser.
5. Attach in the browser, send safe input to the shell after the job, detach
   the pane, and reattach with `sentinal attach <ID>` on the worker.
6. Let one Session exit gracefully (`exit 0`) and confirm it becomes
   `COMPLETED`, read-only, and replayable. Create another and use Kill; confirm
   `INTERRUPTED` without a raw OS `EIO`.
7. Inspect `terminal-agent.sqlite3`, the matching `sessions/<id>.log.zst`, and
   `audit.jsonl`. Confirm Command/Session state and output exist, and the audit
   contains byte counts but none of the test input payload.
8. Restart the service and verify finished output still replays. Record that
   any live FULL Session was interrupted, as expected before Reliability R1.

## Native Web Push setup and recovery

Open the production PWA at the control's Tailnet HTTPS origin. In **Settings →
Notifications**, press **Enable notifications on this device**. That visible
gesture requests permission, registers the browser-managed subscription, and
selects `WEB_PUSH`. On iOS, install Sentinal on the Home Screen first; support
still depends on the installed OS/browser version.

The control creates its VAPID key on the first owner key/subscription action:

```console
$ stat ~/.config/terminal-agent/push-vapid.json   # owner-only 0600
```

Back up that file with the control SQLite database while `sentinald` is
stopped. Losing or rotating it invalidates existing subscriptions, so devices
must subscribe again. Reinstall, upgrade, and normal uninstall preserve both.
Never print the private key, endpoint, browser keys, Machine credentials, or
notification database rows.

`notify.toml` remains intact. Provider selection is exclusive, so `WEB_PUSH`
does not also send the same intent through ntfy. Removing one device affects
only its subscription; logout and owner-password changes retain subscriptions
until explicit removal.

When troubleshooting, distinguish Event/rule decision, worker outbox, control
acceptance, retrying, provider accepted, expired device, and permanent failure.
Provider acceptance does not prove a phone displayed the notification. The
control needs outbound Internet; notification taps also need Tailscale access
to load the private control PWA.

The Notifications page reads secret-free provider state from
`GET /api/v1/push/deliveries`. `CONTROL_ACCEPTED` means a worker intent was
durably accepted by the control; only `DELIVERED` means the selected browser
push provider accepted the encrypted request. Neither state proves that the
phone displayed it. Subscription endpoints and browser keys are never returned
by this resource.

## iPhone notifications

The Sentinal iPhone app gets notifications from Apple (APNs), sent by the
control. This needs an Apple Developer account and an APNs auth key
(**Certificates, Identifiers & Profiles → Keys**, with Apple Push
Notifications enabled). Apple lets you download the `.p8` file once.

1. Copy the key onto the control with a file copy, never by pasting it on a
   command line, and make it owner-only:

   ```console
   control$ cp AuthKey_ABC123DEFG.p8 ~/.config/terminal-agent/push-apns.p8
   control$ chmod 600 ~/.config/terminal-agent/push-apns.p8
   ```

2. Add to the control's `daemon.toml`:

   ```toml
   [control.apns]
   key_id = "ABC123DEFG"                  # the key's 10-character ID
   team_id = "TEAM123456"                 # your 10-character Team ID
   bundle_id = "com.example.Sentinal"     # the app's bundle ID
   environment = "production"             # "sandbox" for builds run from Xcode
   ```

3. Run `sentinal restart`, then allow notifications in the iPhone app. The
   iPhone appears in **Settings → Notifications** beside any browsers.

The key must be a regular file (not a link), owned by you, mode `0600`, or the
control refuses it and the app is told it is not set up. Only the control
holds it; workers never do, and `sentinal backup` leaves it out, so keep your
own copy of the `.p8` file somewhere safe.

iPhone notifications are their own switch: they arrive whether or not Web
Push is selected, and stop when you remove the iPhone from the device list.
Selecting ntfy stops them. A push carries the Machine name, the terminal's
name and what happened, never output, a question's text, a Command or a path.
If Apple says the token is no longer valid (the app was deleted, or a Xcode
build was sent to `production`), the iPhone shows as expired until the app
registers its token again.

## Current boundaries

- Machine enrollment, isolated heartbeats/revocation, concurrent aggregation,
  worker identity proof, and Machine-scoped terminal/data routing are
  implemented. There is no vendor cloud or required central service.
- The production PWA is installed with the worker bundle and served from the
  authenticated Tailnet control origin; Vite is development-only.
- The worker package is `sentinald`, `sentinal`, shell assets, and the PWA
  shell.
  There is no separate watcher-agent process; Milestone 3's deterministic
  watcher is linked into `sentinald`.
- Tailscale supplies private networking and access policy. Sentinal does not
  configure the Tailnet or bypass host firewalls.
- Browser/CLI disconnects do not end a Session, and neither does a daemon
  restart or crash for a terminal held by a keeper (2.12.0 and later).
- Watcher-derived progress, health, errors, structured training summaries,
  and adopted-log tailing are implemented. Real mode shows only data supplied
  by the selected daemon; fixture data requires explicit demo mode.
- Credential-refresh recovery, bounded sensitive storage, login-throttle
  hardening, and the real two-Machine/phone V1 run remain
  release gates in `docs/AUDIT_TRACKER.md`.

## Onboarding boundary

Installation and enrollment stay two deliberate steps:

```text
curl install → UNPAIRED worker
sentinal connect → PAIRED Machine
```

The package carries no pairing code or Machine credential, and nothing in
install, update, or service startup pairs implicitly.

## One Sentinal install per Machine

Each daemon install has a random ID in `instance-id` beside its database, and
reports it with the commit it was built from (`0.2.9 (27357f9)`, or
`…-dirty` for a build with uncommitted changes). An update keeps the ID.

If a different install uses the same Machine credentials while the first is alive,
the control refuses it, changes nothing, and shows a warning on that Machine's page
with the other install's port, version, and build. Stop that install or give it its
own `config_dir`. An install may take over only after the old one has been silent
for 90 s (or three heartbeats, if longer), and its own list then replaces the old one.

To check a Machine's list after any mix-up, a full resend can be requested without a
restart: the control does this by itself when a worker has discarded changes it
never received.
