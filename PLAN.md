# Folio: Build Plan

*"Folio" is a placeholder name. Renaming it later means a find-and-replace across crate and package names.*

## Context

Notion and Obsidian are powerful, but learning them takes real effort. Google Docs and Notepad are easy to pick up but rigid. Folio sits between them. It is a **local-first, open-source notes app** with a small set of features that cover most people's needs:

- pages in a tree, written in a clean block editor
- links and backlinks between pages
- simple databases (table and board views)
- tasks, daily notes and templates

It works **fully offline**. It is native on **Linux and Windows**. People can **self-host a small server** (on a $5/month VPS, for example) so friends can collaborate in real time.

**Guiding rule:** every feature has to be useful to most users, and learnable in under a minute without docs. If a feature needs a tutorial, it doesn't ship.

### Decisions already made
| Area | Decision |
|---|---|
| App shell | **Tauri 2** (Rust). Native windows on Linux and Windows, small binaries, Android support built in for later |
| UI | **Svelte 5 + TypeScript + Vite**, styled with plain CSS and design tokens |
| Appearance | Three built-in styles: **Graphite** (default), **Paper**, **Soft**. Each has Dark, Light and System themes. New installs open in **Graphite dark**. The accent color can be changed on top of any style. Appearance is saved per device |
| Editor | **TipTap (ProseMirror)**, using a *hybrid block* style: reads like a clean doc, with markdown shortcuts, a `/` menu and drag handles |
| Source of truth | **CRDT documents (Yjs format)**. `yrs` on the Rust side, Yjs in the editor. Stored in **SQLite** |
| Portability | A plain **Markdown mirror folder** is always kept in sync, so users are never locked in |
| Collaboration | **Real-time** (live cursors, presence), and offline edits merge automatically when you reconnect |
| Sharing model | Invite-only server accounts. **Workspaces** with Owner / Editor / Viewer roles. Every user also has a private local workspace that never syncs |
| Core features | Pages and the page tree, links/backlinks, search and quick switcher, simple databases, tasks, daily notes, templates |

### Explicit non-goals (v1)
These are left out on purpose. Each one adds learning cost for a minority of users:
- graph view, canvas/whiteboard, plugin system, AI features, web publishing, web clipper
- database formulas, relations or rollups; calendar or gallery views
- per-page permissions, end-to-end encryption (the server can read workspace content, and TLS protects it in transit)
- two-way editing of the Markdown mirror (it is export-only; you can import a folder explicitly)
- mobile and web clients (they get a separate, later plan; see *Future-proofing rules*)

---

## Architecture

```
┌──────────────────────── Desktop app (Tauri 2) ────────────────────────┐
│  ui/  (Svelte + TipTap + Yjs)                                         │
│    └── lib/backend/Backend.ts  ← the ONLY way the UI talks to Rust    │
│            │ Tauri IPC (commands + binary channels)                   │
│  apps/desktop/src-tauri  (thin command layer, no business logic)      │
│            │                                                          │
│  crates/core   (docs, storage, indexing, search, markdown, templates) │
│  crates/sync   (WebSocket sync client, offline queue, presence)       │
└────────────┬──────────────────────────────────────────────────────────┘
             │  WSS: Yjs sync protocol + awareness (crates/protocol)
┌────────────▼────────────┐
│ crates/server (axum)    │  SQLite + attachments dir, behind Caddy (HTTPS)
└─────────────────────────┘
```

### Repository layout
```
notes/
  PLAN.md
  Cargo.toml                 # cargo workspace
  crates/
    core/                    # folio-core: no Tauri or desktop deps (must build for Android later)
    protocol/                # folio-protocol: wire types, message framing, version constants
    sync/                    # folio-sync: client sync engine
    server/                  # folio-server: axum binary + admin CLI
  apps/
    desktop/src-tauri/       # Tauri 2 app, a thin wrapper around core + sync
  ui/                        # Svelte frontend (a standalone package, reusable for web later)
    src/lib/backend/         # Backend interface + TauriBackend + MockBackend
    src/lib/editor/          # TipTap extensions (one file per node type)
    src/lib/components/
    src/styles/tokens.css    # design tokens locked in Phase 0
  design/mockups/            # Phase 0 HTML mockups
  docs/                      # schema.md, self-hosting.md, user-guide.md
  deploy/                    # Dockerfile, docker-compose.yml, Caddyfile, systemd unit
```

### Data model
- **IDs:** UUIDv7 everywhere (sortable, unique across devices).
- **Workspace meta doc** (one Y.Doc per workspace):
  - `pages`: `Y.Map<pageId, {title, icon, parentId, order, kind, createdAt, trashedAt}>`
  - `kind` is one of `page | database | template`
  - `order` is a fractional-index string. Using a parent id plus an order key instead of nested arrays means concurrent moves never duplicate pages.
  - `settings`: `Y.Map` of workspace choices: the journal page, the daily-note template, whether the welcome pages were added (see `docs/schema.md`)
- **Page doc** (one Y.Doc per page):
  - `content`: a `Y.XmlFragment` (ProseMirror tree)
  - `props`: a `Y.Map` (database-row properties)
  - Database pages also have `schema: Y.Map` and `views: Y.Array`
