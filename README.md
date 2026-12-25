# Folio

A local-first notes app that sits between a plain doc and Notion: pages, links, simple databases and tasks, with
real-time collaboration through a small server you host yourself. It works fully offline and runs natively on
Linux, Windows and Android, and in any browser from your own server.

## Install

Folio needs no account and no internet connection. Your notes stay on your computer.

**Linux** (x86-64). On Debian and Ubuntu this installs the .deb; elsewhere it installs the AppImage
for you alone, without sudo:

```sh
curl -fsSL https://github.com/SilverBoi78/folio/releases/latest/download/install.sh | sh
```

**Windows** (PowerShell):

```powershell
irm https://github.com/SilverBoi78/folio/releases/latest/download/install.ps1 | iex
```

**Android** (8 or newer): download
[Folio-android.apk](https://github.com/SilverBoi78/folio/releases/latest/download/Folio-android.apk) on your phone
and open it.

Or download an installer from the [releases page](../../releases): an AppImage or .deb for Linux, a
setup .exe for Windows. Folio keeps itself up to date (**Settings › Updates** turns that off).

### Working together

To share workspaces, one computer runs the Folio server. Everyone else's Folio syncs with it when it
can, and keeps working when it can't.

- **On your own network** (an office or home): run the server on any always-on Linux or Windows
  computer. It needs no domain name and no internet connection.

  ```sh
  curl -fsSL https://github.com/SilverBoi78/folio/releases/latest/download/install-server.sh | sh
  ```

  ```powershell
  irm https://github.com/SilverBoi78/folio/releases/latest/download/install-server.ps1 | iex   # as administrator
  ```

  It prints an address to paste into Folio's **Add a server**.
- **Over the internet**: a small VPS with a domain name, about 15 minutes.

Both are covered step by step in [self-hosting.md](docs/self-hosting.md).

## Documentation

- [User guide](docs/user-guide.md): everything Folio does, and what to do when something goes wrong.
- [Self-hosting](docs/self-hosting.md): run a server so a team or friends can share notes, on your
  own network or on a VPS.
- [Privacy](docs/privacy.md): what Folio stores and where.
- [Contributing](CONTRIBUTING.md) and [how Folio is built](docs/architecture.md).
- [PLAN.md](PLAN.md): the build plan, what is done, and why things are the way they are.

## Repository layout

| Path | What it is |
|---|---|
| `crates/core` | Documents, storage (SQLite + Yjs CRDTs), the index (links, tags, tasks and due dates, page properties), full-text search, database queries, and Markdown/HTML import and export. No desktop dependencies. |
| `crates/protocol` | What client and server send each other: sync frames (Yjs messages tagged with a doc name), REST request and response types, version constants. |
| `crates/sync` | `folio-sync`, the client side of sync: the REST client, and an engine per account that keeps one WebSocket open, subscribes to every doc in each shared workspace, uploads offline edits by exchanging state vectors on connect, relays presence, moves images both ways and reconnects with backoff. No desktop dependencies. |
| `crates/server` | `folio-server`, the self-hosted sync server: accounts, invites, workspaces and roles, real-time sync over one WebSocket, attachments, and the admin CLI. |
| `apps/desktop/src-tauri` | The Tauri 2 desktop app, a thin layer over the crates: one SQLite store per workspace, accounts with tokens in the OS keychain, and the Markdown mirror writer. |
| `ui` | Svelte 5 frontend. It talks to Rust only through `ui/src/lib/backend/Backend.ts`. |
| `design/mockups` | The Phase 0 look book. |
| `deploy` | Dockerfile, Docker Compose with Caddy, a systemd unit and a backup script for the server. |
| `install` | The install scripts for the app and the server, on Linux and Windows. Each release carries a copy. |
| `docs` | `user-guide.md`: using Folio. `architecture.md`: how the code fits together. `schema.md`: the editor's nodes and marks, how databases, templates and daily notes are stored, shared with the Rust side. `self-hosting.md`: running the server. `protocol.md`: the server's REST API, sync frames, and how the app uses them. |

## Development

[CONTRIBUTING.md](CONTRIBUTING.md) has the full setup, the conventions, and how releases are made.

You need Rust (stable), Node.js 24 or newer, and the Tauri system dependencies for your OS
(on Arch: `webkit2gtk-4.1`; on Debian/Ubuntu: `libwebkit2gtk-4.1-dev libxdo-dev libssl-dev librsvg2-dev`;
on Windows: WebView2, which ships with Windows 10 and 11).

```sh
npm install          # once
npm run dev          # run the desktop app with hot reload
npm run dev -w ui    # run only the UI in a browser, with an in-memory MockBackend
```

The web app that the server hands out needs one more Rust target and `clang`:

```sh
rustup target add wasm32-unknown-unknown
npm run build:web -w ui       # then build or run folio-server, which includes it
npm run test:web -w ui        # browser tests against a real server
```

The browser preview starts like a first launch, with the welcome page and starter templates. Add `?blank` to the
URL to start from an empty workspace instead; the Playwright tests do this.

The editor's nodes and marks, how they map to Markdown, and what the indexer reads from them are listed in
[docs/schema.md](docs/schema.md). After changing the editor schema, regenerate the shared test fixtures with
`UPDATE_FIXTURES=1 npm test`, then `UPDATE_FIXTURES=1 cargo test -p folio-core --test golden`.

Checks, the same ones the CI workflow runs when asked:

```sh
npm run check && npm test             # UI type check and unit tests
npx playwright install chromium       # once, for the end-to-end tests
npm run test:e2e -w ui                # Playwright flows against a production build of the UI
npm run build -w ui                   # the desktop crate embeds the built UI
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

The sync server, with its data in `./folio-data`:

```sh
cargo run -p folio-server -- init
cargo run -p folio-server -- user add yourname
cargo run -p folio-server -- serve           # http://127.0.0.1:8080/api/v1/server
```

To try collaboration on one computer, keep `npm run dev` running and start a second copy of the app
with its own data folder (it uses the same dev server). Sign both in to `localhost:8080`, the second
one as another user:

```sh
FOLIO_DATA_DIR=/tmp/folio-second ./target/debug/folio-desktop
```

To run your own, see [docs/self-hosting.md](docs/self-hosting.md).

Installers (unsigned, and without updates; releases are built by CI):

```sh
npm run tauri build -- --bundles deb,appimage   # Linux
npm run tauri build -- --bundles nsis           # Windows
```

## License

[AGPL-3.0-or-later](LICENSE).
