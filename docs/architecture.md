# How Folio is built

This is a map for people changing Folio's code. Why each choice was made is recorded in the decision
log at the bottom of [PLAN.md](../PLAN.md); the details of the editor's document format are in
[schema.md](schema.md), and the server's API and sync frames in [protocol.md](protocol.md).

## The pieces

```
 ┌──────────────────────── desktop app (one process) ─────────────────────────┐
 │                                                                            │
 │  ui/  Svelte 5 + TipTap            apps/desktop/src-tauri  (Tauri 2)       │
 │  ┌──────────────────────┐   IPC    ┌───────────────────────────────────┐   │
 │  │ Y.Doc per open page  │◄────────►│ commands, accounts, workspaces,   │   │
 │  │ + the workspace meta │  binary  │ mirror writer, updater            │   │
 │  │ doc (page tree)      │  Yjs     └──────┬──────────────────┬─────────┘   │
 │  └──────────────────────┘ updates         │                  │             │
 │                                    crates/core          crates/sync        │
 │                                    DocHub → DocStore    one engine per     │
 │                                    (SQLite per          account: WebSocket │
 │                                    workspace), index,   + REST client      │
 │                                    Markdown, HTML       │                  │
 └───────────────────────────────────────────────────────────┼────────────────┘
                                                             │ wss://…/api/v1/sync
                                                    crates/server (folio-server)
                                                    axum + SQLite, no docs in memory
```

`crates/protocol` holds what client and server say to each other (sync frames, REST types, version
numbers) and is shared by both sides.

Two rules keep the layers honest:

1. `crates/core` and `crates/sync` never depend on Tauri. Everything desktop-only lives in
   `apps/desktop`. The web app reuses both crates.
2. The UI talks to the backend only through `ui/src/lib/backend/Backend.ts` (one workspace) and the
   `Folio` interface in the same file (accounts and the list of workspaces). `TauriBackend.ts` calls
   Rust; `MockBackend.ts` keeps everything in memory, and is what `npm run dev -w ui`, vitest and
   Playwright use.

## Documents

Every page is a Yjs document. So is each workspace's **meta doc**, whose id is the workspace id and
which holds the page tree: a `pages` map with one nested map per page (title, icon, parent, order,
kind, created, trashed) and a `settings` map. Database schemas and views live in the database page's
own doc; a row's values live in the row's doc. [schema.md](schema.md) has the full layout.

Yjs is the source of truth. Everything else (search, backlinks, tags, tasks, database queries, the
Markdown mirror) is derived from the documents and can be rebuilt.

## What happens when you type

1. TipTap edits the page's `Y.Doc` through y-prosemirror.
2. `SyncedDoc` (`ui/src/lib/sync/SyncedDoc.ts`) sends the Yjs update to Rust right away. Updates made
   while one is in flight are merged into the next send, so nothing waits on a timer.
3. `apply_update` hands it to the workspace's `DocHub` (`crates/core/src/hub.rs`), which:
   - appends it to `doc_updates` and queues the doc for indexing, in one SQLite transaction;
   - forwards it to the other subscribers of that doc (another window, the sync engine);
   - remembers the doc as dirty.
4. A background thread (`spawn_background` in `apps/desktop/src-tauri/src/lib.rs`) ticks every 250ms:
   - it **compacts** a doc's log into one snapshot after 3 seconds without writes (or at 200
     entries, or on quit);
   - it **indexes** docs 400ms after they go quiet, then tells the UI with an `index-changed` event;
   - it writes the **Markdown mirror** 1s after the last change, at most 5s after the first.

   Typing needs the same `DocHub` lock, so no job holds it for long. Compacting and indexing stop
   after 100ms and go on 10ms later, newest docs first; the mirror and folder import read a few pages
   per lock. If the mirror folder can't be reached, it is tried again every 15 seconds.
5. If the workspace is shared, the sync engine sees the update through the hub's observer and sends
   it to the server, which stores it, relays it to everyone else in the workspace and answers
   `saved`.

## Storage

Each workspace is its own SQLite file: `folio.db` for the private notes, and
`accounts/<account>/<workspace>.db` for each shared workspace. Images are files named by their BLAKE3
hash under `attachments/`, shared by all workspaces on the device.

| Table | What's in it |
|---|---|
| `docs`, `doc_updates` | each doc's snapshot plus the updates since; loading a doc replays both |
| `settings` | per-store values such as the local workspace id and the index version |
| `index_queue` | docs whose index entries are out of date |
| `pages_idx`, `links`, `tags`, `tasks`, `props_idx`, `fts` | the derived index |
| `synced_attachments` | images known to be on the server |

Migrations are in `crates/core/migrations` and run on open. Changing what the indexer extracts needs
only a bump of `INDEX_VERSION` in `store.rs`: a mismatch clears the index and re-queues every doc.

