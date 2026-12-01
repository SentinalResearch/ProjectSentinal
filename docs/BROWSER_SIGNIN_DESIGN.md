# Browser sign-ins that survive a restart (X22 proposal)

Status: **approved 2026-11-24** with the four recommended decisions, and
**built** (`docs/TASKS.md` X22). Source: `docs/TASKS.md` X22 and Q11.

## The problem in one paragraph

You sign in on the phone, add Sentinal to the Home Screen, and the next time
the daemon restarts (an update, a crash, `systemctl --user restart`, a reboot)
every browser and every `sentinal login` is signed out. The sign-in page
promises the opposite: "Signed-in browsers stay signed in until you sign out
or the session expires." Since T5 your terminals survive a restart, so being
signed out is now the only thing a restart visibly breaks. The fix is to keep
sign-ins on disk. A restart should not change who is signed in, and a person
who copies the file should not be able to use it to sign in.

## What the code does today (read 2026-11-24)

- `crates/daemon/src/auth/password.rs` keeps `AuthManager`'s state in memory
  only. The password hash is in `auth.json` (0600, Argon2id, written with
  fsync and rename). Browser sessions are a `Vec<BrowserSession { token,
  expires_at }>` that nothing writes to disk.
- A session is a 256-bit random hex token. It lasts **24 hours from sign-in**,
  with no sliding window, and the cookie's `Max-Age` matches. Every request
  prunes expired sessions and compares the token in constant time.
- Sessions end on logout (one session) and on a password change (all of them;
  you get a new one). The same token is used by browsers, as the
  `__Host-sentinal_owner` cookie, and by `sentinal login`, as the bearer in
  `owner-session`.
- Failed-login counters and lockouts (per client and global) are also in
  memory. A restart clears them.
- **"Sign out everywhere" does not exist.** `docs/CLI.md` (the `login`
  section) and `crates/cli/src/login.rs` (the logout message) both point to
  "sign out everywhere from Settings". Settings has only a sign-out for this
  browser. Today a daemon restart is the only way to end every sign-in at
  once.
- `sentinal backup create` copies the whole config and data directories, so
  anything written beside `auth.json` ends up in backups.

## Proposal

### 1. Keep sessions on disk, hashed

A new file `browser-sessions.json` sits beside `auth.json`: same directory,
mode 0600, written the same way (temporary file, fsync, rename).

```json
{ "version": 2, "password": "…64 hex…",
  "sessions": [
    { "id": "3f9a…(16 hex)", "token_sha256": "…64 hex…",
      "created_at": 1795000000000, "expires_at": 1795086400000 } ] }
```

- **Only the SHA-256 of each token is stored, never the token.** The token is
  256 random bits, so a plain hash is enough (no salt, no Argon2). Someone
  who reads the file or a backup gets nothing they can sign in with.
  Checking a request means hashing the presented token and comparing hashes
  in constant time.
- `id` is a short random label, so a future "signed-in devices" list can name
  one session without exposing its hash. Nothing uses it yet.
- **When it is written:** on sign-in, logout, password change and "sign out
  everywhere". Requests that just use a session never write. Expired entries
  are dropped on every write and on load. The file holds at most 64 sessions;
  past that, the oldest goes.
- **Revoking fails safe** (corrected 2026-12-01; the first build did not).
  A session ends in memory at once. Success means the file was written and
  its directory synced. If it cannot be written it is removed, so a restart
  signs everyone out. If neither works the request returns an error, and the
  same request can be retried; until one succeeds, or any later write does, a
  restart can still bring the session back.
- **Bound to the password.** The file names (by SHA-256) the stored password
  hash it was made under. After a password change the old file matches no
  longer, whether or not the new one was written.
- **On load:** if the file is missing, empty, unreadable or of an unknown
  version, the daemon starts with no sessions (everyone signs in again),
  logs a warning, and starts normally. A bad sessions file never stops
  `sentinald` from starting.
- **Its path** comes from `auth.json`'s path, so `TA_AUTH_FILE` and every
  test harness pick it up without new settings.
- **Lockouts stay in memory.** Resetting the counters on restart is
  unchanged. To restart the daemon you already need this user's account, and
  that account can read `auth.json` anyway.

### 2. Add "Sign out everywhere"

