# Putting Folio on Google Play

Every release has a file made for Google Play, `Folio-google-play.aab`. It has the same version number and signing
key as `Folio-android.apk`, so either can replace the other on a phone without losing notes. This page is the list
of what Google asks for, with the answers.

## Before the first upload

1. **Make a developer account** at [play.google.com/console](https://play.google.com/console). It costs $25 once and
   needs proof of who you are.
2. **Create the app:** name *Folio*, an app and not a game, free.
3. **Hand over the signing key.** Under **Test and release › App integrity › App signing**, choose to use your own
   key, *not* one that Google makes, and follow the steps there to export `~/.tauri/folio-android.jks` (alias
   `folio`). This can be chosen only once. With a key from Google, the app from Play and the one from GitHub couldn't
   replace each other.
4. **Register the app id** `io.github.silverboi78.folio` with that key if the console asks for it. Google is
   extending this to apps installed outside Play as well.
5. **Privacy policy:** Google needs a public web address. [privacy.md](privacy.md) works once this repository is
   public. Until then, put its text on any page anyone can open.

## Closed test

A new personal account must first run a closed test with at least 12 people who stay in it for 14 days in a row. They
join with a link and install Folio from Play. After that, ask for production access in the console.

## App content

| Question | Answer |
|---|---|
| Ads | No |
| Category | Productivity |
| Target age | 18 and over, or 13 and over. Not made for children |
| Content rating | No to everything, except that people can share content with others they invited |
| App access | Everything works without an account, except shared workspaces. Give the reviewer an account on a server (below) |
| Account deletion | In the app: **Settings › Servers and accounts › Manage… › Delete account**. On the web: the same, at the server's address. The privacy policy explains it |
| Government, financial or health app | No |

### An account for the reviewers

Google's reviewers need to get past every sign-in. Make an account just for them on a server that stays up, with a
workspace holding a few example pages, and nothing private:

```sh
folio-server user add reviewer --name "Play reviewer"
```

Give the console the server's address, the username, the password, and these steps: *Tap Pages, tap My Notes, tap Add
a server, enter the address, sign in.*

## Data safety

Folio's makers receive nothing. Google still counts what's sent to a server the person chose as *collected*, so say so:

| Question | Answer |
|---|---|
| Does the app collect or share user data? | Collects, doesn't share |
| Encrypted in transit? | Yes |
| Can people ask for deletion? | Yes |
| Name, User IDs | Collected, optional, for account management and app functionality |
| Photos, Other user-generated content | Collected, optional, for app functionality |
| Everything else | Not collected |

*Optional*, because Folio works fully without a server.

## Permissions

| Permission | Why |
|---|---|
| Camera | Scanning a sign-in code and taking photos for a page |
| Internet | Syncing with servers the person adds |
| Vibration | A short buzz when holding something to drag it |

## Store page

**Short description** (80 characters at most):

> Notes, tasks and simple databases. Works offline, syncs through your own server.

**Full description:**

> Folio is a calm place for your notes. Write pages, put them inside each other, link them together, and keep
> checklists and simple tables.
>
> • Works fully offline, with no account. Your notes are on your phone.
> • Write with headings, checklists, tables, pictures, callouts and links between pages.
> • Today's note is one tap away, and every task in every page shows up in one list.
> • Databases as a table or a board, with filters and sorting.
> • Save text, links and pictures from other apps with Share.
> • Find anything by the words in it.
> • Bring in Markdown folders, Obsidian vaults included, and take everything out again whenever you like.
>
> Want your notes on every device, or to write together? Connect Folio to a server that you or someone you know runs.
> Scan a code to sign in. Everyone's edits come together in real time, and offline changes sync when you're back.
>
> No ads. No tracking. Open source.

**Pictures** are in [design/play](../design/play): the icon (512 × 512), the feature graphic (1024 × 500) and phone
screenshots (1080 × 1920). To make them again after the app's looks change, run `npm run dev -w ui` and, in another
terminal, `node design/play/make.mjs`.

## Every update

Google Play refuses an upload with a version number it has seen, and once a year raises the Android version apps must
target (`targetSdk` in `apps/desktop/src-tauri/gen/android/app/build.gradle.kts`).

1. Make the release as in [CONTRIBUTING.md](../CONTRIBUTING.md).
2. Upload its `Folio-google-play.aab` under **Test and release**, add what's new, and send it for review.
