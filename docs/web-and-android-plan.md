# Folio on the web and on Android: Build Plan

*Written 2026-12-24. Status: every phase is built. Still open: real phones, a week of daily use, and the steps
only the owner can do at Google. It continues the phases in [PLAN.md](../PLAN.md), which ends at Phase 10.*

## The goal

Someone who hosts a Folio server can open their notes from any browser, or from an app on their
Android phone. Notes stay readable and editable without a connection, and sync when it returns.

The guiding rule still holds: useful to most people, and learnable in under a minute.

## What decides the design

**1. The notes most people have don't sync today.** "My Notes", the workspace everyone starts with,
never leaves the device. Hosting a server and opening it from a phone would show an empty app. Moving
notes to a server comes first (Phase 11), or neither new app is worth much.

**2. The browser can run the same Rust core.** This was the biggest unknown, so it was tried on
2026-12-24 with a throwaway build. `folio-core`, with SQLite and full-text search, compiled to
WebAssembly and ran in a Chromium worker, storing its database in the browser's private file system
(OPFS):

| Measured with 2,000 pages | Result |
|---|---|
| Download size of the core | 875 kB gzipped (2.3 MB unpacked) |
| Open the store again after closing the page | 32 ms, all pages still there |
| Index every page | 0.4 s |
| Full-text search | 3 to 34 ms |
| Save one edit | about 7 ms |

It needed four small changes: a `uuid` feature, a clock that works in browsers, a way to open a store
from an existing connection, and SQLite's rollback journal instead of WAL. Not tried yet: the sync
engine, Firefox, Safari, and several tabs at once.

**3. Tauri builds Android apps from the project we have.** The UI, core, sync engine and most of
`apps/desktop` are reused. Not tried yet: this machine has the Android SDK but not the NDK, which is
needed to compile Rust for Android.

**4. Browsers need a real certificate.** The desktop app trusts a local-network server by its
fingerprint (`#pin=`). Browsers can't do that, so the web app needs a domain or a tunnel that supplies
a certificate. The Android app can use pins like the desktop app does.

## Decisions

| Area | Decision | Why |
|---|---|---|
| Web code | A `WebBackend` running `folio-core` as WebAssembly in a worker | One implementation of search, tasks, databases, import and export. A second one in TypeScript would drift from the first |
| Web hosting | `folio-server` serves the web app from its own binary | Hosting stays one file. The web app and its server are always the same version |
| Web sign-in | An `HttpOnly` cookie, not a token in page storage | A script that gets into the page can't steal the session. Browsers also can't send our `Authorization` header on a WebSocket |
| Shared computers | "Keep my notes on this device" at sign-in, off by default. When it's off, notes stay in memory only | Signing in at a library shouldn't leave notes behind |
| Accounts on the web | One server and one account per address | It is that server's web app. The desktop and Android apps still handle several servers |
| Android app | The same Tauri app, with desktop-only parts switched off | No second codebase |
| Moving notes | Copy or move anything, in any direction: a page, a page with everything inside it, or a whole workspace, between this device and any server | People start offline and add a server later. Nothing should lock them into the first choice |
| Signing in | Username and password, plus links that add a device or set a new password. No Google, GitHub or Discord | Simple for everyone. Those would need every host to register with each company, and Google needs a domain |
| Android releases | A signed APK on GitHub Releases and a Google Play bundle, from one build, one key and one version number | Someone who installed one can update from the other |
| iPhone | The web app, added to the Home Screen. No native app | It needs a Mac and a paid Apple account. Nothing here rules it out later |
| Order | Moving notes, then web, then touch, then Android | The web app already works on phones, so notes are reachable sooner. The touch work helps both |

### Not in this plan
- end-to-end encryption: the server can read synced notes, as today
- notifications, home-screen widgets, a web clipper, public pages
- the Markdown mirror on web and Android, since neither has a folder other programs can watch.
  Export covers it

---

## Phases

Each phase ends with **exit criteria**, as in PLAN.md. Sizes are relative to each other.

### Phase 11: Your notes, wherever you want them (size: M)
**Goal:** notes move freely between this device and any server, and joining a server takes a minute.

*11a. Copy and move*
- [x] **Copy to…** and **Move to…** for a page, a page with everything inside it, or several pages.
  The target is any workspace you can edit, and any page in it
- [x] The same for all of My Notes at once: into a new workspace on a server, or into one you share
- [x] It works in every direction: device to server, server to device, one server to another
- [x] Links between the pages that go along keep working, as do images, databases, tasks and dates.
  Links to pages left behind become plain text, and Folio says how many before it starts
