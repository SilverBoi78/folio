# Folio user guide

Folio is a notes app. You write pages, put them inside each other, link them together, and keep simple
tables and checklists. Everything is saved on your computer as you type, and it works without an
internet connection. If you want to write together with other people, you can connect Folio to a small
server that one of you runs.

The first time you open Folio, it shows a **Welcome** page. Reading it takes about a minute and covers
most of what's here. This guide is for when you want the details.

Press **Ctrl+/** at any time to see every keyboard shortcut. Press **Ctrl+Shift+P** and type what you
want to do to find any command.

## Pages

- **New page:** **New › Page** next to *Pages* in the sidebar, or **Ctrl+N**. The same menu makes
  databases and pages from your templates.
- **A page inside another page:** hover a page in the sidebar and click its **+**, or use **Add a page
  inside** in its **⋯** menu.
- **Rename:** click the title at the top of the page and type. In the sidebar, double-click a page or
  press **F2**.
- **Icon:** click **Add icon** above the title, or use **Change icon** in the **⋯** menu.
- **Move:** drag pages in the sidebar. Drop on the top or bottom edge of a page to put it before or
  after; drop in the middle to put it inside. The **⋯** menu and **Alt+Shift+arrow keys** do the same
  without a mouse.
- **Delete:** **Move to trash** in the **⋯** menu, or **Delete** in the sidebar. Open **Trash** at the
  bottom of the sidebar to restore a page or delete it for good.

### Tabs, back and forward

Pages open in the current tab. **Alt+←** and **Alt+→**, the arrows above the page or the side buttons
of a mouse go back and forward through what you looked at.

- **Open a page in a new tab:** **Ctrl+click** it in the sidebar, press **Ctrl+Enter** in the page
  finder (**Ctrl+K**), or use **Open in new tab** in its **⋯** menu. A middle click opens it without
  leaving the page you're on.
- **Start page:** **Ctrl+T** opens a new tab with tasks that are due, your recent pages and ways to
  start something new.
- **Switch:** **Ctrl+Tab** and **Ctrl+Shift+Tab** step through the tabs, **Ctrl+1** to **Ctrl+8** go to
  a tab by its number, and **Ctrl+9** goes to the last one. Drag tabs to reorder them.
- **Close:** **Ctrl+W** or a middle click on the tab. **Ctrl+Shift+T** brings back the last one you
  closed.

Folio remembers your open tabs for the next time you start it.

### Finding your way in a long page

A page with two or more headings shows a short line for each heading at the right edge. Point at the
lines to see the headings, and click one to go to it.

### The sidebar

Drag the right edge of the sidebar to change its width, or double-click the edge to reset it.
**Ctrl+\\** hides the sidebar and brings it back.

### The sidebar from the keyboard

Press **Tab** until the page list has focus. Then **↑** and **↓** move between pages, **→** and **←**
open and close a page's subpages, **Enter** opens a page, and typing the first letters of a title
jumps to it. **Shift+F10** opens the **⋯** menu.

## Writing

Type normally. A few shortcuts at the start of a line change the kind of block:

| Type | You get |
|---|---|
| `#`, `##`, `###` and a space | a heading |
| `-` and a space | a bulleted list |
| `1.` and a space | a numbered list |
| `[]` and a space | a checklist |
| `>` and a space | a quote |
| ```` ``` ```` | a code block |
| `---` | a divider |

Type **/** to pick any kind of block from a list: callouts, toggles, tables, images, databases and
templates too. Select text to get a small toolbar for bold, italic, links and the rest.

Hover a block to see its handle on the left: drag it to move the block, or click it for **Move up**,
**Move down**, **Duplicate** and **Delete**. From the keyboard, **Alt+Shift+↑/↓** moves the block your
cursor is in and **Ctrl+Shift+D** duplicates it.

**Images:** paste or drop them into a page. PNG, JPEG, GIF, WebP and AVIF work.

## Links, tags and search

- **Link to a page:** type `[[` and start typing its title. If there's no page with that name yet,
  choose **Create** to make one. Links keep working when the page is renamed or moved.
- **Backlinks:** the bottom of every page lists the pages that link to it.
- **Tags:** type `#` and a word, like `#idea`. The sidebar lists your tags; click one to see only the
  pages that use it. **Ctrl+click** a tag in a page does the same.
- **Go to a page:** **Ctrl+K**, then type part of its title.
- **Search everything:** **Ctrl+Shift+F** searches the text of every page.

## Databases

A database is a page that holds a table of other pages. Each row is a page of its own, with
properties at the top: text, numbers, dates, checkboxes, links and choices from a list.

- **New database:** **New › Database** next to *Pages*, or `/database` inside a page to put one there.
- **Views:** a database can be shown as a **Table** or as a **Board** of cards grouped by a choice
  property. Each view has its own filter and sort.
