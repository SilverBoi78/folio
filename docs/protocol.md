# Folio server protocol

How the Folio desktop app (and any future client) talks to `folio-server`. The Rust types for all of
this live in `crates/protocol` (`folio-protocol`). The version is `PROTOCOL_VERSION = 1`, and every
path starts with `/api/v1`.

## Addresses and certificates

A server address is `http(s)://host[:port][/path]`. A server that serves HTTPS with its own
certificate (`self_signed_tls`, set by `folio-server init --lan`) adds `#pin=` and the lowercase hex
SHA-256 of its certificate's DER bytes: `https://192.168.1.54:8443#pin=45b8…fb6b`. Invite links carry
the same fragment after the code. Browsers never send a fragment, so the server never sees it.

A client that has a pin accepts exactly that certificate, for both REST and the WebSocket, and skips
the usual name and issuer checks. Without a pin, the system's trust store applies as usual. The app
stores the address with its pin, so it keeps checking the same certificate on every connection.

## Authentication

`POST /api/v1/login` returns an opaque session token. Send it as `Authorization: Bearer <token>` on
every other request, including the WebSocket upgrade. The server only stores a BLAKE3 hash of each
token. A session lasts `session_days` (90 by default) from its last use. Logging out, or an admin
setting a new password, ends it and closes its open sockets.

**In a browser**, a request to `/login`, `/signup` or `/invites/{code}/accept` with the header
`Folio-Session: cookie` gets the token as a cookie instead (`HttpOnly`, `SameSite=Strict`, and `Secure` over
HTTPS), and an empty `token` in the answer. Requests that rely on the cookie and change something, and the
WebSocket, must come from the server's own pages: their `Origin` has to match the `Host` (`403 other-site`).

## REST API

Bodies are JSON. Errors are `{"error": "<code>", "message": "<sentence for people>"}` with a matching
HTTP status. Clients can switch on `error` and show `message`.

| Method and path | Who | What |
|---|---|---|
| `GET /server` | anyone | `{name, version, protocol, open_signup}` |
| `POST /login` | anyone | `{username, password, device?}` → `{token, user}` |
| `POST /signup` | anyone, if `open_signup` | `{username, name?, password, device?}` → `{token, user}` |
| `POST /logout` | signed in | ends this session |
| `GET /me` | signed in | `{user, admin, workspaces: [{id, name, role}]}` |
| `DELETE /me` | signed in | `{password}` deletes the account and the workspaces only it uses |
| `POST /me/password` | signed in | `{current, password}` changes it and ends every other session |
| `GET /me/devices` | signed in | `[{id, name, created_at, last_seen_at, current}]` |
| `DELETE /me/devices/{id}` | signed in | ends that session and closes its sockets |
| `POST /me/device-link` | signed in | a link that signs in one more device → `{url, expires_at}`, 10 minutes |
| `GET /people` | admin | `[{user, admin, created_at, last_seen_at}]` |
| `POST /people/invites` | admin | an invite to make an account, without a workspace |
| `PATCH /people/{id}` | admin | `{admin}` |
| `DELETE /people/{id}` | admin | deletes that account, like `DELETE /me` |
| `POST /people/{id}/reset` | admin | a link for choosing a new password → `{url, expires_at}`, 24 hours |
| `POST /workspaces` | signed in | `{name}` → a new workspace you own |
| `GET /workspaces/{id}` | member | `{id, name, role, attachment_bytes, attachment_quota}` |
| `PATCH /workspaces/{id}` | owner | `{name}` renames |
| `DELETE /workspaces/{id}` | owner | deletes the workspace, its docs and its attachments |
| `GET /workspaces/{id}/members` | member | `[{user, role, joined_at}]` |
| `PATCH /workspaces/{id}/members/{user}` | owner | `{role}` |
| `DELETE /workspaces/{id}/members/{user}` | owner, or yourself to leave | removes a member |
| `POST /workspaces/{id}/invites` | owner | `{role: editor\|viewer, uses?, days?}` → `{id, code, url, …}` |
| `GET /workspaces/{id}/invites` | owner | invites that can still be used |
| `DELETE /workspaces/{id}/invites/{invite}` | owner | revokes one |
| `GET /invites/{code}` | anyone with the code | `{kind, user?, workspace?, role?, invited_by?, expires_at}`; `kind` is `join`, `device` or `reset` |
| `POST /invites/{code}/accept` | signed in, or with `{account: {username, name?, password}}` | joins, → `{session?, workspace?}`. A `device` link needs only `{device?}`, a `reset` link `{password}` |
| `PUT /workspaces/{id}/attachments/{hash}` | editor | uploads an image; `hash` is the BLAKE3 of its bytes |
| `GET /workspaces/{id}/attachments/{hash}` | member | downloads it (`HEAD` works too) |
| `GET /api/v1/sync` | signed in | the WebSocket below |

Rules worth knowing:

- Someone who isn't a member gets `404 workspace-not-found`, the same as for a workspace that doesn't
  exist. A member whose role is too low gets `403 forbidden`.
- A workspace always keeps at least one owner (`409 last-owner`), and a server at least one admin
  (`409 last-admin`). The first account made with `folio-server user add` is an admin.
- Device and reset links work once. A newer one for the same person replaces the old one, and only a hash
  of the code is stored.
