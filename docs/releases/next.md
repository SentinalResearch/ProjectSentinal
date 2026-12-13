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
- **The control shows its own CPU and RAM again.** If the control ever
  missed one of its own updates (a crash at the wrong moment, or a reset
  outbox), every later update about itself was refused, and its row on
  Overview and Machines stayed without metrics for good. It now sends itself
  a full copy and carries on.
- **Terminals on an offline Machine no longer show as running.** The control
  can't see them, so they now show as disconnected until the Machine comes
  back, in the web app and the iPhone app. Open pages refresh when a Machine
  goes offline or returns.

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
- **Ended terminals replay at the sizes they were drawn at**
  (`X-Sentinal-Output-Sizes`), once the Machine that ran them is updated.
- **A `[y/N]` answer can't land on the wrong question.** An answer names the
  question it answers; if a newer question has replaced it, the answer is
  refused and nothing is typed. The question can also be read with one
  request, for the iPhone app's notifications.
- **The audit log names the app that typed.** Input and answers sent from a
  signed-in app record its name and sign-in ID, and an answer records the
  question it answered. What was typed is still never recorded.
- **Notifications on the iPhone app, through Apple.** A control with an
  Apple push key (see `docs/SETUP.md`, "iPhone notifications") sends the
  iPhone app the same short notifications a browser gets: the Machine, the
  terminal's name and what happened. Never output, a question's text, a
  Command or a path. They arrive whether or not browser notifications are on;
  remove the iPhone from Settings → Notifications to stop them. The iPhone app
  itself registers in a later app update.
- **Settings → Set up a Machine** walks through adding a computer: what it
  needs, the install command for your own control (ready to copy), connecting
  with `sentinal setup`, checking with `sentinal doctor`, the macOS
  permission step, and updating. On a phone it is in Settings too.

## For developers

- Protocol: `AuthLoginRequest.device_name` (optional), `DeviceSignIn`,
  `DeviceSignIns`, and the `INVALID_DEVICE_NAME` failure code. Routes:
  `GET /api/v1/auth/devices` and `POST /api/v1/auth/devices/{id}/revoke`.
- Protocol: `ANSWER_PROMPT` takes `text` and `submit` for a line question
  (`option` is now optional; send exactly one), `ERROR` carries an optional
  `code` (`RequestErrorCode`: `PROMPT_CHANGED`, `NOT_WAITING`,
  `MENU_CHANGED`, `NOTHING_MARKED`, `NO_SUCH_OPTION`), and `SessionPrompt` /
  `PromptKind` describe the question.
- Routes: `GET /api/v1/sessions/{id}/prompt` on a Machine and
  `GET /api/v1/machines/{machine_id}/sessions/{id}/prompt` through the
  control: the open question (text capped at 2 KiB, control characters
  removed), or 404 `NOT_WAITING`.
- Audit lines gain optional `device` (`id`, `name`) and
  `answered_event_id`. The control passes the device to a worker in
  `X-Sentinal-Device-Id` / `X-Sentinal-Device-Name`, which a worker believes
  only beside the control's link credential.
- Protocol: `PushProvider` (`WEB_PUSH`, `APNS`) on each
  `PushSubscriptionInfo` (absent means a browser) and `ApnsDeviceRequest`.
  Route: `POST /api/v1/push/apns-devices` (owner sign-in; 409 when the
  control has no APNs key). Config: `[control.apns]` with `key_id`,
  `team_id`, `bundle_id` and `environment` (`sandbox` or `production`); the
  key is `push-apns.p8` (0600) in the config directory, and `sentinal backup`
  leaves it out. Store migration 18 adds `push_subscriptions.provider`.
  Workers send notification intents when Web Push is selected or an iPhone
  is registered (unless ntfy is selected).
- Dependencies: reqwest's `http2` feature (adds `h2`, `tokio-util`);
  `jwt-simple` is used through `web-push-native`'s re-export.
- `daemon::listen` waits for the configured address; `missing_address`
  starts a real `sentinald` on an address no Machine has.
- `cli/tests/local_screen_integration.rs` adds bash Tab completion and
  size-handoff checks against bash without Sentinal (ignored; run by hand).
