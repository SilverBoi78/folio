# Editor schema

This is the contract between the editor (TipTap, `ui/src/lib/editor/`) and everything else that reads page content: the indexer (`crates/core/src/extract.rs`), the Markdown and HTML export and import (`crates/core/src/blocks.rs`, `markdown/`, `html.rs`), and later clients. Names are the ProseMirror node and mark names, which are also the element names inside the Yjs XML fragment.

**Rule:** a change to a node or mark (adding one, renaming one, or changing an attribute) updates this file in the same commit. Renaming or removing something that already exists in saved documents needs a migration.

## Where content lives

Each page is its own Yjs document (id = page id):

| Key | Type | Holds |
|---|---|---|
| `content` | `Y.XmlFragment` | The page body: the nodes below |
| `props` | `Y.Map` | Page properties: values are strings, numbers, booleans, null or lists. Markdown frontmatter is imported here and exported from here. On a database row the keys are property ids (see *Databases* below) |

Page titles and icons are **not** in the page doc. They live in the workspace meta doc (`pages` map, see PLAN.md › Data model), so the sidebar can show every title without opening every page.

**Loops in the page tree.** Two people can move pages into each other at the same time (A into B on one device, B into A on another). When the edits merge, the parents form a loop. Readers break it the same way everywhere: in each loop, the page with the smallest id is treated as top-level (its stored `parentId` is ignored); the other pages keep their parents. Nothing is written back, so two devices never fight over the fix, and the next move of that page stores a real parent again. The rule is implemented in `breakCycles` (`ui/src/lib/workspace/pages.ts`) and `break_cycles` (`crates/core/src/extract.rs`), and both are tested against `crates/core/fixtures/tree-cycles.json`.

The workspace meta doc also has a `settings` map for choices that belong to the workspace rather than to one device:

| Key | Value | Used for |
|---|---|---|
| `journalId` | page id | The page daily notes go in. Missing, deleted or in the trash means **Today** makes a new `Journal` page |
| `dailyTemplateId` | page id | The template new daily notes start from; missing means a blank page |
| `welcomed` | `true` | The welcome page and starter templates were added (or the workspace already had pages), so they're never added again |

## Block nodes