- **Editor schema contract:** `docs/schema.md` lists every node and mark name with its attributes. The TipTap extensions and the Rust Markdown serializer both follow it. Golden-test fixtures (Yjs updates exported from the UI) keep the two sides in agreement.
- **Local SQLite tables:**
  - CRDT storage: `docs` (snapshot) and `doc_updates` (an append log, compacted periodically)
  - derived indexes, which can always be rebuilt from the CRDTs: `pages_idx`, `links`, `tasks`, `tags`, `props_idx`, `fts` (FTS5)
  - other: `attachments` (content-addressed by blake3), `sync_state`, `settings`
- **How Rust and the UI share a doc:** the Rust core is the local "hub" and holds every doc. Each open editor is a Yjs *peer*. The two sides exchange binary Yjs updates over IPC. The server sync talks to the same hub. This is also exactly how a browser client would talk to the server later.

### Key crates and libraries
- **Rust:** `yrs`, `rusqlite` (bundled, FTS5), `rusqlite_migration`, `tokio`, `axum`, `tokio-tungstenite`, `serde`, `uuid` (v7), `blake3`, `argon2`, `keyring`, `pulldown-cmark`, `tracing`, `thiserror`/`anyhow`
- **UI:** `@tiptap/*` (including the Collaboration and CollaborationCursor extensions), `yjs`, `y-prosemirror`, `lucide-svelte`, `fractional-indexing`, `vitest`, `playwright`

### Future-proofing rules (follow these in every phase)
1. `crates/core` and `crates/sync` must never depend on Tauri or desktop-only crates. Anything desktop-specific (file watching, the mirror folder picker, the keychain) lives in `apps/desktop` or behind a cargo feature.
2. The UI talks to the backend **only** through `ui/src/lib/backend/Backend.ts`. A web build would later add a `WebBackend` that uses WebSocket and IndexedDB.
3. The sync protocol stays **Yjs-wire-compatible**, so a future browser or mobile client can use stock Yjs.
4. Layouts are responsive from day one:
   - the sidebar collapses
   - no action is reachable *only* by hover
   - touch targets are at least 32px
5. Version the server API (`/api/v1`) and the protocol messages (`PROTOCOL_VERSION`).
6. Prefer Tauri plugins that also support Android.

---

## Phases

Each phase ends with **exit criteria**. Don't start the next phase until they pass. Tick the checkboxes as you go, and log non-obvious decisions in the *Decision log* at the bottom.

### Phase 0: Visual direction (feedback gate) ✋
**Goal:** agree on the look before writing any app UI.
- [x] Build **3 static HTML/CSS mockups** in `design/mockups/`. Each has light and dark modes, and they are also published as private shareable pages for easy viewing.
  - **A: "Paper":** warm off-white background, serif page titles (Newsreader), Source Sans 3 body text, wide margins, quiet sidebar.
  - **B: "Graphite":** cool neutral grays, crisp Geist type, one accent color, dark-first. **The default.**
  - **C: "Soft":** lightly tinted sidebar, rounded surfaces, Figtree type, gentle pastel accents for tags and status.
- [x] Each mockup shows 4 screens:
  1. sidebar + page editor (headings, a checklist, a callout, a code block, a `[[link]]`)
  2. a database as a board
  3. the Ctrl+K quick switcher
  4. two collaborators' cursors and avatars
- [x] Collect feedback and iterate (mixing pieces from different mockups is fine).
  - **Outcome:** Graphite is the default and dark is the default theme. All three ship as switchable styles.
- [x] Lock the result into `ui/src/styles/tokens.css`:
  - colors (light and dark), user-selectable accent
  - type scale, spacing, radii, shadows, motion durations

**Exit:** you approve one direction in writing, and the tokens file exists. ✅ Done 2026-10-01

### Phase 1: Foundations
**Goal:** an empty but real app that builds on Linux and Windows.
- [x] Set up the cargo workspace with the crates above, the Tauri 2 app and the Svelte/Vite `ui/`.
- [x] Bundle fonts locally with Fontsource packages so the app works offline: Geist, Geist Mono, Newsreader, Source Sans 3, Figtree, JetBrains Mono (all OFL). Never load fonts from a CDN.
- [x] Choose a license before the first public push. **Chosen: AGPL-3.0-or-later.**
- [x] Add `folio-core` storage:
  - SQLite open and migrations
  - the `docs`/`doc_updates` tables
  - `DocStore` (load, apply update, compact)
  - unit tests
- [x] Define the `Backend.ts` interface, plus a `MockBackend` (in-memory, used for UI tests) and a `TauriBackend`.
- [x] Build the app shell from the Phase 0 tokens: collapsible sidebar, top bar, empty page area.
- [x] Appearance plumbing:
  - an `appearance` store sets `data-style` and `data-theme` on `<html>`
  - "System" is resolved through `matchMedia` and kept in sync
  - the default is Graphite + dark
  - set before first paint, so the window never flashes the wrong theme
- [x] Set up CI with GitHub Actions (`.github/workflows/ci.yml`):
  - `cargo fmt`, `clippy`, `test`
  - `npm run check`, `vitest`
  - Tauri builds for Linux (AppImage + .deb) and Windows (NSIS installer)

