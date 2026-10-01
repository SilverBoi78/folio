# Folio

A local-first notes app that sits between a plain doc and Notion: pages, links, simple databases and tasks, with
real-time collaboration through a small server you host yourself. It works fully offline and runs natively on
Linux and Windows.

> Early development. See [PLAN.md](PLAN.md) for the phases and what is done so far.

## Repository layout

| Path | What it is |
|---|---|
| `crates/core` | Documents, storage (SQLite + Yjs CRDTs), the index (links, tags, tasks and due dates, page properties), full-text search, database queries, and Markdown/HTML import and export. No desktop dependencies. |
| `crates/protocol` | Wire types and version constants shared by client and server. |
| `crates/sync` | Client sync engine (Phase 8). |
| `crates/server` | Self-hosted sync server (Phase 7). |
| `apps/desktop/src-tauri` | The Tauri 2 desktop app, a thin layer over the crates, plus the Markdown mirror writer. |
| `ui` | Svelte 5 frontend. It talks to Rust only through `ui/src/lib/backend/Backend.ts`. |
| `design/mockups` | The Phase 0 look book. |
| `docs` | `schema.md`: the editor's nodes and marks, how databases, templates and daily notes are stored, shared with the Rust side. |

## Development

You need Rust (stable), Node.js 24 or newer, and the Tauri system dependencies for your OS
(on Arch: `webkit2gtk-4.1`; on Debian/Ubuntu: `libwebkit2gtk-4.1-dev libxdo-dev libssl-dev librsvg2-dev`;
on Windows: WebView2, which ships with Windows 10 and 11).

```sh
npm install          # once
npm run dev          # run the desktop app with hot reload
npm run dev -w ui    # run only the UI in a browser, with an in-memory MockBackend
```

The browser preview starts like a first launch, with the welcome page and starter templates. Add `?blank` to the
URL to start from an empty workspace instead; the Playwright tests do this.

The editor's nodes and marks, how they map to Markdown, and what the indexer reads from them are listed in
[docs/schema.md](docs/schema.md). After changing the editor schema, regenerate the shared test fixtures with
`UPDATE_FIXTURES=1 npm test`, then `UPDATE_FIXTURES=1 cargo test -p folio-core --test golden`.

Checks, the same ones CI runs:

```sh
npm run check && npm test             # UI type check and unit tests
npx playwright install chromium       # once, for the end-to-end tests
npm run test:e2e -w ui                # Playwright flows against a production build of the UI
npm run build -w ui                   # the desktop crate embeds the built UI
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

Installers:

```sh
npm run tauri build -- --bundles deb,appimage   # Linux
npm run tauri build -- --bundles nsis           # Windows
```

## License

[AGPL-3.0-or-later](LICENSE).
