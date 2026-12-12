# Sentinal (next)

## Fixed

- **A worker no longer loses its control when Tailscale is slow to
  connect.** `sentinald` listens on the Machine's Tailscale address, which
  exists only once Tailscale is connected. After login, wake from sleep or
  a network change it used to exit at once ("Can't assign requested
  address"), and the service manager restarted it in a loop: the worker
  dropped its link to the control, and `sentinal` commands failed with
  "local socket failed: early eof". Now it waits for the address, answers
  `sentinal` on this Machine meanwhile, and starts listening the moment
  Tailscale connects.
- `sentinald --version` prints its version. It used to try to start a
  second daemon.

## New

- **`sentinal restart`** restarts this Machine's `sentinald` and waits until
  it answers again. Terminals held by a keeper keep running.
- **`sentinal doctor` checks the running daemon**, not only the install:
  whether it answers, listens on its address, reaches the control, and
  whether it has been exiting, with the error and how often. It is also
  `sentinal diagnostics`.
- **The iPhone and Mac apps stay signed in.** An app now signs in as a named
  device. Its sign-in lasts 30 days from its last use, instead of a browser's
  24 hours, so the app asks for the password only when it has gone unused
  for a month. Settings → Account lists each signed-in app and can sign one
  out; *Sign out everywhere* and a new password sign apps out too.
- **Settings → Set up a Machine** walks through adding a computer: what it
  needs, the install command for your own control (ready to copy), connecting
  with `sentinal setup`, checking with `sentinal doctor`, the macOS
  permission step, and updating. On a phone it is in Settings too.

## For developers

- Protocol: `AuthLoginRequest.device_name` (optional), `DeviceSignIn`,
  `DeviceSignIns`, and the `INVALID_DEVICE_NAME` failure code. Routes:
  `GET /api/v1/auth/devices` and `POST /api/v1/auth/devices/{id}/revoke`.
- `daemon::listen` waits for the configured address; `missing_address`
  starts a real `sentinald` on an address no Machine has.
- `cli/tests/local_screen_integration.rs` adds bash Tab completion and
  size-handoff checks against bash without Sentinal (ignored; run by hand).