- **Board:** drag cards between columns, or move them with **Alt+Shift+arrow keys**.

## Tasks, daily notes and templates

- **Tasks:** every checklist item in every page shows up in **Tasks** in the sidebar, grouped by page.
  Check them off there or in the page. Type `@` in a checklist item to give it a due date: *today*,
  *tomorrow*, *friday*, *oct 5* or *in 3 days* all work.
- **Today:** **Ctrl+J**, or **Today** in the sidebar, opens today's note inside a *Journal* page. The
  bar at the top of a daily note steps to the day before or after, and its calendar jumps to any day.
- **Templates:** any page can be a template: **Use as template** in its **⋯** menu. Make new pages from
  it with **New** next to *Pages*, or insert it into a page by typing `/` and its name.
  `{{date}}`, `{{time}}` and `{{title}}` in a template are filled in when it's used. In
  **Settings › Daily notes**, pick a template for your daily notes.

## Sharing with other people

Sharing needs a Folio server. One person runs it (see [self-hosting.md](self-hosting.md)) and invites
the others.

- **Sign in:** click your workspace's name at the top of the sidebar, then **Add a server**. A server
  on your own network gives you an address ending in `#pin=` and a long code: paste all of it. The
  code is the fingerprint of the server's own certificate, so Folio knows it's talking to that
  computer and nothing in between.
- **Use a link:** open the link you were sent and click **Open in Folio**, or paste it into **Use a
  link** in the same menu. Invites, sign-in links for a new device and new-password links all work
  this way.
- **Make a shared workspace:** **New shared workspace** in the same menu.
- **Invite people:** **Share** at the top right. Owners choose whether each person can edit or only
  view, and can remove people.

**My Notes** stays on your computer until you copy or move pages out of it. Each shared workspace is kept separate:
pages, search, tags and tasks don't mix between workspaces.

When someone else is on the same page, you see their cursor with their name, and their initials at
the top of the page. The sidebar lists who's here right now.

**Working offline:** keep writing. Folio saves everything on your computer, and sends your changes when
the connection comes back. If two people changed the same page in the meantime, both sets of changes
are kept. The cloud icon under the workspace name says whether everything has reached the server.

## In a browser

Open your server's address in any browser and sign in with the same account. It's the same Folio, with your
workspaces from that server.

- **Keep my notes on this device** makes it open faster and work offline. Leave it off on a computer that
  isn't yours: nothing is stored there, and signing out or closing the tab leaves nothing behind.
