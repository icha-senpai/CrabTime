# CrabTime Journal

The **Writing dashboard** is available to the configured blog admin. **Read blog** is available to any authenticated identity. A browser visitor gets a server-issued reader identity; the desktop gets admin access only when given the bearer for the configured identity.

## Editing and publishing

- The body is one wrapped writing surface. **Enter** splits the paragraph at the caret; Backspace at the start of a paragraph joins it to the previous one. A bullet or quote continues on Enter, and Enter on an empty bullet or quote exits that format. Paste can contain multiple paragraphs.
- The toolbar shows the current paragraph style and inline marks. Choose **Heading**, **List**, or **Quote** to format the paragraphs touched by the selection. **Bold** and **Italic** change selected text, or set the marks for what you type next. **Clear formatting**, **Undo**, and **Redo** work across the body. `Ctrl+B`, `Ctrl+I`, and `Ctrl+S` are shortcuts for bold, italic, and saving a private draft.
- Drag across text to select it, or use Shift with the arrow keys. Right-click selected text for **Cut**, **Copy**, **Paste**, and **Select All** in the editor and note composer. Published articles have **Copy** and **Select All** only. Selection and clipboard shortcuts work within the focused field or article; the clipboard contains plain text. If the browser blocks menu-initiated Paste, use `Ctrl+V` (`⌘V` on macOS) instead.
- **Save draft** stores the working copy privately. **Publish** copies the current edit to the public feed, even if you have not separately saved it. To update a published post, open its saved draft, edit it, and publish again. Saving without publishing leaves the previously published version unchanged.
- A stale draft revision is rejected rather than overwriting newer work. Use **Discard local edits** to return to the saved revision. Save or discard before switching to another draft.
- This is a small rich-text editor, not a Tiptap clone. There are no embedded images, link editing, nested lists, or collaboration cursors. The existing document format and draft revision checks are unchanged.

## Authorization and data

`CRABTIME_BLOG_ADMIN` is an optional **identity**, not a token. If it is absent, all sessions are readers. Every blog write verifies `ctx.sender()` on the server. The caller-scoped `blog_access` view determines whether the dashboard is shown, and the caller-scoped `editor_drafts` view returns rows only to that same identity. A private base table stores drafts; the public table contains only deliberately published snapshots. Changing the public client cannot grant editor access.

The configuration uses [SpaceTimeDB's module environment](https://spacetimedb.com/docs/databases/environment-variables/). With a retained database owner login you can change the administrator using `spacetime publish crabtime-blog --env-only --server http://127.0.0.1:3000` with a new `CRABTIME_BLOG_ADMIN` value supplied in the publishing process's environment.

The desktop takes the matching bearer from `CRABTIME_ADMIN_TOKEN` on first use, and stores it in Windows Credential Manager only after the server confirms admin access. Relaunches read the credential scoped to that host and database. An explicit token takes precedence; `--reader` ignores both. This cannot recover an older bearer that was never saved. There is no browser admin login UI, and no credential is baked into either binary.

The database name appears in both window and tab titles. The default desktop and the reader served on port `8080` use `crabtime-journal`. Give an isolated writing preview its own database name and reader port. Relaunching or refreshing never migrates posts between databases.

The new database name leaves the original counter demo intact. For a real deployment, use production authentication, keep a recoverable database-owner credential, and paginate the public feed rather than caching all posts.

## Smoke test

1. Open the Windows dashboard and a visible Chrome reader using the [README commands](../README.md#run-on-windows).
2. Type a title and two paragraphs in the same writing surface. Put the caret in the middle of a paragraph and press Enter, then Backspace at the start of the new paragraph to join them again. Try formatting a selection, continuing a list with Enter, and exiting the list with Enter on a blank item. Save the draft and verify it appears in the dashboard but not in the reader.
3. Publish, then verify Chrome shows the formatted post without refreshing. Edit it, save privately, and verify the prior public text remains. Publish again and verify Chrome updates the existing post instead of showing a duplicate.
4. With an independent reader identity, verify `blog_access` reports no admin access, `editor_drafts` returns no records, direct access to `blog_draft` is denied, and `write_post` is rejected. UI button visibility alone is not an authorization test.
5. Drag across a paragraph and part of the following block. Right-click inside the selection, copy it, and paste where you can verify the selected text. The dashboard and note composer also offer Cut and Paste; a published article stays read-only. In Chrome, check both keyboard paste and the menu with clipboard permission granted.

## Validation results

- The Windows MSVC release build opened the live admin dashboard. The editor accepted native text input and displayed heading, bold and italic styles. The desktop trace confirmed saves/publishes, and the demo database contained one published post.
- The WASM release build ran in a visible Chrome for Testing 159.0.8154.107 window with sync and extensions disabled. GPUI selected WebGPU. The reader reported zero drafts and one published post, and the crab emoji rendered in both clients.
- In a separate local database, authenticated HTTP calls and SQL independently verified that a reader cannot invoke the write reducer or query the private draft table; the same reader sees no rows in the editor view. The admin could save privately, publish structured text, privately revise a published post, then republish into the same public row. A stale revision was rejected.
- `cargo test --locked --release --workspace` passed, including rich-text document round-trip and invalid-content checks. OS IME behavior, cross-browser coverage, accessibility with assistive technology, and collaborative editing were not tested.

### Continuous editor recheck

Rebuilt both release targets. In an isolated `crabtime-writing-check` database, Windows input created paragraphs, a bold heading and list items in one focused surface; Enter on an empty list item returned to paragraph text. A visible Chrome reader received the publication without refreshing. SQL confirmed that the heading, list items and inline bold were preserved. Workspace tests also cover splitting and joining at the caret, UTF-16 offsets, and formatting or pasting across paragraphs.

For an isolated build, set `CRABTIME_SPACETIME_URI` and `CRABTIME_DATABASE` when building **both** clients, publish and configure that database separately, and serve its WASM output on a different local port. Without overrides, the clients use `crabtime-journal` on `http://127.0.0.1:3100`.

### Windows admin relaunch recheck

On an isolated database, an explicit admin token opened the dashboard. Closing and reopening without the environment variable restored the same verified admin identity. `--reader` opened as a reader, and a valid non-admin token did not replace the saved administrator. The test credential was removed afterward. No existing journal data or access policy was changed.

### Local editable journal

The local recovery deployment uses `crabtime-journal`. It contains a verified copy of the two published posts from `crabtime-blog`, keeping their IDs, titles and rich-text documents. The originals and the separate `crabtime-writing-check` database were left intact. Private drafts were not copied; imported posts have a new publication timestamp.

The local Windows executable and reader at `http://127.0.0.1:8080/` now default to this journal. The journal's owner is also its editor. The desktop saves a verified editor credential in Windows Credential Manager for the specific backend URI and database.

The original `crabtime-blog` and `crabtime-poc` databases are also on the shared
server under their existing names. The old `target/crabtime-db` data folder and
the historical test databases were removed. To use either retained database,
set `CRABTIME_DATABASE` without changing the shared server URI.

### Selection and clipboard recheck

In the isolated `crabtime-clipboard-check` database, the Windows editor copied a drag selection spanning a paragraph and bullet with `Ctrl+C`; the right-click menu cut that same text, and `Ctrl+V` inserted it again. Visible Chrome copied a selection from a published article and pasted it into the note composer with `Ctrl+V`. Menu Paste also replaced a note selection when Chrome had clipboard permission. The release workspace tests passed, including the single-line paste and length-limit check. No writes were made to `crabtime-journal` during these checks.
