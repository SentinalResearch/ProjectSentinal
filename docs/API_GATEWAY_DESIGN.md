# API gateway: one address for the APIs on all your Machines

Status: **proposed 2026-12-26, not approved.** Nothing is built. The decisions
the owner must make are at the end. The two kinds of key, and tracking them,
came from the owner. Proposed as Milestone 4.L.

## The idea in one paragraph

Your applications run on different Machines, and many of them have an HTTP
API: a model server on the PC, a small service on the Mac. Today each one has
its own address, port and way to sign in. With the gateway you register an
API once, and every program calls it through the control:

```
https://<control>.<tailnet>.ts.net:9443/vision/v1/predict
                                        └─name┘└─ passed to the app
```

The control checks the caller's key, sends the request to the Machine that
has the app, and passes the answer back as it arrives. You see in one place
which APIs exist, which are up, and who uses them.

It passes requests on. It does not start the applications, change what they
answer, or publish anything to the internet.

## Principles

1. **Closed until opened.** Off by default. Only registered ports can be
   reached, and only with a key: one for that API, or a master key.
2. **An API key is not a sign-in.** It never opens a terminal, and your
   password and Sentinal sign-in never reach an application.
3. **Terminals come first.** A busy API must not make a terminal slow.
4. **Say which part failed:** the key, the control, the Machine or the app.
5. **Never send a request twice.** The gateway does not retry, because it
   cannot know whether the first one did something.
6. **Content is not recorded.** Bodies, queries, paths and keys stay out of
   every log.

## What the code does today (read 2026-12-26, `bdef149`)

| Need | Today |
|---|---|
| Know every Machine and its address | The registry; workers report a Tailscale address with each heartbeat |
| Send a request to a worker | `control/proxy.rs`, for a fixed set of Sentinal's own routes. It proves the worker's identity first |
| Stream an answer | **No.** `forward_get` reads the whole reply into memory, and the client stops after 10 seconds. WebSockets are relayed, but only for terminals |
| Reach another program's port | **No** |
| Keys for programs | Agent tokens: named, shown once, only a SHA-256 stored, revocable. They open the agent API, not other programs |
| End something already open | The relay checks the owner's sign-in every 5 seconds |
| HTTPS | Tailscale Serve on port 443: `/` for the web app, `/api` for the daemon |

## How a request travels

```
caller ──HTTPS──▶ Tailscale Serve :9443 ──▶ control, 127.0.0.1:7423
                                              │ 1 key  2 API  3 limits
                                              ▼
                        worker's daemon, over the Tailnet (port 7420)
                                              │ 4 is this port registered here?
                                              ▼
                                   the app, 127.0.0.1:<port>
```

The app needs no change and keeps listening on its own Machine only. For an
API on the control itself, the middle step is left out.

**The Machine has the last word.** The registration is stored on the Machine
that runs the app, as Jobs are, and its daemon refuses any port that is not in
its own list. The control stores only the name and which Machine it is on. So a
mistake in the control's routing cannot reach another port on a Machine.

### Registering an API

```toml
name    = "vision"      # part of the address: a-z, 0-9 and -, unique on the control
machine = "pc"
port    = 8000          # on 127.0.0.1 of that Machine
path    = "/"           # optional: only what is below this path
health  = "/health"     # optional: asked to see whether it is up
wait    = "5m"          # optional: longest wait for the first byte
```

This is a sketch, not a wire format. Sentinal's own ports are refused. The
Machine's display name is not part of the address, because it can change; so
an API can also move to another Machine without its callers noticing.

### What is passed on

| | |
|---|---|
| Method, path after the name, query, body, status | Unchanged. A path that climbs out with `..`, encoded or not, is refused |
| The gateway key | Removed |
| `Cookie`, `Set-Cookie` | **Removed in both directions**, see Security |
| `Tailscale-*` headers | Removed |
| `X-Forwarded-Host`, `-Proto`, `-Prefix` | Set by the gateway; the caller's are dropped |
| `X-Request-Id` | Set by the gateway, to match a failure on both sides |
| Everything else | Passed on, except headers that belong to one connection |

**Streaming** works from the first step, in both directions: model servers
send an answer piece by piece (server-sent events). Nothing is collected
first. There is a limit on silence, not on total time.

### When it fails

An answer made by the gateway carries `X-Sentinal-Gateway: error` and a JSON
body with a code, so a caller never mistakes it for the app's own:

| Status | Code | Meaning |
|---|---|---|
| 401 | `BAD_KEY` | No key, or a wrong, expired or revoked one |
| 404 | `UNKNOWN_API` | No such API, **or this key may not use it** |
| 413 | `TOO_LARGE` | The body is over the limit |
| 429 | `BUSY` | Too many requests at once |
| 502 | `APP_DOWN` | The Machine answers, but nothing listens on that port |
| 503 | `MACHINE_OFFLINE` | The Machine cannot be reached |
| 504 | `APP_SILENT` | The app sent nothing in time |

If the app fails halfway through an answer, the connection is cut, so the
caller sees an incomplete answer and not a finished one.

## Keys