**Crash safety.** SQLite runs in WAL mode. Every store is opened through `DocStore::open_checked`,
which runs `PRAGMA quick_check` (about 80ms for a 10,000-page workspace). If the file is damaged, it
copies every row of `docs`, `doc_updates`, `settings` and `synced_attachments` it can still read, and
whose Yjs bytes still decode, into a fresh file. Then it moves the damaged one aside as
`….damaged-<time>` and re-queues everything for indexing; the index is never copied, since it can be
rebuilt. The app shows what happened once the notes are open. Files outside SQLite (images, the mirror,
`accounts.json`) are written to a temporary file that is flushed to disk, then renamed over the old one
(`folio_core::fsutil::write_atomic`). Images are checked against their hash when read, and stored again
if a damaged copy is found.

## The UI

`App.svelte` asks `Folio` for the workspaces and opens one as a `Workspace`
(`ui/src/lib/workspace/workspace.svelte.ts`). That class holds the meta doc and derives the page
list, the tree, trash, templates and daily notes from it. `AppUi` (`ui/src/lib/ui.svelte.ts`) holds
what's on screen: the open tabs, expanded rows, menus and dialogs. Switching workspaces remounts
`Shell.svelte` with a new `Workspace`, so nothing from one workspace can be written to another.

Where you are is a `Place`: a page, a search or the Tasks view. `Tabs` (`ui/src/lib/tabs.svelte.ts`)
keeps a list of tabs, each with its current place and its own back and forward history. `AppUi` reads the
current page, the search query and the Tasks view from the active tab, so every way of moving around
goes through one path. A tab with no page shows `StartView.svelte`. The pages of the open tabs are kept in
`localStorage` per workspace.

Every command is an entry in `commands.ts` with a group and an icon. The palette shows them by group until
you type, then ranks them.

Styles are only values: `tokens.css` sets the same variables for each style and theme. `--side` is the
desk (sidebar and tab strip), `--bg` is the sheet the page is on, and the active tab and sidebar row take
the sheet's color. `ui/e2e/contrast.spec.ts` checks the text colors on each surface in every combination.

`ui/src/lib/touch` holds what phones and tablets need. `device` knows whether the screen is touched, whether
it's phone-sized and whether the keyboard is open, and sets `data-touch`, `data-phone` and `data-covered` on
the root element, which `touch.css` and the components use. `data-covered` is for iPhones, where the keyboard
covers the page instead of shrinking it. `hold` turns a long press into a menu or a drag, `swipe` opens and
closes the sidebar, and `sheet` closes a menu that's pulled down. Everything that opens over the page registers
with `layers.ts`, so the back button (`backButton.ts`) closes the newest one first. While you write on a touch
screen, `TouchBar.svelte` replaces the block handle and the selection menu.

The sidebar's page list is virtualized (`PageTree.svelte`): it renders only the rows near the
viewport, so a workspace with 10,000 pages starts as fast as one with ten. It is a single ARIA
`tree` with one tab stop and arrow-key navigation.

In Chromium, long pages and tables stay fast because top-level blocks and rows use
`content-visibility: auto`, so the browser skips layout and painting for what is off screen. The block
holding the caret is always rendered (`caretBlock.ts`), because Chromium can't place the caret in a
block it hasn't laid out yet. WebKit goes without both: WebKitGTK 2.54 leaves new blocks blank with
`content-visibility: auto`, and types faster on long pages without it. `main.ts` marks the root element
with `skips-offscreen` in Chromium, and the styles depend on that class.

## Sync

`crates/sync` runs one `Engine` per signed-in account. It keeps one WebSocket open to the server and
subscribes to every doc in each of the account's workspaces, so search, tasks and the mirror stay
complete on every device. On connect it exchanges state vectors for every doc: whatever either side
is missing is sent, which is also how edits made offline or while the app was closed reach the server.
There is no separate offline queue; the local store is the queue.