**Exit:** `npm run dev` opens the styled shell on Linux, the CI artifacts install and launch on Windows, and all tests pass.
- ✅ Shell opens on Linux in Graphite dark (checked 2026-10-01).
- ✅ All tests pass: core storage, IPC round trip, UI.
- ⏳ Windows: needs a push to GitHub so CI can build the installer, then a test run on a Windows machine.

### Phase 2: Pages & the editor (local only)
**Goal:** a pleasant single-user notes app.
- [x] Workspace meta doc and page tree:
  - create, rename, nest, drag to reorder, icon picker (emoji)
  - trash with restore and permanent delete
  - every drag action also works from the row's "⋯" menu (move up/down, into the page above, out of the parent) and with Alt+Shift+↑/↓
- [x] Rust↔UI Yjs bridge:
  - `open_doc` returns the state
  - binary updates both ways over a Tauri channel
  - persisted as an append log with debounced compaction (after 3s without writes, at 200 log entries, and on quit)
- [x] TipTap editor bound to the Y.Doc (undo/redo through the Yjs UndoManager).
- [x] Block types, written to `docs/schema.md`:
  - paragraph, H1–H3, bullet/numbered lists, checklist, quote
  - code (syntax highlighting), callout, divider, toggle, simple table, image
- [x] Interactions:
  - markdown input shortcuts (`#`, `-`, `[]`, `>`, ```` ``` ````)
  - a `/` slash menu
  - a drag handle on hover *and* via a keyboard shortcut (Alt+Shift+↑/↓ moves a block, Ctrl+Shift+D duplicates it)
  - a floating format toolbar on text selection
- [x] Attachments: paste or drop an image → it is stored content-addressed in the app data dir → it renders inline.
- [x] Settings › Appearance:
  - style picker (Graphite / Paper / Soft) with small previews
  - theme (Dark / Light / System) and accent color
  - editor width (narrow/wide) and font size

**Exit:**
- You can write and organize notes, restart the app, and everything is still there.
- Core tests cover the persistence round-trip and compaction.
- A Playwright smoke test against `MockBackend` creates a page, types, and uses the slash menu.

**Status (2026-10-01):**
- ✅ Core tests cover the persistence round-trip, compaction (threshold, idle and on quit) and a restart (`crates/core/src/hub.rs`).
- ✅ Playwright tests (`ui/e2e/smoke.spec.ts`): create a page, type, slash menu, markdown shortcuts, nesting, trash/restore, drag to reorder.
- ⏳ Manual check in the desktop app: write and organize notes, paste an image, quit, reopen.

### Phase 3: Links, backlinks & search
**Goal:** finding and connecting notes.
- [x] Indexer in core: on each doc change (debounced), extract plain text, links, tags and tasks into the derived tables. Add a "rebuild index" command.
- [x] `[[` autocomplete inserts a **link node that stores the pageId**, so renaming a page never breaks links. Typing an unknown name offers "create page".
- [x] Backlinks panel at the bottom of each page ("Linked from…", with a context snippet).
- [x] `#tags`: highlighted inline, plus a tag list in the sidebar that filters pages.
- [x] Full-text search with SQLite FTS5: a search view with highlighted snippets.
- [x] **Ctrl+K quick switcher** (fuzzy match on titles, recent pages first) and a **Ctrl+Shift+P command palette** that lists every action, so the shortcuts can be discovered.

**Exit:** with 1,000 generated pages, search results appear in under 50ms, and links survive renames and moves (tested in core).

**Status (2026-10-01):**
- ✅ Search over 1,000 generated pages (about 500 words each) takes about 6ms per query in a debug build and 3ms in release (`search_over_a_thousand_pages_is_fast` in `crates/core/src/index.rs`).
- ✅ Links and backlinks survive renames and moves (`links_survive_renames_and_moves`), and trashed or deleted pages leave results, backlinks and tags.
- ✅ The editor and the Rust indexer read the same golden fixture (`crates/core/fixtures/`), so they agree on text, links, tags and tasks.
- ✅ Playwright (`ui/e2e/links.spec.ts`): `[[` linking and creating, live titles after a rename, backlinks, tags and the tag filter, the quick switcher, the command palette, and full-text search.
- ⏳ Manual check in the desktop app: link pages, rename one, search, and restart to see the index survive.

### Phase 4: Markdown mirror, import & export
**Goal:** no lock-in.
- [x] Rust serializer: page doc → Markdown, with YAML frontmatter (`id`, `created`, database `props`). Wikilinks are written as `[[Title]]`, using relative paths when titles collide. Golden tests use fixtures exported from the UI.
- [x] Mirror writer (desktop crate):
  - a user-chosen folder
  - the folder structure matches the page tree
  - debounced writes
  - renames and moves move the files
  - attachments are copied to `_attachments/`
- [x] Importer: a Markdown folder (including Obsidian vaults) → pages. It resolves wikilinks, converts frontmatter into props, and imports images.
- [x] Export a single page or the whole workspace as Markdown or HTML. PDF goes through the print dialog.

**Exit:** round-trip test (import vault → export → diff) passes on a sample vault, and the mirror stays correct during a session of heavy editing.

**Status (2026-10-01):**
- ✅ Round trip: importing `crates/core/fixtures/vault` and exporting it again gives byte-identical files, images included (`a_folio_vault_survives_import_and_export_unchanged` in `crates/core/tests/round_trip.rs`). An Obsidian-style vault (`fixtures/obsidian`) imports with its links, embeds, callouts and properties, and exporting, re-importing and exporting it again changes nothing.
- ✅ Heavy editing: six seeded runs of 160 random edits each (create, rename into clashing titles, move, trash, restore, delete for good, change icons, rewrite content with links and images) compare the mirror folder with a fresh full export after every pass, and again after a restart (`stays_identical_to_a_full_export_through_heavy_editing` in `apps/desktop/src-tauri/src/mirror.rs`). Breaking link tracking or file moves on purpose makes it fail.
- ✅ Golden fixture: the editor's fixture serializes to `crates/core/fixtures/page.md`, imports back to the same page, and the editor opens the Rust-written import as exactly the original document.
- ✅ Playwright (`ui/e2e/files.spec.ts`): import, page and workspace export, turning the mirror on and off, and printing only the page.
- ⏳ Manual check in the desktop app: choose a mirror folder, edit and rename pages and watch the files follow, import a real Obsidian vault, export, print to PDF.

### Phase 5: Simple databases
**Goal:** Notion-lite structure without the complexity.
- [x] A database is a page of `kind: database`, and its rows are child pages. Each row opens as a normal page that has a properties header.
- [x] Property types:
  - text, number, select, multi-select, date, checkbox, URL
  - auto properties: created and edited time
- [x] Views:
  - **Table:** inline-editable cells, resizable columns, add or hide properties
  - **Board:** grouped by a select property, drag cards between columns
  - each view has simple filtering (property, operator, value) and one sort
- [x] Inline databases: embed a database view inside any page via `/database`.
- [x] Query layer in core over `props_idx`, so views stay fast without loading every row doc.

**Exit:** a 500-row database scrolls smoothly, board drag-and-drop persists, and filter/sort have unit tests.

**Status (2026-10-01):**
- ✅ 500 rows: Playwright seeds a 500-row database, scrolls the table top to bottom one frame at a time, and checks that no frame or long task takes 100ms (`ui/e2e/databases.spec.ts`). The query behind a view takes about 9ms for 500 rows in a debug build (`five_hundred_rows_query_quickly` in `crates/core/src/database.rs`).
- ✅ Board drag-and-drop: dragging a card and moving it with Alt+Shift+arrows change the row's Status and page order; the table view and the row's own page show the new values. The value lives in the row's page doc, so it is saved like any other edit.
- ✅ Filter and sort: 46 cases in `crates/core/fixtures/query.json` (every operator for every type, empty values, deleted options, time zones, ties) run against both the Rust query and the TypeScript one, plus IPC and store tests.
- ✅ Markdown: rows export their values as named frontmatter and the database file holds a table of its rows. The mirror's heavy-editing test now also creates databases, edits row values and renames properties and options.
- ⏳ Manual check in the desktop app: build a database, switch views, drag cards, restart, and look at the mirror folder.

### Phase 6: Tasks, daily notes & templates
**Goal:** everyday workflow features.
- [x] Tasks view: every checklist item across the workspace, grouped by page. Shows open/done; an optional `@date` inline due date; you can toggle in place.
- [x] Daily notes: a "Today" button and shortcut that create or open `Journal/YYYY-MM-DD`, with an optional template and a small calendar for jumping between days.
- [x] Templates:
  - any page can be marked as a template
  - "New from template" in the sidebar and slash menu
  - variables `{{date}}`, `{{time}}`, `{{title}}`
  - ship 3 starter templates: meeting notes, project brief, weekly review
- [x] Welcome page on first launch. It is a real note that teaches the app in about 60 seconds of reading.

**Exit:** a new user can find and use all three features from the UI alone (hallway-test it with one person).

**Status (2026-10-01):**
- ✅ Tasks: typing `@` in a task offers Today, Tomorrow, weekdays, Next week or a typed date ("oct 5", "5 oct", "2026-10-05", "in 3 days"); clicking the date opens a calendar. The Tasks view (sidebar) lists open or done tasks grouped by page, soonest due first, and checks them off in the page's own doc. Due dates are indexed in Rust and written to Markdown as `@2026-10-05` (Obsidian's `📅 2026-10-05` imports too). The editor's golden fixture now has a due date, and both extractors agree on it.
- ✅ Daily notes: **Today** in the sidebar and `Ctrl+J` open `Journal/2026-10-01`; a bar on daily notes steps to the previous and next note, jumps back to today, and opens a calendar with a dot on each day that has a note. Settings › Daily notes picks the template new days start from.
- ✅ Templates: **Use as template** in any page's ⋯ menu; a banner on the template explains the variables and highlights them. New pages come from the button next to Pages, the `/` menu (one entry per template, inserted where you type) and the command palette. Sub-pages and inline databases are copied with links pointing at the copies. Templates keep `template: true` through Markdown export and import.
- ✅ First launch: a Welcome page (about 200 words, with real tasks, a due date, a tag and a link) and a Templates page holding Meeting, Project brief and Weekly review.
- ✅ Tests: Rust (due dates in Markdown/HTML/import, the tasks query skipping trashed pages and templates, IPC), vitest (dates, task toggling, grouping, template copies, daily notes, first launch) and Playwright (`ui/e2e/workflow.spec.ts`: welcome, due dates and the Tasks view, daily notes with the calendar and a template, templates from the sidebar and `/`).
- ⏳ Hallway test: one person who hasn't seen Folio finds and uses Tasks, Today and a template without help.
- ⏳ Manual check in the desktop app: a fresh data folder shows the welcome page; Tasks, Today and templates survive a restart.

### Phase 7: Self-hosted server
**Goal:** a single small binary that runs comfortably on a 1 vCPU / 1 GB VPS.
- [x] `folio-server` (axum + tokio + SQLite):
  - users with argon2 password hashes
  - opaque session tokens, stored hashed
  - invite links; no open signup unless a config flag enables it
- [x] Workspaces, memberships and roles (Owner / Editor / Viewer). Owners can invite, change roles and remove members.
- [x] WebSocket `/api/v1/sync`:
  - authenticated
  - many docs multiplexed over one socket
  - Yjs sync steps 1/2 + updates + awareness
  - the server rejects updates from Viewers
  - docs are persisted as update log + snapshots
- [x] Attachments: authenticated upload/download, content-addressed, with a per-workspace size quota.
- [x] Admin CLI: `folio-server init | user add | invite | backup` (plus `user list`, `user passwd` and `serve`).
- [x] `deploy/`:
  - a static musl binary
  - Dockerfile + docker-compose with **Caddy** for automatic HTTPS
  - a systemd unit as the alternative to Docker
  - a backup script (SQLite `.backup` + attachments tarball)
- [x] `docs/self-hosting.md`: from a fresh VPS to running in about 15 minutes. `docs/protocol.md` describes the REST API and the sync frames for Phase 8.

**Exit:**
- Integration tests: two simulated clients edit the same doc concurrently and converge, and a Viewer's write is rejected.
- Idle RAM is under 50MB.
- Deployed on a real VPS by following the guide word for word.

**Status (2026-10-01):**
- ✅ Convergence: two clients each make 60 edits as fast as they can, without waiting for each other. Both end up with the same text, holding every edit, and it matches the server's stored doc and a viewer who joins afterwards (`two_editors_typing_at_once_converge` in `crates/server/tests/sync.rs`). The tests run a real server on a random port, with Yjs clients over real WebSockets.
- ✅ Viewers: a viewer reads the doc, but its edit gets `read-only`, and nothing is stored or relayed (`a_viewer_cannot_write`). The same file covers outsiders and bad doc names, offline edits uploading on reconnect, presence relayed and cleared on disconnect, 20 docs in two workspaces over one socket, a removed member being cut off at once, logout closing the socket, and docs surviving a restart with the log compacted.
- ✅ API (`crates/server/tests/api.rs`): login, logout and wrong passwords (with the 429 after 10), closed and open signup, roles and the last-owner rule, invites (uses, expiry, revoking, making an account, account-only invites, the browser page) and attachments (hash check, image-only, roles, workspace isolation, quota, cleanup when a workspace is deleted).
- ✅ Idle RAM: 9 MB resident for the release build, after `init`, a login and a new workspace. The peak was 28 MB, during the argon2 login. The binary is 6.2 MB.
- ✅ The real binary end to end: `init`, `user add`, `user list`, `serve`, login over HTTP, `invite --workspace`, `backup` while serving, and a clean stop on SIGTERM.
- ⏳ The static musl binary and the Docker image are built and checked by two new CI jobs. This machine has no musl toolchain or Docker, so their first run needs a push.
- ⏳ Deploy on a real VPS by following `docs/self-hosting.md` word for word.

### Phase 8: Sync & real-time collaboration in the app
**Goal:** connecting the desktop app to the server.
- [ ] Accounts screen:
  - add a server URL, sign in, accept an invite link
  - tokens stored in the OS keychain (Secret Service on Linux, Credential Manager on Windows)
- [ ] `folio-sync` engine:
  - one socket per server
  - subscribes to the workspace's docs
  - exchanges state vectors on connect, so offline edits upload automatically
  - exponential-backoff reconnect
  - attachment upload/download queue
- [ ] Workspace switcher in the sidebar. The private local workspace is clearly marked and never syncs.
- [ ] Presence:
  - collaborators' cursors and selections in the editor (name + color)
  - avatars in the page header
  - "who's here" in the sidebar
- [ ] Sync status indicator (synced / syncing / offline / error) and role-aware UI (Viewers get a read-only editor).
- [ ] Page-tree conflict safety: detect cycles when concurrent moves would create a loop, and resolve them deterministically.

**Exit:**
- Two app instances + local server: live typing appears in under 200ms.
- Disconnect both, edit the same page and the tree on each, reconnect: both converge with no lost text.
- The same scenario passes against the real VPS.

### Phase 9: Polish & 1.0 release
- [ ] Performance:
  - a 10k-page workspace starts in under 2s
  - a 5k-block page types without lag
  - lazy-load docs and virtualize the sidebar
- [ ] Accessibility: full keyboard navigation, focus rings, contrast check on all themes, screen-reader labels.
- [ ] Shortcut cheat sheet (`Ctrl+/`), empty states and error messages written for humans.
- [ ] Auto-update via the Tauri updater (signed), with a GitHub Releases pipeline for Linux (AppImage, .deb; Flatpak optional) and Windows (NSIS).
- [ ] Docs: user guide, self-hosting guide, CONTRIBUTING.md, architecture overview.
- [ ] Crash-safe storage audit: SQLite WAL, a startup integrity check, and a "rebuild indexes" recovery path.

**Exit:** tagged `v1.0.0` release, installers tested on fresh Linux and Windows VMs, and you plus at least 2 friends using it daily on your VPS for a week without data loss.

---

## Verification strategy (every phase)
- **Rust:** `cargo test --workspace`. Core logic is tested without any UI. Server integration tests spin up a real server on a random port.
- **UI:** `vitest` for logic, and Playwright against `MockBackend` for flows. This is the payoff of the `Backend` interface.
- **Manual:** run `npm run dev` on Linux each phase, and run CI-built installers on Windows at each phase exit.
- **Collaboration:** a scripted two-client convergence test (Phase 7+) that runs in CI.

## Decision log
| Date | Decision | Why |
|---|---|---|
| 2026-09-30 | Tauri 2 + Svelte, TipTap hybrid-block editor, Yjs/yrs CRDT in SQLite + Markdown mirror, real-time collab, workspace roles | Chosen together during planning |
| 2026-10-01 | npm workspaces instead of pnpm; Tauri CLI from npm (`npm run dev`) | npm already ships with Node, so there's one less tool to install. The npm CLI is a prebuilt binary, so no `cargo install` step |
| 2026-10-01 | Native window title bar for now (themed dark/light via Tauri) | Reliable on every Linux desktop and Windows. A custom title bar can come in Phase 9 polish |
| 2026-10-01 | Ship all three Phase 0 styles as user-selectable presets. Graphite dark is the default | You liked all three. Since styles are only token sets, offering all of them costs almost nothing |
| 2026-10-01 | Stay on npm (not Bun) | Switching would be easy, but it adds a tool to install for little gain at this size |
| 2026-10-01 | Each page in the meta doc is a nested `Y.Map` (one entry per field) | A rename and a move made at the same time both survive, instead of one overwriting the other |
| 2026-10-01 | The UI sends a Yjs update as soon as one is made; edits made while a send is in flight are merged into the next send. Compaction is what's debounced, in Rust | Nothing typed waits on a timer, so nothing is lost if the app closes, and fast typing still doesn't flood IPC |
| 2026-10-01 | Attachments are files named by their BLAKE3 hash; the type is detected from the bytes (PNG, JPEG, GIF, WebP, AVIF only), served through an `attachment://` URI scheme. No `attachments` table yet | Content addressing dedupes for free, and nothing unchecked (like SVG) is ever served. The table arrives with sync, which is what needs it |
| 2026-10-01 | Use TipTap 3's open-source DragHandle, Details (toggle), FileHandler and Table extensions | Maintained code instead of our own, and they understand Yjs positions |
| 2026-10-01 | Whether a toggle is open is not saved in the document | Opening a toggle shouldn't open it for every collaborator |
| 2026-10-01 | Ctrl+click opens links (Tauri opener plugin); a plain click edits | Links stay editable like any other text, and they open in the system browser, not inside Folio |
| 2026-10-01 | Playwright runs against a production build (`vite preview`), not the dev server | The dev server can reload the page while it optimizes new dependencies, which made the first CI run flaky |
| 2026-10-01 | No code comments anywhere in the repo. Explanations live in this file, `docs/`, tests and commit messages | Your preference. Compiler directives that look like comments (`svelte-ignore`, `/// <reference>`) stay |
| 2026-10-01 | Tags are plain `#name` text that the editor highlights with a decoration, not a stored `tag` mark | The text is the only source of truth, so nothing can drift out of sync when a tag is edited, typed by a collaborator, or exported to Markdown. The editor and indexer share one written rule (docs/schema.md) |
| 2026-10-01 | `pageLink` is an inline atom node holding only `pageId`; titles are looked up live. A plain click opens the page | A rename shows up in every link instantly and needs no rewrite of other pages. There is no text inside the link to edit, so clicking can navigate, unlike external links |
| 2026-10-01 | A page made from the `[[` menu is created inside the current page | It keeps new pages next to where they came from instead of piling up at the top level |
| 2026-10-01 | Indexing is queued in SQLite (`index_queue`) in the same transaction as each update, and runs 400ms after a doc goes quiet. Queries index whatever is still queued first | A crash can't leave the index silently stale, typing never waits on indexing, and search, backlinks and tags always reflect everything already saved. The UI hears about changes through an `index-changed` event |
| 2026-10-01 | Search is FTS5 with one prefix term per word (`"word"*`, all required), ranked by bm25 with titles weighted 8× body text. Link titles are not part of a page's searchable text | Search-as-you-type needs prefixes. Leaving link titles out means renaming a page never leaves old titles in other pages' index entries |
| 2026-10-01 | The index has a version number in `settings`; a mismatch clears it and re-queues every doc on startup | Changing what the indexer extracts only needs a version bump, never a hand-written migration |
| 2026-10-01 | The command palette and quick switcher are one dialog: typing `>` switches to commands, as in VS Code | One thing to learn. The footer always shows how to switch |
| 2026-10-01 | `libsqlite3-sys` is built with `opt-level = 3` in dev builds | Debug builds of SQLite's C code are several times slower, which made dev builds a poor guide to search speed |
| 2026-10-01 | Markdown and HTML go through one typed block tree (`crates/core/src/blocks.rs`) that is read from and written to the Yjs doc. pulldown-cmark parses imports | Export, import and the mirror share one model of the schema, and the round trip can be tested in Rust without the editor |
| 2026-10-01 | A page with children is `Name.md` plus a `Name/` folder. Name clashes are settled by page age (oldest keeps the plain name), and wikilinks use the folder path only when a file name is used twice | This is how Obsidian lays out folder notes, so a mirror opens there as a vault. Settling by age means adding a page never renames older files |
| 2026-10-01 | Hard breaks are written as a trailing `\`, not two spaces. Line breaks inside an imported paragraph become hard breaks | Trailing spaces are invisible and editors strip them. Obsidian shows single line breaks, so imported notes look the way they did there |
| 2026-10-01 | The mirror only ever deletes or overwrites files it wrote itself (tracked with a hash in `.folio-mirror.json`), and a folder must be empty or an existing mirror to be chosen. A missing folder is reported, never recreated | The mirror is export-only, but a user's own files in that folder must never be lost. A missing folder is usually an unplugged drive, and recreating it would write to the wrong disk |
| 2026-10-01 | The mirror re-renders a page when its doc, title, path or icon changes, or when a page it links to is renamed, moved or trashed. It writes 1s after the last change, at most 5s after the first | Typing a title doesn't rewrite every page each second, but files never lag more than a few seconds behind |
| 2026-10-01 | File and folder dialogs for export, import and the mirror are opened from Rust, so the webview never hands Rust a file path | A bug in page rendering can't be turned into writing arbitrary files |
| 2026-10-01 | An imported folder becomes one new page (named after the folder) holding everything inside. Frontmatter `id`s are kept when they're free, and every other frontmatter key becomes a page property | Importing never scatters pages across the top level. Keeping ids makes export → import → export a fixed point |
| 2026-10-01 | Exported HTML drops links that aren't http(s), mailto or tel, and single-page HTML embeds images as data URIs | Exported pages are meant to be shared, so a `javascript:` link in a note can't ride along. One file is easier to send |
| 2026-10-01 | Row values are keyed by property id, and select values store option ids. Names only appear in exports | Renaming a property or an option changes one place instead of every row doc, and a rename and a value edit made at the same time both survive |
| 2026-10-01 | A value that doesn't fit its property's type counts as empty but is kept. Changing a type never rewrites rows | Switching a type back restores the values, and nothing has to touch 500 row docs at once |
| 2026-10-01 | The UI sends the property types and option order along with each query instead of Rust reading the database doc | A schema edit and the query that follows travel over separate IPC calls, so reading the stored doc could see the schema from before the edit |
| 2026-10-01 | "Edited" is the time of the last update to the row's own doc, read from the update log (compaction keeps it). Renaming a row doesn't count | Titles live in the workspace meta doc, and tracking edits there would write to the meta doc on every keystroke in every page |
| 2026-10-01 | Rows are hidden from the sidebar; the database is a single entry | A 500-row database would bury the rest of the tree. Rows are reached through the database, search and the quick switcher |
| 2026-10-01 | Views are one `Y.Map` each with plain values for filters, sort, hidden and widths; select options are a `Y.Array` of `Y.Map`s | Two people changing the same filter at once is rare and last-writer-wins is fine there, but two people adding options at once is common and both must survive |
| 2026-10-01 | Inline databases are child pages of the page they're in; deleting the block keeps the database | The database has the same rows, views and export whether it's opened inline or as a page. Losing a whole database by deleting one block would be a nasty surprise |
| 2026-10-01 | No virtualized table: rows use `content-visibility: auto`, and cell pickers render outside the rows | 500 rows scroll smoothly without it, and real DOM keeps find-in-page, printing and screen readers working. Containment makes each row a containing block for fixed elements, so popovers can't live inside rows |
| 2026-10-01 | No Markdown import of databases: the database's file is a table, and its folder imports as ordinary pages with name-keyed properties | Rebuilding a schema from frontmatter guesses types. Export is what keeps users free to leave |
| 2026-10-01 | Due dates are an inline `dueDate` node (`date: YYYY-MM-DD`) that only `@` inside a task's first paragraph creates. Markdown writes `@2026-10-05` | An atom can't be half-edited into a wrong date, shows "Tomorrow" instead of a raw date, and stays one plain value for the index and for sync. `@date` is what the plan promised and reads fine in any Markdown editor |
| 2026-10-01 | The Tasks view toggles a task by opening its page doc as another Yjs peer, finding the task item by position and checking its text | It edits the same CRDT the editor uses, so the open page and the index update the normal way, and a concurrent edit can't toggle the wrong task |
| 2026-10-01 | Tasks in templates (and their sub-pages) are left out of the Tasks view; a task checked in the view stays listed until you switch tabs | Template checklists aren't real work. Leaving the row in place makes a misclick easy to undo |
| 2026-10-01 | Daily notes are ordinary pages titled `YYYY-MM-DD` inside one Journal page, newest first. The journal and the daily template are remembered in a `settings` map in the meta doc | Nothing new to learn: they show up in the tree, search and links like any page. Keeping the choices in the meta doc means they'll sync with the workspace in Phase 8 |
| 2026-10-01 | Templates stay in the page tree where they were made, marked with an icon and a banner. Using one copies its whole subtree, renumbering ids and repointing links and inline databases | One place for everything, and a template with an inline database gives each copy its own database instead of sharing the template's |
| 2026-10-01 | `{{title}}` is the title a new page gets (the template's own title with the date filled in), or the current page's title when a template is inserted with `/` | A value that is known when the template is used, so nothing has to be rewritten after the fact. The starter Meeting and Weekly review templates put `{{date}}` in their titles so each copy has its own name |
| 2026-10-01 | The welcome page and starter templates are added only to a workspace with no pages, once (`settings.welcomed`) | Existing notes are never touched, and a second device joining a synced workspace won't add them again. The command palette can still add the starter templates |
| 2026-10-01 | `Ctrl+J` opens today's note | J for journal, and it's free in the editor and in both platforms' webviews |
| 2026-10-01 | A sync frame is the doc name (`workspaceId/docId`) as a varString, then a standard y-protocols message. A client's sync step 1 subscribes it to the doc. Two extra message types: 100 unsubscribe, 101 saved | One socket carries every open doc, stock Yjs encoders still work, and it's the layout Hocuspocus uses. The saved ack gives Phase 8 an honest "synced" indicator |
| 2026-10-01 | The server keeps no docs in memory. A subscribe loads the doc from SQLite to work out what the client is missing; each update is checked, appended to the log and relayed as bytes | Memory stays flat however many docs clients open, which is what a 1 GB VPS needs. Yjs updates commute, so relaying the raw bytes converges |
| 2026-10-01 | A client joins the doc's room before its diff is computed, and each update is relayed right after it is stored, while the database lock is still held | No update can fall between a client's first sync and its live stream, and every subscriber receives updates in the order they were stored |
| 2026-10-01 | Every sync message checks the session and the role with one indexed query. Removing a member and logging out also act on open sockets at once | A role change, removal or logout applies to the very next message, with no cache to invalidate |
| 2026-10-01 | A Viewer's non-empty update is refused with `read-only`; empty sync replies from viewers are ignored silently | Yjs clients always answer the server's step 1, so viewers would otherwise see an error on every connect |
| 2026-10-01 | Session tokens are 32 random bytes, stored only as a BLAKE3 hash, valid 90 days from last use, sent as `Authorization: Bearer`. No cookies | A leaked database holds no working tokens, and a fast hash is enough for random tokens. Without cookies there's no cross-site request or WebSocket hijacking to defend against; a future web client can choose its own scheme |
| 2026-10-01 | Argon2id with default parameters (19 MiB), at most two hashes at a time. Unknown usernames are checked against a dummy hash. 10 wrong passwords for one username in 15 minutes give `429` | Memory stays bounded on a small VPS, timing doesn't reveal which usernames exist, and online guessing is slow |
| 2026-10-01 | Invites are single-use and last 7 days unless told otherwise, and only a hash of the code is stored. The app can invite editors and viewers; the CLI can also invite someone to make an account only. Accepting an invite to a workspace you're already in changes nothing and doesn't use it up | Leaked or forwarded links stop working quickly. Ownership is handed out deliberately, after someone has joined |
| 2026-10-01 | The server has its own SQLite schema, with docs keyed by workspace and doc id. It uses `folio-core` only for attachment files and time helpers | The desktop store has index tables and workspace-free doc ids. Keying by workspace means a doc id can never reach into another workspace |
| 2026-10-01 | Attachment files are shared on disk by hash, but a workspace can only read the ones uploaded to it, and its quota counts only those. Files are written and removed while the database lock is held | Duplicates cost nothing, and a known hash doesn't unlock another workspace's image. Deleting a workspace can't remove a file that someone is uploading to another workspace at the same moment |
| 2026-10-01 | All server settings live in `folio.toml` in the data folder, each overridable by a `FOLIO_*` variable. Backups use `VACUUM INTO` plus a tar.gz of the attachments | One folder holds everything worth backing up. Docker sets variables instead of editing files. `VACUUM INTO` takes a consistent copy while the server keeps running |
| 2026-10-01 | Docker Compose builds the image on the server (a 1 GB VPS needs swap for that); the systemd path uses the static binary CI builds. Publishing a ready-made image waits for the Phase 9 release pipeline | There's no public repository or registry yet. The guide says plainly which path is faster on a small machine |
| 2026-10-01 | The server pings every 30 seconds and closes sockets that stay silent for 75 | A laptop that sleeps or drops off Wi-Fi would otherwise leave its cursor on everyone's screen |