Every request needs a key. There are two kinds *(asked for by the owner,
2026-12-26)*:

| | Single key | Master key |
|---|---|---|
| Opens | The APIs you choose, usually one | Every API, **also those you add later** |
| For | A program, a script, a coding agent | Your own tools, on devices you trust |
| Looks like | `sak_<id>_<secret>` | `smk_<id>_<secret>` |
| If it leaks | Those APIs are open until you revoke it | All of them are |

A master key is a master key for **calling** only. It cannot register an API,
make or see keys, open a terminal or sign in to Sentinal. You can have more
than one, so that each device has its own and losing one does not mean
changing all. The page marks master keys clearly and suggests an end date.

For both kinds:

- You give it a name, such as `notebook`. That is how you recognise it later.
- **The key itself is shown once**, when you make it. The control stores only
  its SHA-256, as for agent tokens, so nobody can read keys out of the control
  or a backup. If you lose one, replace it: **Replace** makes a new key with
  the same name and APIs, and the old one stops at once, or after a day if you
  choose so.
- It can have an end date, and it can be revoked. Revoking also ends requests
  in progress, within 5 seconds.
- It is sent as `Authorization: Bearer sak_…`, which most client libraries
  already do. With a library made for a model API, you set only the base
  address and the key.
- **If the app has its own key**, send the gateway's as `X-Sentinal-Key`. Then
  `Authorization` goes to the app unchanged.

Agent tokens and API keys stay separate: neither works in place of the other.

### Viewing and tracking keys

The owner sees every key in one list, never the secret:

| Name | Kind | Opens | Made | Last used | Today | Ends |
|---|---|---|---|---|---|---|
| notebook | single | vision | 12 Jan | 2 min ago | 340, 2 failed | never |
| my-mac | **master** | all 6 | 3 Jan | yesterday | 0 | 3 Apr |

Opening one shows:

- requests, failures, data and time, by API and by day;
- which Tailnet device it was last used from, and when a new device uses it
  (from the address Tailscale Serve reports; A1 checks that it does);
- **Not used for 30 days**, so you can clear out old keys;
- what changed: made, replaced, revoked, or given other APIs.

An API's page shows the same from the other side: which keys call it, and how
much. For each request the control counts the API, key ID, device, status,
duration and bytes, by the minute, and deletes the counts with the other old
metrics. What was asked or answered is never kept.

## Security

The gateway gives programs a new way into your Machines. The dangers, and
what stops them:

| Danger | Answer |
|---|---|
| **An app's web page acts as you in Sentinal.** Browsers do not separate cookies by port, so your sign-in cookie would be sent to port 9443 too, and an app could read it | `Cookie` and `Set-Cookie` are removed. The daemon already refuses requests from any origin not on its list, and 9443 is never added. Every answer carries `Content-Security-Policy: sandbox` and `nosniff`, so a returned page can't run scripts there |
| Reaching something that was never meant to be shared | Registered ports only, on `127.0.0.1` only, checked on the Machine itself. Never another host. Sentinal's own ports refused |
| A stolen key | A single key opens its own APIs and nothing else; a master key opens all APIs, but not Sentinal itself. Both work only from inside your Tailnet. A new device using a key is shown |
| Guessing keys | 256-bit secrets, compared in constant time; repeated failures are slowed down |
| Exposure to the internet | Tailscale's Funnel can publish only ports 443, 8443 and 10000. 9443 is not one of them |
| A worker that is not the right one | The identity proof used for terminals, repeated when the address changes and at least every 30 seconds |
| Another program takes over a registered port | The daemon cannot prevent it. A2 shows which program holds the port and marks a change |
| An app that crashes or is attacked by its input | Not solved here. The gateway limits who can call an app; it does not make the app safe |

Only the signed-in owner can register an API or make a key; no agent
token, Machine token or API key can, a master key included. Each change is
audited: when, what, which API, which key ID.

The Tailnet grants need one new line, for port 9443. This is also useful: a
device can be allowed to call APIs without being able to open Sentinal.

**A stronger separation, for later.** Tailscale Services can give the gateway
its own name instead of a port. Then cookies are separate by themselves. The
Machine that offers one must be tagged in Tailscale, so it is not in A1.

## Limits

Starting values, to be corrected by measuring:

| | |
|---|---|
| Requests at once, one API / all | 32 / 128 |
| Request body | 100 MB |
| Connecting to the app | 5 seconds |
| Waiting for the first byte | 60 seconds; `wait` changes it for one API |
| Silence during an answer | 5 minutes |

**The control becomes a single point of failure.** While it is down or
restarting, no API behind it can be reached, though the apps keep running.
Updating Sentinal cuts requests in progress. Every request also takes the
way through the control, so calls between two programs on the same Machine
should stay local.

## What you see

An **APIs** page: each API with its Machine, whether it is up, how long
answers take, and requests and failures today; and the list of keys. In the terminal, after `sentinal login`:

```console
$ sentinal api add vision --machine pc --port 8000
$ sentinal api ls
$ sentinal api key create notebook --api vision    # a single key
$ sentinal api key create my-mac --master          # opens every API
$ sentinal api key ls                              # kind, last used, today
$ sentinal api key revoke notebook
$ sentinal api rm vision
```