- [x] A copy gets new page ids, so it never mixes with the original. Pages that arrive in a shared
  workspace say who will be able to read them before anything is sent
- [x] Moving puts the original in the trash, so it can be undone. Stopping halfway loses and doubles nothing
- [x] After adding a server for the first time, offer it: "Bring your notes along?" with *All of them*,
  *Let me choose* and *Not now*

*11b. Joining and signing in*
- [x] An invite link opens Folio by itself, and asks only for a name, a username and a password
- [x] **Add a device**: a link and QR code on a device that's signed in, which sign the new one in without
  typing an address or a password. It works once and for 10 minutes
- [x] Forgotten password: the server's owner makes a reset link in the app. No email server needed
- [x] **Settings › Servers and accounts › Devices**: every place you're signed in, last used, sign out
- [x] Change your password and delete your account in the app. Google Play requires the second
- [x] A **People** screen for the server's owner: invite, reset, remove. Today that needs a terminal

**Exit:**
- A 1,000-page My Notes with images moves into a shared workspace and appears complete on a second
  device. Stopping the app halfway and starting it again finishes the move.
- Copying from a server back to the device gives a workspace that works with the server gone.
- Someone who has never seen Folio goes from an invite link to typing in a shared page in under a
  minute.
- Signing out a device from another one closes its connection at once.

**Status (2026-12-24):**
- ✅ Moving: 1,000 pages go from My Notes to a real server and one comes back, readable after signing out
  (`my_notes_move_to_a_server_and_come_back`). A move of 1,500 pages with the server and the app stopped
  partway finishes on the next start, and a second device gets every page once
  (`moving_notes_to_a_server_survives_being_cut_off_halfway`).
- ✅ Signing out a device ends its session, and changing the password disconnects the others
  (`crates/server/tests/people.rs`, `accounts_can_be_managed_from_the_app`).
- ✅ Changed from the plan: a moved page goes to the trash right away instead of after the upload. Until the
  upload is done it is saved in two places on the device, and nobody edits a page that is about to vanish.
- ⏳ `folio://` links on an installed Linux and Windows app. They're registered by the installers.
- ⏳ Someone new goes from an invite link to typing in a shared page in under a minute.

### Phase 12: The web app (size: L)
**Goal:** open your server's address in a browser, sign in, and use Folio.

*12a. Make the core portable*
- [x] `folio-core` builds for `wasm32-unknown-unknown`, checked in CI
- [x] File access behind a small interface, so export can write a `.zip` and import can read one
- [x] `folio-sync`: put the socket, timers and task spawning behind an interface, with today's
  versions for desktop and Android and a browser version. The sync logic stays in one place

*12b. The browser backend*
- [x] `crates/web`: a thin layer that exposes the core and the sync engine to a worker
- [x] `ui/src/lib/backend/WebBackend.ts` and `WebFolio.ts`, implementing `Backend.ts`
- [x] `Backend.ts` gains a list of what a backend can do (mirror, updates, several servers, a private
  workspace), and the UI hides what isn't there instead of showing buttons that fail
- [x] Several tabs: one tab owns the database and the connection, the others go through it. If that
  tab closes, another takes over
- [x] The first sync saves many pages per transaction. One at a time, 2,000 pages took 17 seconds
- [x] Where the browser has no private storage (some private windows), notes stay in memory, and
  Folio says so

*12c. The server*
- [x] Serve the web app at `/`, built into the binary; `web = false` in `folio.toml` turns it off
- [x] Cookie sessions (`HttpOnly`, `Secure`, `SameSite=Strict`) next to today's bearer tokens
- [x] Refuse changes and WebSockets that come from another site's pages (`Origin` check)
- [x] A strict Content-Security-Policy, no framing by other sites, no referrer
- [x] Limit sign-in attempts by address as well as by username, since the sign-in page is now public
- [x] Invite links open the web app and can be accepted there, with "Open in the Folio app" beside it

*12d. A good web citizen*
- [x] Installable, and opens without a connection when notes are kept on the device
- [x] New versions load at the next start, never in the middle of typing
- [x] Ask the browser to keep the storage. Safari deletes it after 7 days of use without a visit unless
  the app is on the Home Screen, so show unsent edits clearly and warn before closing with any
- [x] Signing out deletes everything kept in that browser
- [x] Browsers keep Ctrl+N, Ctrl+T, Ctrl+W and Ctrl+Tab for themselves. Give those commands a second
  shortcut, and show the one that works where you are
- [x] Self-hosting guide: "Reach your notes from anywhere", covering a VPS with a domain (the current
  guide) and a home server through Tailscale, which supplies a certificate and opens no ports

