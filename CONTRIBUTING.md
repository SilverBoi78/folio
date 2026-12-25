# Contributing to Folio

Thanks for helping. Folio's one rule for features is in [PLAN.md](PLAN.md): every feature has to be
useful to most people and learnable in under a minute without docs. Small, focused changes are the
easiest to review.

Start with [docs/architecture.md](docs/architecture.md) for a map of the code.

## Setting up

You need Rust (stable), Node.js 24 or newer, and the Tauri system dependencies:

- **Arch:** `webkit2gtk-4.1`
- **Debian/Ubuntu:** `libwebkit2gtk-4.1-dev libxdo-dev libssl-dev librsvg2-dev`
- **Windows:** WebView2, which ships with Windows 10 and 11

```sh
npm install          # once
npm run dev          # the desktop app with hot reload
npm run dev -w ui    # only the UI, in a browser, with an in-memory MockBackend
```

The browser preview takes a few URL parameters, which the tests use too:

| Parameter | Effect |
|---|---|
| `?blank` | start with an empty workspace instead of the welcome page |
| `?pages=10000` | start with that many generated pages |
| `?blocks=5000` | add a page called *Big page* with that many blocks |
| `?update=1.0.1` | pretend that version is available as an update |
| `?repaired`, `?broken` | show the startup repair notice, or the startup error screen |

To try collaboration on one computer, run the server (see the README), keep `npm run dev` running,
and start a second copy of the app with its own data folder:
`FOLIO_DATA_DIR=/tmp/folio-second ./target/debug/folio-desktop`.

### The Android app

You also need JDK 17 or newer, the Android SDK (platform 37, build-tools 36) and NDK 28, with `ANDROID_HOME`,
`NDK_HOME` and `JAVA_HOME` set.

```sh
rustup target add aarch64-linux-android armv7-linux-androideabi i686-linux-android x86_64-linux-android
npm run tauri android dev                                          # on a connected phone or emulator
npm run tauri android build -- --debug --apk --target aarch64      # an APK to copy to a phone
```

The page inside a debug build can be inspected from `chrome://inspect`. A release build is unsigned unless
`FOLIO_ANDROID_KEYSTORE` and `FOLIO_ANDROID_KEYSTORE_PASSWORD` are set, and an unsigned APK can't be installed.

## Checks

A pull request should pass all of these:

```sh
npm run check && npm test             # UI type check and unit tests
npx playwright install chromium       # once
npm run test:e2e -w ui                # Playwright, including accessibility and performance
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

GitHub runs them on pull requests and on `main`, but only the half a change touches: `ui.yml` for the interface,
`rust.yml` for the crates and the desktop app. A change to the documentation runs nothing. Each takes about three
minutes; the Rust one takes about eight when its cache is gone, which happens after a week without a run.

The slow checks only run when you ask, from the **CI** workflow's *Run workflow* button or with
`gh workflow run ci.yml --ref <branch> -f what=browsers`:

| `what` | Runs |
|---|---|
| `tests` | the same as a pull request, both halves |
| `browsers` | the web app against a real server, in Chromium, Firefox and WebKit |
| `servers` | the static Linux and Windows server binaries and the Docker image |
| `android` | an unsigned APK |
| `installers` | the Linux and Windows installers. Windows minutes count double |
| `everything` | all of it, and the install scripts |

Run `npm run test:web -w ui` yourself after changing the web app or the server: nothing else tests them together.

`cargo test --release -p folio-core --test perf -- --ignored --nocapture` prints timings for a
10,000-page store.

## How code is written here

- **No code comments.** Explanations go in [PLAN.md](PLAN.md) (the decision log), `docs/`, test names
  and commit messages. Compiler directives such as `svelte-ignore` are fine.
- **Match the code around you**: naming, file layout and idioms.
- **Write for people.** Every message a user can see is a plain sentence that says what happened and
  what to do: "the disk is full. Free up some space and try again", not "IO error 28". Rust errors
  that reach the UI go through `Display` impls written that way (`crates/core/src/error.rs`,
  `folio_core::fsutil::describe_io`).
- **Keyboard and screen readers.** Everything must work without a mouse, and nothing may be reachable
  only by hovering. Buttons that show only an icon need an `aria-label`. Click targets are at least
  24px, and 32px for main controls (`--touch-min`). `ui/e2e/accessibility.spec.ts` runs axe on every
  view, so add new dialogs and views to it.
- **Colors come from `ui/src/styles/tokens.css`.** Text uses `--fg` or `--muted`; `--faint` is only
  for placeholders, disabled items and decoration. `ui/e2e/contrast.spec.ts` checks every style,
  theme and accent, so a new token pair belongs in it.
- **Performance budgets** (`ui/e2e/perf.spec.ts`): a 10,000-page workspace is ready in under 2s, and
  no keystroke in a 5,000-block page or a page title takes 100ms. Long lists are virtualized or use
  `content-visibility`.

## Common changes

- **Editor schema** (a new node or mark): describe it in [docs/schema.md](docs/schema.md), then
  regenerate the shared fixtures with `UPDATE_FIXTURES=1 npm test` and
  `UPDATE_FIXTURES=1 cargo test -p folio-core --test golden`.
- **Database tables:** add a numbered file in `crates/core/migrations` and list it in `store.rs`.
  Migrations only ever move forward.
- **What the indexer extracts:** bump `INDEX_VERSION` in `crates/core/src/store.rs`. Every store
  rebuilds its index on the next start.
- **A decision someone might question later:** add a row to the decision log in PLAN.md.

## Making a release

Releases are built by `.github/workflows/release.yml` when a `v*` tag is pushed. Once, before the
first release:

1. Make the update signing key. Keep the private key and its password somewhere safe: if they're lost,
   installed copies of Folio can no longer update themselves.

   ```sh
   npm run tauri signer generate -- -w ~/.tauri/folio.key
   ```

2. In the GitHub repository's **Settings › Secrets and variables › Actions**, add:
   - the secret `TAURI_SIGNING_PRIVATE_KEY`: the contents of `~/.tauri/folio.key`
   - the secret `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`: its password
   - the variable `FOLIO_UPDATE_PUBKEY`: the contents of `~/.tauri/folio.key.pub`

3. Make the Android signing key. **Back up the file and its password somewhere outside GitHub and this
   computer:** without them no installed copy of the Android app can ever be updated, and Google Play enrolls
   this key only once.

   ```sh
   keytool -genkeypair -keystore ~/.tauri/folio-android.jks -storetype PKCS12 -alias folio \
     -keyalg RSA -keysize 4096 -validity 18250 -dname "CN=Folio"
   ```

   Then add the secrets `FOLIO_ANDROID_KEYSTORE_BASE64` (`base64 -w0 ~/.tauri/folio-android.jks`) and
   `FOLIO_ANDROID_KEYSTORE_PASSWORD`.

For each release:

1. Set the new version in `[workspace.package]` in `Cargo.toml` (the app takes its version from
   there), run `cargo check` to update `Cargo.lock`, and commit.
2. Run the CI workflow with `what=browsers` and wait for it to pass. The release workflow builds but doesn't test.
3. Tag and push: `git tag v1.0.0 && git push origin v1.0.0`.
4. The workflow checks that the tag matches the version, builds the Linux (AppImage, .deb) and Windows
   (NSIS) installers, signs them for the updater, builds the static server binaries for x86-64 and
   ARM64, the Windows server, `Folio-android.apk` and `Folio-google-play.aab`, attaches the install scripts from `install/`, and puts everything in
   a **draft** release with `latest.json`.
5. Install the draft's installers on fresh Linux and Windows virtual machines. Check that an older
   version offers the update and installs it.
6. Install the APK on a real phone over the previous version, and check that the notes are still there.
7. Publish the release. Installed copies see it within a day, and publishing also pushes the server
   image to `ghcr.io/<owner>/folio-server` (`.github/workflows/publish-image.yml`).

Google Play is covered in [docs/google-play.md](docs/google-play.md).

The Windows installer isn't Authenticode-signed, so Windows SmartScreen warns about it the first time.

## License

By contributing, you agree that your contributions are licensed under the
[AGPL-3.0-or-later](LICENSE), like the rest of Folio.