| Node | Attributes | Content | Markdown |
|---|---|---|---|
| `paragraph` | none | inline | plain line |
| `heading` | `level`: 1, 2 or 3 | inline | `#`, `##`, `###` |
| `bulletList` | none | `listItem+` | `- item` (`* item` when it directly follows another bullet or task list, so the two stay separate) |
| `orderedList` | `start`: number (default 1), `type`: string or null | `listItem+` | `3. item`, counting from `start` (`1)` after another ordered list) |
| `listItem` | none | `paragraph block*` | |
| `taskList` | none | `taskItem+` | `- [ ] item` |
| `taskItem` | `checked`: boolean | `paragraph block*` | `- [x] item` when checked |
| `blockquote` | none | `block+` | `> text` |
| `codeBlock` | `language`: string or null (highlight.js name or alias; null = plain text) | text only | fenced block with the language; the fence is longer than any run of backticks inside |
| `callout` | `icon`: an emoji (default 💡) | `block+` | `> [!tip] 💡` (Obsidian callout; the type comes from the icon, the icon is the callout's title) |
| `horizontalRule` | none | none | `---` |
| `details` | none (open or closed is per viewer, not saved) | `detailsSummary detailsContent` | `<details>`, `<summary>` with plain text, a blank line, the content, `</details>` |
| `detailsSummary` | none | inline | |
| `detailsContent` | none | `block+` | |
| `table` | none | `tableRow+` | pipe table (the first row is the header); an HTML table when cells are merged or hold anything but paragraphs |
| `tableRow` | none | `(tableHeader \| tableCell)*` | |
| `tableHeader` | `colspan`: 1, `rowspan`: 1, `colwidth`: null | `block+` | |
| `tableCell` | `colspan`: 1, `rowspan`: 1, `colwidth`: null | `block+` | |
| `image` | `attachment`: content id (64 hex chars, BLAKE3); `alt`: string | none | `![alt](../_attachments/<id>.<ext>)`, relative to the page's file |
| `databaseView` | `databaseId`: the database page's id; `viewId`: the view shown first, or null for the first view | none | `![[File name]]`, an embed of the database's file (which holds a table of its rows) |

Inline nodes:

| Node | Attributes | Markdown |
|---|---|---|
| `text` | none | the text |
| `hardBreak` | none (Shift+Enter) | a line ending in `\`; `<br>` in headings and table cells |
| `pageLink` | `pageId`: the target page's id | `[[File name]]` of the target, or `[[Folder/File name]]` when two pages share a file name; `[[target\|Title]]` when the title differs from the file name. A deleted target is written as the text "Deleted page" |
| `dueDate` | `date`: `YYYY-MM-DD` | `@2026-10-05`. Only made by the editor inside the first paragraph of a `taskItem` (typing `@` there). Importing turns `@YYYY-MM-DD` and Obsidian's `📅 YYYY-MM-DD` inside a task's first paragraph into this node; elsewhere they stay text. HTML: `<time class="due" datetime="…">` |

Notes:
- `image` stores only the attachment id, never a URL. The URL depends on the device (`attachment://localhost/<id>` on Linux, `http://attachment.localhost/<id>` on Windows, a server URL later). The file is in the app data folder under `attachments/<first 2 chars>/<id>`.
- `codeBlock.language` may hold an alias such as `js` or `yml`. The picker shows it as the full language name (`ui/src/lib/editor/codeBlock.ts`, `canonicalLanguage`).
- Merged table cells (`colspan`/`rowspan` > 1) can't be written as a Markdown pipe table. The serializer falls back to an HTML table for those.
- `databaseView` is an atom block that shows a database inside a page. The database is its own page (made inside the current one by `/database`), so deleting the block leaves the database in place. `crates/core/fixtures/database-view.ydoc` is written by the editor and read by the Rust tests.
- `dueDate` is an atom that shows the date relative to today ("Tomorrow", "Friday", "Oct 8") and turns amber on the day and red when overdue. The stored value is always the plain date, with no time or time zone. Clicking it opens a calendar to change or remove it.
- `pageLink` is an atom: it stores only `pageId`, never the title. Whoever renders it looks the title and icon up in the workspace meta doc, so renaming or moving the target never breaks a link or leaves an old title behind. A link to a page deleted for good shows as "Deleted page".

## Marks

| Mark | Attributes | Shortcut | Markdown |
|---|---|---|---|
| `bold` | none | Ctrl+B, `**text**` | `**text**` |
| `italic` | none | Ctrl+I, `*text*` | `*text*` |
| `underline` | none | Ctrl+U | `<u>text</u>` |
| `strike` | none | Ctrl+Shift+S, `~~text~~` | `~~text~~` |
| `code` | none | Ctrl+E, `` `text` `` | `` `text` `` |
| `link` | `href`, `target`, `rel`, `class`, `title` (only `href` is meaningful) | toolbar | `[text](href)` |

## Markdown files

The Markdown mirror, the Markdown export and the importer share one format (`crates/core/src/markdown/`, `crates/core/src/layout.rs`):

- **One file per page**, named after its title. Characters that can't be in a file name or a wikilink (`/ \ : | * ? " < > # ^ [ ]`) are replaced or dropped, and Windows device names get a `_`. A page's children go in a folder with the same name next to it: `Projects.md` and `Projects/Alpha.md`. Trashed pages are left out.
- **Name clashes** (case-insensitive, in the same folder) are settled by age: the oldest page keeps the plain name, the next gets `Name (2)`, and so on. `_attachments` (and `index` in HTML exports) is reserved at the top level.
- **Frontmatter** holds `id`, `created` (UTC, ISO 8601), `title` when the file name can't hold the exact title, `icon` when set, then the page's `props` sorted by key.
- **Images** are copied to `_attachments/<id>.<ext>` at the top of the folder.
- **Text is escaped** only where it would otherwise turn into markup (`*`, `[`, `` ` ``, a `#` heading or `-` list at the start of a line, and so on). `#tags` and `snake_case` stay as they are.
- **Empty paragraphs are dropped**: Markdown has no way to write one.

Importing reads the same format plus the common Obsidian extras: `[[target|alias]]` and `[[target#heading]]` links (the alias and heading are dropped), `![[image.png]]` and `![[Note]]` embeds, `[text](Other note.md)` links between files, `> [!type] Title` callouts, `<u>`, `<br>` and `<details>`, and frontmatter lists and aliases. Line breaks inside a paragraph become hard breaks, as Obsidian shows them. Headings below H3 become H3. Links to notes that don't exist, and HTML the editor can't show, stay as visible text (HTML as an `html` code block).

## Tags

Tags are plain text, not a node or mark: `#` followed by letters, digits, `_`, `-` or `/`, containing at least one letter. The `#` must start the text or follow whitespace or one of `( [ { " '`. Text inside `codeBlock` or under the `code` mark never makes a tag, and an inline node (such as `pageLink`) ends one. Tag names are compared in lowercase. The editor only highlights them (a decoration), and the indexer finds them with the same rule, so `ui/src/lib/index/tags.ts` and `scan_tags` in `crates/core/src/extract.rs` must stay identical.

Examples: `#travel`, `#2026-plans`, `#ideas/later` are tags. `#42`, `a#b` and `x.com/#anchor` are not.

## What the indexer reads

`crates/core/src/extract.rs` reads every value in `props` into `props_idx` (as JSON), and walks the `content` fragment and collects, per page: the plain text of every textblock (one line each; page links contribute no text), the `pageLink` targets with the text of the block around them, the tags, and every `taskItem` with its `checked` state, the text of its first paragraph (runs of spaces left by removed nodes collapse to one) and the first `dueDate` in it. `ui/src/lib/index/extract.ts` does the same in TypeScript for the in-memory test backend. `crates/core/fixtures/page.ydoc` is a page built from the real editor schema, and both sides test against `crates/core/fixtures/page.json`. Regenerate the `.ydoc` with `UPDATE_FIXTURES=1 npm test` after changing the schema.

The same fixture is also the Markdown golden test: `crates/core/tests/golden.rs` checks that it serializes to `fixtures/page.md`, and that importing `page.md` gives the same page back. It writes that import to `fixtures/page.imported.ydoc`, and `ui/src/lib/index/extract.test.ts` checks that the editor opens it as exactly the original document. Regenerate both with `UPDATE_FIXTURES=1 cargo test -p folio-core --test golden` after `npm test` has updated the `.ydoc`.

## Databases

A database is a page whose meta entry has `kind: database`. Its rows are its child pages: each row is an ordinary page with its own `content`, and its property values in its `props` map. Rows are left out of the sidebar tree, and the order of rows without a sort is their page order (`order` in the meta doc), which dragging cards on a board changes.

The database page's own doc holds the schema and the views (`ui/src/lib/database/schema.ts`, `crates/core/src/database.rs`):

| Key | Type | Holds |
|---|---|---|
| `schema` | `Y.Map<propertyId, Y.Map>` | One entry per property: `name`, `type`, `order` (a fractional index, the column order everywhere), `options` |
| `schema.*.options` | `Y.Array<Y.Map>` | For `select` and `multiSelect`: `id`, `name`, `color` (`gray`, `blue`, `green`, `amber` or `rose`), in display order |
| `views` | `Y.Array<Y.Map>` | One entry per view: `id`, `name`, `type` (`table` or `board`), `filters`, `sort`, `hidden`, `widths`, `groupBy` |

The row title is the page title and has the reserved property id `title`; it is not in `schema`. Each view's fields are plain values: `filters` is a list of `{ property, op, value }` that must all match, `sort` is `{ property, descending }` or null, `hidden` lists property ids, `widths` maps property ids to column widths in pixels, and `groupBy` is the select property a board groups by.

Row values in `props`, keyed by property id:

| Type | Value | Markdown frontmatter |
|---|---|---|
| `text`, `url` | string | the string |
| `number` | number | the number |
| `select` | an option id | the option's name |
| `multiSelect` | a list of option ids | a list of option names |
| `date` | `YYYY-MM-DD` (anything after the first 10 characters is ignored) | the date |
| `checkbox` | boolean (missing means unchecked) | `true` or `false` |
| `created`, `edited` | nothing stored: the page's `createdAt`, and the time of the last change to the row's own doc | not written |

A value that doesn't fit its property's type (left behind when the type changes, or an option that was deleted) counts as empty everywhere, but stays in the doc, so changing the type back brings it back. Empty values are deleted from `props` rather than stored as null.

**Queries.** Views are filtered and sorted by `database_rows` in `crates/core/src/database.rs`, over the `props_idx` table, so a view never opens its row docs. The UI sends the property types with each query. Text compares ignore case; empty values sort last in both directions; ties keep the page order; dates of `created` and `edited` are compared as days in the user's time zone (`utcOffset`, in minutes). `ui/src/lib/database/query.ts` does the same for the in-memory test backend, and both are tested against `crates/core/fixtures/query.json`.

**Markdown.** A row's file gets its values as frontmatter under the property names, in column order (a name that clashes with `id`, `created`, `title`, `icon` or `template` gets ` (property)` added, and a repeated name gets ` (2)`). The database's own file holds a table of its rows: the name as a wikilink, then one column per property. Importing that folder back gives ordinary pages with name-keyed properties, not a database.

## Tasks

`tasks` in `crates/core/src/index.rs` lists every indexed task item, in document order, with its position among the page's task items (counted the way the indexer walks the page: depth first, so a nested task comes right after its parent). Tasks with no text and no date, and tasks in templates or inside a template's sub-pages, are left out. The Tasks view checks one off by opening the page's doc and setting `checked` on the task item at that position; if the text there no longer matches, it looks for the one task with the same text instead, and gives up if there isn't exactly one.

## Templates and daily notes

A template is a page whose meta entry has `kind: template`. Using one copies the page and every page inside it, so a template can hold sub-pages and inline databases. Copies get new ids, and `pageLink` and `databaseView` nodes that point into the template are pointed at the copies. `{{date}}` (`YYYY-MM-DD`), `{{time}}` (`HH:MM`, 24-hour) and `{{title}}` are filled in, in text and in page titles, ignoring case and spaces inside the braces. For a new page, `{{title}}` is the new page's title (the template's title with `{{date}}` and `{{time}}` filled in); typing `/` and a template's name on an existing page inserts the template's content there and uses that page's title. A daily note uses its own date for `{{date}}`, not today's.

In Markdown a template's file has `template: true` in its frontmatter, and importing a file with it makes a template again. Any other `template` value is an ordinary property.

Daily notes are pages titled `YYYY-MM-DD` directly inside the journal page (`settings.journalId`), newest first. Renaming one takes it out of the calendar.