- Attachments are PNG, JPEG, GIF, WebP or AVIF, at most 25 MB each, within the workspace's quota
  (`413 quota-exceeded`). Uploading the same bytes twice is a no-op. Files are shared on disk between
  workspaces, but each workspace can only read the ones uploaded to it.
- After 10 wrong passwords for one username within 15 minutes, login answers `429 too-many-attempts`
  until the 15 minutes are up.

`GET /invite/{code}` (outside `/api`) is the page a link opens in a browser. Its button opens
`folio://open?link=<the link, encoded>`, which the desktop app is registered for.

## Sync over WebSocket

One socket carries every doc a client has open. Each binary WebSocket message is one **frame**:

```
frame = varString(docName) · message
```

`docName` is `<workspaceId>/<docId>`. Each id is 1 to 64 characters from `A–Z a–z 0–9 - _`. A
workspace's meta doc has the workspace's own id as its doc id. `message` is a standard
[y-protocols](https://github.com/yjs/y-protocols) message, so stock Yjs encoders and decoders work
unchanged. Prefixing each message with a doc name is the same layout Hocuspocus uses.

| Type | Message | Direction | Meaning |
|---|---|---|---|
| 0 | sync step 1 `(stateVector)` | both | From a client, this **subscribes** to the doc. The server answers with step 2 (what the client is missing), its own step 1, and the presence of everyone already there |
| 0 | sync step 2 `(update)` | both | The client answers the server's step 1 with what the server is missing. This is how offline edits upload |
| 0 | update `(update)` | both | A live edit. The server stores it, then sends it to every other subscriber |
| 1 | awareness `(update)` | both | Presence (cursor, name, color). Relayed to the doc's other subscribers. When a socket closes or unsubscribes, the server sends the others a removal for its clients |
| 3 | query awareness | client → server | Asks for the doc's current presence |
| 2 | auth `(denied, reason)` | server → client | The server refused something for this doc. See the reasons below |
| 100 | unsubscribe | client → server | Stop receiving the doc's updates and presence |
| 101 | saved | server → client | The client's last non-empty update to this doc is stored on disk |

Reasons a doc can be refused:

- `not-a-member`: the user isn't (or is no longer) in the workspace. The server also unsubscribes
  the socket from the doc, and sends this to open sockets when a member is removed.
- `read-only`: a Viewer sent a non-empty update. Nothing is stored or relayed. Viewers' empty step 2
  replies are accepted silently, so stock Yjs clients work as viewers.
- `bad-doc`: the doc name isn't `<workspaceId>/<docId>`.

The server sends a WebSocket ping every 30 seconds and closes sockets that stay silent for 75
seconds. Socket messages can be up to 32 MB.

Storage on the server is the same as on the desktop: each doc is a snapshot plus an append-only log
of updates. The log is folded into the snapshot once it reaches 200 entries.

## How the desktop app uses it

The client lives in `crates/sync` (`folio-sync`). It has no desktop dependencies, so a future mobile
client can reuse it as is.

- **One engine per signed-in account.** It calls `GET /me` first (a `401` means the sign-in ended, and
  the app asks you to sign in again), opens the workspaces it lists, then opens one socket for all of
  them. It asks `/me` again every two minutes, so new workspaces, renames and role changes show up
  without reconnecting. If your role changes, the open workspace reopens with the new role.
- **Every doc is subscribed.** On connect the engine sends sync step 1 for each workspace's meta doc,
  every page listed in it, and every doc already stored on the device. New pages are subscribed as they
  appear in the meta doc, from either side. That keeps search, backlinks and tasks complete on every
  device, not just for the pages someone opened.
- **Offline edits need no queue.** Edits are always written to the device's own SQLite store first.
  When the socket comes back, the state vectors in step 1 work out what each side is missing, in both
  directions, so edits made offline (or while the app was closed) upload by themselves.
- **Live edits** go out as `update` messages as soon as they're stored. Each non-empty update counts
  as unsent until its `saved` (101) arrives; a workspace shows *Synced* when every doc has had its
  first step 2 and nothing is unsent.
- **Viewers never send document updates.** The app also refuses viewers' edits before they reach the
  local store, so a viewer's copy can't drift from the server.
- **Pages deleted for good elsewhere** (removed from the meta doc's `pages` map) are deleted from the
  device too, and their docs are unsubscribed.
- **Presence** is plain Yjs awareness, relayed as bytes. Each open page has its own awareness (cursors
  and selections), and the meta doc's awareness says who is in the workspace and which page they're on.
  When the app goes offline it clears everyone else's presence and re-sends its own on reconnect.
- **Images** are checked a second after a page changes: ones the device has but the server might not
  are uploaded (`HEAD`, then `PUT`), ones a page uses but the device lacks are downloaded. Uploaded ids
  are remembered per workspace in `synced_attachments`.
- **Reconnecting** waits 1 s, then doubles up to a minute, with ±20 % jitter. A connection that lasted
  30 seconds or more starts again from 1 s. A socket with no message for 75 seconds counts as dead.
- **Storage:** each shared workspace is its own SQLite file in
  `<data folder>/accounts/<account>/<workspace>.db`, with its own index. Signed-in accounts are listed in
  `accounts.json`; tokens are kept in the OS keychain, never in a file. Files of workspaces you left or
  signed out of are moved to `accounts/removed/` the next time Folio starts.