**Exit:**
- The Playwright tests that run against `MockBackend` also run against a real server with
  `WebBackend`, in Chromium, Firefox and WebKit.
- A desktop app and a browser edit the same page; both show each other's typing in under 200 ms, and
  offline edits on both sides merge with nothing lost.
- With three tabs open, closing any of them loses nothing.
- A 10,000-page workspace opens in under 2 seconds on a return visit.
- After signing out, nothing of the notes is left in the browser's storage.

**Status (2026-12-24):**
- ✅ `ui/e2e-web` runs the web app from a real `folio-server` in Chromium and Firefox: signing in, two people
  on one page, several tabs closing in turn, reloading and editing offline, images, exports, imports, being
  signed out from elsewhere, and nothing left in the browser after signing out.
- ✅ Typing shows up for the other person in about 40 ms. The desktop app uses the same engine and server.
- ✅ 10,000 pages: the first download takes 5 s and a return visit opens in 1.5 s in Chromium.
- ✅ Signing in, syncing and reloading work in WebKitGTK 2.54. It can't keep notes on the device, and Folio
  says so. CI runs the full set in Playwright's WebKit.
- ✅ Changed from the plan: closing a tab only asks when notes aren't kept on the device and something hasn't
  been sent. Kept notes are safe either way.
- ⏳ Safari itself, on a Mac and an iPhone.
- ⏳ The Docker image's new web stage has only been written. CI builds it on the next push.
- ⏳ A trusted certificate for a VPS that only has an IP address.

### Phase 13: Comfortable on a phone (size: M)
**Goal:** writing on a phone feels made for it. It helps the web app straight away and Android next.

The layout already fits: a Pixel 7-sized check shows a readable page, a drawer sidebar, and Start and
Settings that reflow. What's missing is touch.
- [x] Touch targets of at least 44 px. Most buttons are 32 px, checkboxes and tab close buttons 24 px
- [x] A toolbar above the keyboard: checklist, heading, list, bold, link, image, undo, indent
- [x] Bottom bar within thumb reach: Start, Search, New, Today. Tabs become a list instead of a strip
- [x] Long-press for page menus, and drag by long-press in the page list and on boards. Blocks move from the
  toolbar instead (see below)
- [x] Menus and pickers open as sheets from the bottom; swipe from the edge opens the sidebar
- [x] No keyboard hints (`Ctrl K`) where there's no keyboard, and texts that say "this device"
- [x] The keyboard never covers the line being typed, or the `/`, `[[` and `@` menus
- [x] The database table scrolls sideways with its first column fixed

**Exit:**
- Playwright runs the main flows with touch at 360 px wide.
- On a real Android phone with Gboard: write a page with headings, a checklist, a link, a tag and a
  photo without fighting autocorrect or the cursor.
- One person who hasn't seen Folio does the same without help.

**Status (2026-12-24):**
- ✅ `ui/e2e/touch.spec.ts` runs the main flows with touch at 360 px: writing with the toolbar alone, links,
  menus above the keyboard, dragging pages and board cards, swipes, the back button, tabs, tables, and the
  size of every button in every view. `ui/e2e-web` signs in and writes on a phone against a real server.
- ✅ A virtual phone (Android 16, Chrome, Gboard): headings, bullets, a checklist, `@`, `/`, `[[`, `#tags`,
  autocorrect, bold in the middle of a word, checkboxes, dragging, the back button and turning the phone.
- ✅ Changed from the plan: blocks inside a page aren't dragged by long-press, because a long press there
  selects text on every phone. *Move, duplicate or delete* in the toolbar does it.
- ✅ Added: the phone's back button closes what's open, then goes back a page. Phase 14 can build on it.
- ⏳ A real Android phone, including adding a photo.
- ⏳ Safari on an iPhone. Its keyboard covers the page instead of shrinking it. Folio handles that, but it
  has only been tried in a simulation.
- ⏳ One person who hasn't seen Folio.

### Phase 14: The Android app (size: M)
**Goal:** install Folio, connect it to your server, and have your notes offline.

*14a. It runs*
- [x] Android NDK and Rust targets, `tauri android init`, Android 8 or later
- [x] Turn off on Android: the updater, the mirror and window themes. Folders are picked with Android's
  own picker, so importing Markdown works on a phone too
- [x] Sign-in tokens encrypted with a key from Android's keystore, not the desktop keychain
- [x] Certificates: Android's trust store for normal servers, today's pins for local ones
- [x] `useHttpsScheme` on from the first release. Changing it later loses what the app has stored
- [x] Keep notes and tokens out of Google's automatic app backup; the server is the backup

