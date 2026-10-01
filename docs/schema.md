# Editor schema

This is the contract between the editor (TipTap, `ui/src/lib/editor/`) and everything else that reads page content: the Rust Markdown serializer (Phase 4), the indexer (Phase 3), and later clients. Names are the ProseMirror node and mark names, which are also the element names inside the Yjs XML fragment.

**Rule:** a change to a node or mark (adding one, renaming one, or changing an attribute) updates this file in the same commit. Renaming or removing something that already exists in saved documents needs a migration.

## Where content lives

Each page is its own Yjs document (id = page id):

| Key | Type | Holds |
|---|---|---|
| `content` | `Y.XmlFragment` | The page body: the nodes below |
| `props` | `Y.Map` | Database-row properties (Phase 5) |

Page titles and icons are **not** in the page doc. They live in the workspace meta doc (`pages` map, see PLAN.md › Data model), so the sidebar can show every title without opening every page.

## Block nodes

| Node | Attributes | Content | Markdown (Phase 4) |
|---|---|---|---|
| `paragraph` | none | inline | plain line |
| `heading` | `level`: 1, 2 or 3 | inline | `#`, `##`, `###` |
| `bulletList` | none | `listItem+` | `- item` |
| `orderedList` | `start`: number (default 1), `type`: string or null | `listItem+` | `1. item` |
| `listItem` | none | `paragraph block*` | |
| `taskList` | none | `taskItem+` | `- [ ] item` |
| `taskItem` | `checked`: boolean | `paragraph block*` | `- [x] item` when checked |
| `blockquote` | none | `block+` | `> text` |
| `codeBlock` | `language`: string or null (highlight.js name or alias; null = plain text) | text only | fenced block with the language |
| `callout` | `icon`: an emoji (default 💡) | `block+` | `> [!NOTE] icon` style callout |
| `horizontalRule` | none | none | `---` |
| `details` | none (open or closed is per viewer, not saved) | `detailsSummary detailsContent` | `<details><summary>` |
| `detailsSummary` | none | inline | |
| `detailsContent` | none | `block+` | |
| `table` | none | `tableRow+` | pipe table (first row is the header) |
| `tableRow` | none | `(tableHeader \| tableCell)*` | |
| `tableHeader` | `colspan`: 1, `rowspan`: 1, `colwidth`: null | `block+` | |
| `tableCell` | `colspan`: 1, `rowspan`: 1, `colwidth`: null | `block+` | |
| `image` | `attachment`: content id (64 hex chars, BLAKE3); `alt`: string | none | `![alt](_attachments/<id>.<ext>)` |

Inline nodes: `text`, and `hardBreak` (Shift+Enter; Markdown: a line ending in two spaces or `<br>`).

Notes:
- `image` stores only the attachment id, never a URL. The URL depends on the device (`attachment://localhost/<id>` on Linux, `http://attachment.localhost/<id>` on Windows, a server URL later). The file is in the app data folder under `attachments/<first 2 chars>/<id>`.
- `codeBlock.language` may hold an alias such as `js` or `yml`. The picker shows it as the full language name (`ui/src/lib/editor/codeBlock.ts`, `canonicalLanguage`).
- Merged table cells (`colspan`/`rowspan` > 1) can't be written as a Markdown pipe table. The serializer falls back to an HTML table for those.

## Marks

| Mark | Attributes | Shortcut | Markdown |
|---|---|---|---|
| `bold` | none | Ctrl+B, `**text**` | `**text**` |
| `italic` | none | Ctrl+I, `*text*` | `*text*` |
| `underline` | none | Ctrl+U | `<u>text</u>` |
| `strike` | none | Ctrl+Shift+S, `~~text~~` | `~~text~~` |
| `code` | none | Ctrl+E, `` `text` `` | `` `text` `` |
| `link` | `href`, `target`, `rel`, `class`, `title` (only `href` is meaningful) | toolbar | `[text](href)` |

## Coming in later phases

These names are reserved so the phases that add them don't collide with anything:
- Phase 3: `pageLink` node (`pageId`), stores the target page's id so renames never break links; `tag` mark (`name`).
- Phase 5: `databaseView` node (`databaseId`, `viewId`) for inline databases.
- Phase 6: `dueDate` inline node (`date`, ISO 8601) inside task items.