Presence (cursors, who's on which page) is Yjs awareness, sent over the same socket and never stored.

The server (`crates/server`) keeps no documents in memory. It checks each update against the sender's
role, appends it to its own log, relays the bytes to the other subscribers, and compacts in the
background. While half of a client's 1,024-message outbox is waiting to be sent, the server reads
nothing more from that client, so a first sync over a slow link only takes longer. A client whose
outbox fills up with other people's edits is disconnected and catches up when it reconnects. See
[protocol.md](protocol.md).

## The web app

```
 browser tab                                   worker
 ┌──────────────────────────────┐              ┌──────────────────────────────────┐
 │ ui/ (the same Svelte UI)     │   messages   │ crates/web (WebAssembly)         │
 │ WebFolio, WebBackend         │◄────────────►│ core + sync, SQLite in the       │──► the same server
 │ (ui/src/lib/backend/web)     │              │ browser's private files, or      │    wss + REST
 └──────────────────────────────┘              │ in memory on shared computers    │
                                               └──────────────────────────────────┘
```

`crates/core` and `crates/sync` are the same code as in the desktop app. What differs between platforms
(sockets, timers, starting tasks) is in `crates/sync/src/platform`. `crates/web` exposes both to the worker
as `call(method, json, bytes)`.

- **Several tabs.** SQLite in a browser allows one owner. A Web Lock picks the tab that runs the worker, and
  the others reach it over a `BroadcastChannel` (`shared.ts`). When that tab closes, the next one takes over,
  opens the same documents again and repeats anything unanswered. Without *Keep my notes on this device*,
  each tab has its own copy in memory.
- **Signing in** uses a cookie that scripts can't read. `SignIn.svelte` is shown until there is a session.
- **Offline**, a service worker (`offline.js`) serves the files of the version that was last loaded. It's only
  installed when notes are kept.
- **What a browser can't do** is in `Folio.can`, and the UI hides it.
- **Building:** `npm run build:web -w ui` compiles `crates/web`, runs `crates/web-build` and writes
  `ui/dist-web`. The server's `build.rs` packs that folder into the binary if it's there.

## The Android app

It's the same Tauri app as on a computer, with the same UI, `crates/core` and `crates/sync`. The Android
project is in `apps/desktop/src-tauri/gen/android` and is edited by hand where needed. What differs:

- **`phone.rs`** replaces `files.rs`, and talks to **`PhonePlugin.kt`** for whatever only Android can do:
  choosing where to save or what to import, printing, the size of the status bar, and the color of its icons.
  There is no mirror.
- **Sign-in tokens** (`Tokens.kt`) are encrypted with a key that never leaves Android's keystore. Notes and
  tokens are kept out of Google's app backup.
- **Sending bytes.** Android's WebView can't pass binary to Rust, only text. `rawBody` in `TauriBackend.ts`
  sends base64 there, and `raw_body` in `commands.rs` accepts both.
- **Screen edges.** `PhonePlugin` sets `--edge-*` on the page, since the WebView's own `env(safe-area-inset-*)`
  isn't reliable. Styles use `--safe-*`, which is the larger of the two.
- **Sleeping.** On pause everything is saved. On return the sync engine asks each server for a sign of life and
  reconnects if none comes within 5 seconds, because Android drops connections without telling the app.
- **Things from other apps.** `Arrivals.kt` remembers what was shared to Folio, or which home screen shortcut was
  used, and tells the page with a `folio-arrival` event. The page fetches it with `takeArrival`, which copies the
  pictures into the app's cache (HEIC becomes JPEG). `ArrivalDialog.svelte` asks where it goes and
  `workspace/arrival.ts` writes it, also into a page that's open. Only `content://` files of other apps are read, so
  no app can make Folio hand over its own files.
- **The camera.** Scanning (`CodeScanner.svelte`) runs in the page, with `getUserMedia` and the `qr` package, so
  it needs no Google services and works offline. Photos come from the phone's camera app through a file input with
  `capture`; leftovers are deleted an hour later.
- **New versions.** The app reads the same `latest.json` as the desktop updater and opens the APK's download link.
  It stays quiet if Google Play installed it, or if the build has no `updater` address in its config.
- **Certificates** come from Android's own store (`crates/sync/src/tls.rs`), plus the fingerprints of servers
  with their own certificate.

## Moving pages between workspaces

`transfer.rs` in `crates/core` copies pages from one workspace's store to another's. A page is copied as its
Yjs state, so nothing about it is lost, then the ids in `pageLink` and `databaseView` nodes are pointed at
the copies. Links to pages that stay behind become text. The pages are written first and the page list last,
so a copy that is cut off never shows half a result. Moving is a copy followed by putting the originals in
the trash. Uploading is ordinary sync, which is why a move works offline and survives a restart. Images are
shared by every workspace on the device, so only the sync engine has to send them.

`folio://` links arrive in `apps/desktop/src-tauri/src/links.rs`, which passes on only well-formed Folio
links. The app then shows the same dialog as pasting one, so nothing happens without a click.

## Updates and releases

The desktop app uses the Tauri updater plugin. Builds made locally or by CI ship with an empty update
key and endpoint, so they never check for updates. The release workflow
(`.github/workflows/release.yml`) fills both in, signs the installers, and attaches `latest.json` to
a draft GitHub release. [CONTRIBUTING.md](../CONTRIBUTING.md) explains how to make a release.

## Tests

| Where | What |
|---|---|
| `crates/*/src` and `crates/*/tests` | Rust unit and integration tests. Server and sync tests run a real `folio-server` on a random port with real WebSockets. |
| `crates/core/fixtures` | Files shared by the Rust and TypeScript tests (the golden page, queries, tree cycles), so both sides agree. |
| `crates/core/tests/perf.rs` | Timing of a 10,000-page store. Ignored by default. |
| `ui/src/**/*.test.ts` | vitest unit tests. |
| `ui/e2e-web` | Playwright against a real server with the web app: offline, several tabs, two people, a phone, signing out. Runs in Chromium, Firefox and WebKit, on GitHub only when asked (`ci.yml` with `what=browsers`). |
| `ui/e2e` | Playwright against a production build with `MockBackend`: flows, an axe accessibility audit of every view, color contrast in every theme, touch on a 360 px phone (`touch.spec.ts`), and performance budgets (`perf.spec.ts`). |
| `apps/desktop/src-tauri/src/lib.rs` | IPC tests through Tauri's mock runtime, including the desktop commands against a live server. |