*14b. It behaves*
- [x] Back closes the keyboard, then the open menu, then the sidebar, then goes back a page, then leaves the app
- [x] Android stops the app in the background: save on pause, reconnect as soon as it returns
- [x] Space for the status bar, camera cutout, gesture bar and keyboard
- [ ] The same on real phones, since emulators are known to report these differently

*14c. It fits in*
- [x] Scan the **Add a device** code from Phase 11. It carries the server's address and fingerprint, since
  nobody can type 64 characters on a phone
- [x] Share to Folio: text, links, text files and images from other apps go to today's note, a new page or a
  recent page, in any workspace
- [x] Take a photo, or pick one; share a page as text or as a file instead of saving it
- [x] App shortcuts: New page, Today, Search

*14d. It ships*
- [x] One release build makes the APK for GitHub and the bundle for Google Play, with the same signing
  key and version number. The key is ours and handed to Play when enrolling, a choice that can be
  made only once
- [ ] The key is backed up outside GitHub and the computer that made it
- [x] The app's permanent id is `io.github.silverboi78.folio`, confirmed on 2026-12-24. The desktop
  id `net.folio-notes.desktop` has a hyphen, which Android ids can't contain
- [x] The GitHub version tells you when a newer one exists. The Play version leaves updates to Play. The
  notice needs this repository to be public, since phones can't see a private one's releases
- [x] Ready for Play: a [privacy policy](privacy.md), store pictures, and the answers to Google's questions, in
  [google-play.md](google-play.md)
- [ ] A Play developer account, and an account on a server for Google's reviewers
- [ ] New personal Play accounts must first run a closed test with 12 people for 14 days
- [ ] Register the app with Google (see the risks) before its rule reaches direct installs
- [x] User guide: install, connect, share

**Exit:**
- ✅ Airplane mode on: open the app, find a page, edit it, restart the phone. Reconnect: the edit is on
  the desktop. (Done on a virtual phone.)
- ✅ A phone connects to a local-network server by scanning the code, with no domain. (Done on a virtual
  phone, whose camera was shown a picture of the code.)
- ✅ Installing a newer APK over an older one keeps everything.
- A week of daily use on at least two different phones without data loss.

---

## Risks, and when we find out

| Risk | Plan |
|---|---|
| The sync engine is hard to run in a browser. It uses native sockets and timers | First task of 12a, before any UI work. Fallback: a small TypeScript sync client using standard Yjs, which the protocol already allows |
| Safari or Firefox handles browser storage differently | Try the 2,000-page test in both at the start of 12b. Fallback: keep notes in memory there, online only |
| Several tabs corrupt or lock the database | Only one tab ever opens it. Tested by closing tabs at random during edits |
| Typing on Android goes wrong. Phone keyboards rewrite whole words, which editors like ours can mishandle | Test the current editor on a real phone at the start of Phase 13, not at the end |
| The sign-in page is on the public internet | Attempt limits, the device list and password changes ship with or before it. A second factor is the first thing to add after |
| Google requires registered developers. It began on 2026-09-30 for apps from participating stores in a few countries, and is due to widen to all certified devices in 2027. Google's pages don't say clearly when direct APK installs are affected | Register before release. Full registration costs $25 and needs ID. A free account covers up to 50 devices |
| A browser quietly deletes stored notes | The server has everything that was sent. Folio shows what hasn't been sent |

## Decided on 2026-12-24
- The web app works offline, on devices where people choose to keep notes.
- Android comes out on GitHub and is ready for Google Play from the first build.
- Sign-in stays username and password. There is no **Host on this computer** button: the server runs on
  a VPS that may only have an IP address, so 12c has to work out a certificate for that case. Let's
  Encrypt issues certificates for IP addresses, which is the first thing to try.
- Android is tested on an emulator during development, and on a real phone before each release, since
  typing and screen insets differ on real ones.

## Sources
- [Android developer verification](https://developer.android.com/developer-verification) and its
  [guide](https://developer.android.com/developer-verification/guides);
  [Android Developer Console help](https://support.google.com/android-developer-console/answer/16561738?hl=en)
- [SQLite's browser storage options](https://sqlite.org/wasm/doc/trunk/persistence.md) and
  [Notion's experience with several tabs](https://www.notion.com/blog/how-we-sped-up-notion-in-the-browser-with-wasm-sqlite)
- [Browser storage limits and eviction](https://developer.mozilla.org/docs/Web/API/Storage_API/Storage_quotas_and_eviction_criteria)
- [Tauri on background work in Android](https://github.com/orgs/tauri-apps/discussions/14615) and
  [screen insets](https://github.com/tauri-apps/tauri/issues/11475)
- [Tailscale Serve](https://tailscale.com/docs/reference/tailscale-cli/serve)