- Browsers keep a few shortcuts for themselves, so use **Alt+N** for a new page, **Alt+T** for a new tab and
  **Alt+W** to close one. **Ctrl+/** lists them all.
- Exports arrive as downloads. The Markdown mirror and *My Notes* are only in the Folio app for computers.
- On an iPhone or iPad, add Folio to the Home Screen if you keep notes on it. Safari deletes what websites
  store after a week without a visit. Anything already sent to the server is safe either way.

## On a phone or tablet

Open your server's address in your phone's browser. Everything above works there too, with these differences:

- **The bar at the bottom** has Start, Search, New, Today and Pages. Hold **New** to pick a template or make
  a database.
- **Pages:** tap **Pages**, or swipe right. Hold a page to see its menu, or hold and drag it to move it. Cards
  on a board move the same way.
- **Writing:** a toolbar sits above the keyboard. **+** adds headings, checklists, tables and images, and
  **T** changes the line you're on. Slide the toolbar sideways for indent, undo and **Move, duplicate or
  delete**. Typing `/`, `[[`, `#` and `@` works as on a computer.
- **Reading:** checkboxes, links and tags work with a tap and don't bring up the keyboard.
- **Closing things:** pull a menu down, tap beside it, or use the phone's back button. When nothing is open,
  back returns to the page you were on before.
- **Tabs:** pages opened in a new tab are in a list behind the number at the top.

## On Android

The Folio app for Android keeps your notes on the phone, so they're all there without a connection. Everything
under **On a phone or tablet** works the same in the app.

- **Install:** download `Folio-android.apk` from the [releases page](../../../releases) on your phone and open it.
  Android asks once whether your browser may install apps. It needs Android 8 or newer.
- **Connect it to your server:** on a device that's signed in, open **Settings › Servers and accounts ›
  Manage… › Add a device**. On the phone, tap **Pages**, then the workspace's name, then **Scan a code**. The code
  works once and for 10 minutes. If you don't have another device, choose **Add a server** and type its address.
- **Save things from other apps:** in any app, tap **Share** and pick **Folio**. Text, links and pictures go to
  today's note, a new page or one of your recent pages.
- **Take a photo:** tap **+** in the writing toolbar, then **Take a photo**.
- **Send a page to someone:** the page's **⋯** menu has **Share as text…**, for a message, and **Share as a
  file…**, which includes the pictures and opens in any browser.
- **Shortcuts:** hold Folio's icon on the home screen for **New page**, **Today** and **Search**. Drag one out to
  give it its own icon.

**Notes that are only in *My Notes* live only on the phone.** Uninstalling Folio or losing the phone loses them.
Copy or move them to a server, or export them, to be safe.

## Moving notes around

**Copy or move pages**, in the workspace menu, works between any two workspaces: from My Notes to a
server, from a server back to My Notes, or from one server to another. For a single page, use **Copy or
move to…** in its **⋯** menu. Folio also offers it right after you add a server.

- Take everything, or pick pages from a list. A page can bring the pages inside it.
- Put them at the top level, inside a page, or in a new workspace.
- **Copy** leaves the originals alone; the copies change separately from then on. **Move** puts the
  originals in the trash, so you can still get them back.
- Links between pages that go together keep working. Links to pages you leave behind become plain
  text. Folio says how many before you start.
- Images, tasks, due dates and databases go along.

You can do this offline. The pages are saved on your computer first and reach the server when there's a
connection, even if Folio is closed in between.

## Your devices and account

**Settings › Servers and accounts › Manage…** shows everything about your account on a server:

- **Add a device** makes a link and a QR code that sign in another device as you, without typing a
  password. It works once and lasts 10 minutes. Anyone who has it can sign in as you, so don't share it.
- **Your devices** lists where you're signed in. Sign out one you lost or no longer use.
- **Change password** signs out your other devices.
- **Delete account** removes your account and the workspaces only you use. If other people depend on
  a workspace you own, make one of them an owner first.
- **People on this server** is there if you run the server: invite someone, make a new-password link
  for someone who forgot theirs, remove people, and choose who else can manage the server.

**Forgot your password?** Ask whoever runs the server for a new-password link.

## Your files

Your notes are never locked inside Folio.

- **Export:** the **⋯** menu of a page exports it as Markdown or HTML; **Settings › Files**
  exports every page. **Ctrl+P** prints a page or saves it as a PDF.
- **Import:** **Settings › Files › Import a Markdown folder**. Obsidian vaults work,
  including their links and images.
- **Markdown mirror:** **Settings › Files › Markdown mirror** keeps a folder of Markdown files up to date as you
  write. The folder can be opened as an Obsidian vault, backed up, or kept in Git. Folio only ever
  changes files it wrote itself.

## Appearance

**Settings** (**Ctrl+,**) has three styles (Graphite, Paper and Soft), dark and light themes or matching
your system, an accent color, the page width and the text size. These are saved on each computer, so
everyone you share with can pick their own.

## Updates

When there's a new version, Folio offers to install it at the bottom right. It checks once a day; turn
that off, or check right away, in **Settings › Updates**. Updates are signed, and Folio refuses one
whose signature doesn't match.

On Android, Folio tells you when a new version is out and downloads it in your browser. Open the download to
install it; your notes stay. If you got Folio from Google Play, updates come from there instead.

## Where your notes are kept

| System | Folder |
|---|---|
| Linux | `~/.local/share/net.folio-notes.desktop` |
| Windows | `%APPDATA%\net.folio-notes.desktop` |
| Android | inside the app, where no other app can read them |

**Settings** shows the exact folder at the bottom. `folio.db` holds your own notes, `accounts/` holds
the copies of shared workspaces, and `attachments/` holds images. To back up, copy the whole folder
while Folio is closed, or use the Markdown mirror.

Sign-in tokens for servers are kept in your system's keychain (GNOME Keyring or KWallet on Linux,
Credential Manager on Windows, Android's keystore on phones), never in a readable file.

What Folio does with your information is in [privacy.md](privacy.md).

## When something goes wrong

- **The camera doesn't start when scanning a code.** Allow it in Android's **Settings › Apps › Folio ›
  Permissions**, or copy the link on the other device and use **Paste a link instead**.
- **Search, backlinks, tags or tasks look out of date.** **Settings › Help › Rebuild the search
  index.** It rebuilds them from your pages and changes nothing else.
- **"Folio repaired your notes".** Folio checks its database every time it starts. If it finds damage
  (usually from a crash or a power cut at the wrong moment), it copies everything it can still read
  into a fresh database and keeps the damaged file next to it, named `…damaged-…`. For a shared
  workspace, anything that had reached the server syncs back.
- **"Folio couldn't open your notes".** The message says why, usually a folder Folio isn't allowed to
  write to or a full disk. Nothing has been deleted; fix the problem and start Folio again.
- **A shared workspace says *Offline*.** Folio keeps trying to reconnect, waiting a little longer each
  time. Your changes are safe on your computer in the meantime.
- **"The notes database is busy. Is Folio open twice?"** Close the other copy of Folio.