- `POST /api/v1/auth/browser/logout-all` for a cookie and
  `POST /api/v1/auth/logout-all` for a bearer. Both end every browser and
  CLI sign-in, clear this browser's cookie, and return 204. They need a
  valid session, as logout does.
- Settings → Account gets **Sign out everywhere**, behind a `ConfirmDialog`
  that says "Every browser and terminal signed in to this control will need
  the password again."
- `docs/CLI.md` and the `login.rs` message then become true.
- Pairing codes are left alone, unlike after a password change: signing out
  does not mean the password leaked. If it did, change the password, which
  already cancels the codes.

### 3. Backups leave sessions out

`sentinal backup create` skips `browser-sessions.json` (`tar --exclude`,
which GNU and BSD tar both take). Restoring a backup
then always means signing in again, and a session you signed out of after
the backup can never come back. The test for this goes in `backup.rs`.

### 4. Unchanged

- The cookie name, flags (`Secure; HttpOnly; SameSite=Strict`, no
  `Domain`), the 24-hour lifetime, and the token format.
- The protocol (`AuthSession`, `AuthSessionInfo`). The new routes are plain
  HTTP with no new types, and `PROTOCOL_VERSION` stays 1.
- Worker daemons. They hold no browser sessions to keep.
- Uninstall without `--delete-config` keeps the file, as it keeps
  `auth.json`. With `--delete-config` it goes.

## Decisions for the owner

1. **Where sessions live.** *Recommended:* a file beside `auth.json`, as
   above. It uses the same write path as the password hash, a password
   change rewrites both in one place, `AuthManager` stays independent of
   SQLite, and it needs no migration. The alternative is a store table
   (migration 017), which makes the "signed-in devices" list easier later
   but ties sign-in to the database opening.
2. **How long a sign-in lasts.** *Recommended:* keep 24 hours from sign-in.
   X22 only stops restarts from ending sign-ins early. The alternative is a
   longer sliding sign-in for the Home Screen app (for example 30 days,
   extended on use, still 24 hours on desktop). That is a separate security
   decision: it needs a write per use (rate-limited) and its own line in
   `docs/SECURITY.md`. Better as its own follow-up.
3. **Sign out everywhere.** *Recommended:* yes, in this change. Persistence
   removes the accidental "restart signs everyone out" that the docs already
   rely on, so the deliberate version should ship with it.
4. **Backups.** *Recommended:* leave the file out (section 3). The
   alternative keeps it in backups and accepts that restoring one within 24
   hours can bring back a sign-in that was ended after the backup.

## Tests (each fails without the change)

- `auth/password.rs` unit tests with an injected clock:
  - a sign-in made by one `AuthManager` is accepted by a second one loaded
    from the same files;
  - logout, password change and sign out everywhere are each still in effect
    after a reload;
  - expired entries are gone after a reload;
  - a missing, corrupt or unknown-version file loads as no sessions;
  - the file is mode 0600, and no issued token appears anywhere in it;
  - beyond 64 sessions the oldest is dropped.
- A daemon integration test (in the style of `crates/daemon/tests/link.rs`):
  sign in over HTTP, rebuild the app state from the same directory, and the
  same cookie still opens `/api/v1/auth/browser/session`.
- `logout-all` route tests: with a cookie, with a bearer, without a session
  (401).
- `AccountTab` test for the dialog. The e2e sign-in test is unchanged.
- `backup.rs`: the archive has no `browser-sessions.json`.

## Docs to update with it

- `docs/SECURITY.md` ("Browser sessions expire…"): sessions survive restarts
  as SHA-256 hashes in a 0600 file, are left out of backups, and are ended by
  sign out everywhere.
- `docs/SETUP.md` (the `auth.json` line): name the new file.
- `docs/TASKS.md`: tick X22 and Q11, and add the sign-out-everywhere fix to
  the docs list.
- `docs/releases/next.md`: the next release's notes. This missed 2.12.0
  (released 2026-11-25), so the first update after it still signs browsers
  out once: the 2.12.0 daemon wrote no sign-ins file.

## Size

About 200 lines in `auth/password.rs`, 40 in `auth_routes.rs`, 15 in
`backup.rs`, and a dialog in `AccountTab.tsx`, plus the tests. There is no
migration, no protocol change and no new dependency (`sha2` is already in
the workspace; check before adding it).
