# Folio server protocol

How the Folio desktop app (and any future client) talks to `folio-server`. The Rust types for all of
this live in `crates/protocol` (`folio-protocol`). The version is `PROTOCOL_VERSION = 1`, and every
path starts with `/api/v1`.

## Authentication

`POST /api/v1/login` returns an opaque session token. Send it as `Authorization: Bearer <token>` on
every other request, including the WebSocket upgrade. The server only stores a BLAKE3 hash of each
token. A session lasts `session_days` (90 by default) from its last use. Logging out, or an admin
setting a new password, ends it and closes its open sockets.

## REST API

Bodies are JSON. Errors are `{"error": "<code>", "message": "<sentence for people>"}` with a matching
HTTP status. Clients can switch on `error` and show `message`.

| Method and path | Who | What |
|---|---|---|
| `GET /server` | anyone | `{name, version, protocol, open_signup}` |
| `POST /login` | anyone | `{username, password, device?}` → `{token, user}` |
| `POST /signup` | anyone, if `open_signup` | `{username, name?, password, device?}` → `{token, user}` |
| `POST /logout` | signed in | ends this session |
| `GET /me` | signed in | `{user, workspaces: [{id, name, role}]}` |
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
| `GET /invites/{code}` | anyone with the code | `{workspace?, role?, invited_by?, expires_at}` |
| `POST /invites/{code}/accept` | signed in, or with `{account: {username, name?, password}}` | joins, or makes the account and joins → `{session?, workspace?}` |
| `PUT /workspaces/{id}/attachments/{hash}` | editor | uploads an image; `hash` is the BLAKE3 of its bytes |
| `GET /workspaces/{id}/attachments/{hash}` | member | downloads it (`HEAD` works too) |
| `GET /api/v1/sync` | signed in | the WebSocket below |

Rules worth knowing:

- Someone who isn't a member gets `404 workspace-not-found`, the same as for a workspace that doesn't
  exist. A member whose role is too low gets `403 forbidden`.
- A workspace always keeps at least one owner (`409 last-owner`).
- Attachments are PNG, JPEG, GIF, WebP or AVIF, at most 25 MB each, within the workspace's quota
  (`413 quota-exceeded`). Uploading the same bytes twice is a no-op. Files are shared on disk between
  workspaces, but each workspace can only read the ones uploaded to it.
- After 10 wrong passwords for one username within 15 minutes, login answers `429 too-many-attempts`
  until the 15 minutes are up.

`GET /invite/{code}` (outside `/api`) is the page an invite link opens in a browser.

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