## Build order

Each step is useful alone, and each needs its own approval.

| Step | What |
|---|---|
| **A1 Pass through** | Register, single and master keys, counting their use, streaming, limits, errors that name the part that failed; `sentinal api`; turning it on, with a preview of the Tailscale change |
| **A2 See** | The APIs page on desktop and phone, with the keys and their use; up or down, times, failures, which program holds the port; a notification when an API goes down |
| **A3 Use** | Limits for each key, WebSockets, calls from web pages by a list of origins, one page with every API's documentation (from its OpenAPI file, shown as text only) |
| **A4 Choose** | One name for the same API on several Machines; the gateway picks one that is up. With the Job queue: an API that needs the GPU can say "busy, a Job is running" |

**What would change in A1:** new wire types and fixtures in `crates/protocol`
and a Machine capability, so that an older worker is named and not failed;
a migration in `crates/store`; a gateway module in `crates/daemon`; a command
in `crates/cli`. No new crate. `reqwest`, already approved, needs its `stream`
feature for request bodies; `docs/DEPENDENCIES.md` would say so.

**Demo (A1):** start a model server on the PC, register it, and call it from
the Mac with a new key; the answer arrives piece by piece. Revoke the key
during a second answer: it stops within 5 seconds. Stop the server: the
caller is told `APP_DOWN`.

## Testing

With a small fake app inside the tests, offline and fast. A1 is not done
before these pass:

- The app receives no gateway key, cookie or Tailscale header; the caller
  receives no `Set-Cookie`.
- A single key gets 404 for another API; a master key opens an API that was
  added after it; a revoked key of either kind ends an open stream.
- A master key is refused on every Sentinal route: terminals, Machines, keys
  and the registration of APIs.
- After **Replace**, the old key stops when it should, and the new one has the
  same APIs. No list or reply contains a secret after the first one.
- The counts for a key match the requests it made.
- The worker refuses an unregistered port, even when the control asks.
- `..`, `%2e%2e`, double slashes and an absolute address in the path never
  leave the registered API.
- A streamed answer arrives in pieces; a very large one does not fill memory.
- App down, app silent, Machine offline, and an app that dies halfway.
- With 128 slow requests open, typing in a terminal is no slower than the
  agreed limit.
- No key, path, query or body in any log, audit line or error.

## Why not something that exists

- **Tailscale Serve on each Machine** works today, with nothing to build. Each
  app gets its own HTTPS address, and grants decide which devices reach it. If
  two or three APIs are all you need, **this is the better choice**. It gives
  no key for each program, no single list, and no view of use or failures.
- **Caddy, nginx or Traefik on the control** pass requests on very well. They
  need the apps to listen on the Tailnet, a second place for Machines and
  keys, and another program to keep updated.
- **The gateway** is worth it when there are many APIs and callers, because it
  reuses the Machines, links, audit and notifications Sentinal already has.

## Left out on purpose

The public internet, user accounts for others, payment, changing requests or
answers, caching, gRPC, plain TCP such as a database, and starting or
restarting apps (a Recipe or a Job does that).

## Decisions for the owner

1. **D1 Build it, or use Tailscale Serve first?** Recommended: build A1 only
   if you expect more than about three APIs or several calling programs.
2. **D2 The word "API"** joins the vocabulary in `AGENTS.md`: an HTTP
   interface of your own application, registered on one Machine. Recommended:
   yes. "Service" stays the word for the installed daemon.
3. **D3 Only on the Tailnet.** Recommended: yes.
4. **D4 Port 9443** on the control's name now, and Tailscale Services later.
   Recommended: yes.
5. **D5 A key is always needed,** also for your own devices. Recommended: yes;
   without one, any program on any of your devices could call every API.
   *(Agreed 2026-12-26: a key for each API, or a master key; you can view and
   track them.)*
6. **D6 Agents** may use an API with a single key you make for them, never a
   master key, and never register an API or make a key. Recommended: yes.
7. **D7 Roadmap:** Milestone 4.L, after J1 and J2 have been tried on the PC.
   Recommended: yes; that try is still open.

## Open questions

- Which applications come first, on which Machines and ports?
- Does Tailscale Serve accept port 9443? Its page names no limit for HTTPS
  ports, but does not promise it either. A1 begins by trying it.
- Do any of them use WebSockets? Then that part moves from A3 to A1.
- Do web pages need to call them directly? That is A3 too.
- How large are the largest uploads?
- Does anything outside the Tailnet need access? If so, D3 needs a design of
  its own.

## Sources

- Cookies are shared between ports: RFC 6265, section 8.5,
  <https://www.rfc-editor.org/rfc/rfc6265#section-8.5>
- Tailscale Serve and its ports:
  <https://tailscale.com/docs/reference/tailscale-cli/serve>
- Ports Funnel may use:
  <https://tailscale.com/docs/reference/tailscale-cli/funnel>
- Tailscale Services: <https://tailscale.com/docs/features/tailscale-services>
