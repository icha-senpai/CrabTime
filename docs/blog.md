# CrabTime Journal

**Studio** is available on Windows and in the browser to configured blog editors. The browser also offers **Home**, a searchable **Archive**, and individual article pages with shareable URLs. Readers get a server-issued identity; editor access requires the bearer for a configured editor identity.

## Editing and publishing

Open a draft to use **Focus**, reading width, text size and **Article details**.
Focus hides the library and side panels; **Exit focus mode** restores them.
Select body text to format it in place. Width, text size and details are
local preferences, not changes to the article. The [Workbench brief](workbench-guide.md)
uses the same editor but has separate, local-only storage.

- The body is one wrapped writing surface. **Enter** splits the paragraph at the caret; Backspace at the start joins it to the previous one. Bulleted and numbered lists and quotes continue on Enter and exit on an empty item. Code lines continue on Enter, including a blank line; choose **Text** to return to prose. Paste can contain multiple paragraphs.
- Studio starts with no post open. Choose **New post** to open a blank editor and create a shared private draft in one click. As soon as creation is confirmed, other editors can open **Untitled draft** in **Library**; there’s no first save step. If Studio shows **Not shared yet**, your text stays in the editor and **Retry sharing** tries to create the same draft.
- The style dropdown in **Editor tools** switches between **Paragraph** and **Heading 1–6**. The buttons beside it apply bulleted list, numbered list, quote, and code styles directly; click an active button again to return to paragraph text. **Insert** (`Ctrl+/`) opens a searchable menu; Enter inserts the first match. It fills an empty block or inserts below your selection instead of replacing your text. **New section** inserts a heading and an empty paragraph, and **Note callout** inserts a quote with a bold “Note:” prefix. At the start of an otherwise empty paragraph, type one to six `#` characters, `-`, `1.`, `>`, or three backticks followed by Space to change the block style as you write. **Blocks** moves, duplicates, or deletes the selected blocks; each action is one undo step.
- Use the **Text color** (`A`) and **Highlight color** (marker) buttons to open the same color picker. Choose a swatch, drag the hue slider and the saturation/brightness square, or type `#RGB` or `#RRGGBB`. **Apply color** affects the selection or the next text you type. **Default text** and **No highlight** reset just that color.
- The format buttons apply bold, italic, underline, strike or highlight to the selection, or set the marks for the next text you type. Hover a button to see its name and shortcut. **Clear**, Undo and Redo work across paragraphs. `Ctrl+B`, `Ctrl+I`, `Ctrl+U`, `Ctrl+Shift+S`, and `Ctrl+Shift+H` toggle the five inline marks. `Ctrl+S` saves privately.
- **Find & replace** (`Ctrl+F`) searches the body without regard to case. Use **Previous** or **Next** (`Shift+Enter` or `Enter` in the find field, `Shift+F3` or `F3` in Studio) to jump to a match. **Replace all** is one undoable action. **Outline** jumps to headings and subheadings. `Ctrl+Left` and `Ctrl+Right` move by word; add Shift to select.
- The indent and outdent controls appear when editing a list; numbered lists count separately at each level. Select text and choose **Link** to add or edit an HTTPS link, or put the caret in an existing link and choose **Remove link**. Ctrl-click (⌘-click on macOS) opens links in the reader or preview.
- Put the caret in a paragraph and choose **Add image** to embed a local PNG, JPEG or WebP up to 2 MiB. This opens the browser or Windows file picker. The file is stored with the article; readers do not contact an image host. Drag an image anywhere across its paragraph, or drag it into another paragraph. Drag its corner handle to resize proportionally. The preview follows the pointer without shifting the text mid-drag; release to reflow the paragraph or press **Esc** to cancel. Text can wrap on both sides of the image and use the full width above and below it. If neither side is wide enough, the text continues beneath the image. Each paragraph can hold one image, so dropping onto a paragraph that already has one won’t replace it. **Image layout** offers **Left**, **Center**, **Right**, size buttons, **Alt text**, and Remove.
- Drag across text to select it, or use Shift with the arrow keys. Right-click selected text for **Cut**, **Copy**, **Paste**, and **Select All** in the editor and note composer. Published articles have **Copy** and **Select All** only. Selection and clipboard shortcuts work within the focused field or article; the clipboard contains plain text. If the browser blocks menu-initiated Paste, use `Ctrl+V` (`⌘V` on macOS) instead.
- **Save private draft** stores the working copy privately. **Preview** shows the post as a reader will see it; only **Publish now** updates the public feed. A draft does not need to be saved separately before publishing. Saving without publishing leaves the previously published version unchanged.
- Choose **Library** in Studio to open a separate, searchable page with the same cards as the public journal. Cards distinguish private drafts, live posts, and posts with unpublished changes. A post with unpublished changes shows the live excerpt, labeled as such. Choose **Back to Studio** to keep working on your current draft; browsing the library does not discard it. Studio, Preview, and **View live** use the same responsive article width and body typography. Word count, block count, and estimated reading time are informational.
- CrabTime does not impose a title length, block count, per-block length, or total document size cap. Titles still need to be single-line, and publishing requires a title and text or an image. Browser memory, SpaceTimeDB transport, and any proxy you deploy can still impose practical limits.
- The server checks the same **2 MiB per image** limit as the picker for full saves, publication and patched blocks. Older documents remain readable. If an older attachment exceeds the limit, replace or remove it before resaving that block or submitting the full document.

### Working in the same draft

- Open the same saved post in Studio on each client. Click **You: …** to set the name shown to other editors for this session. Collaborators stay in the list when they're on a different revision (hollow dot), but Studio only draws carets when their positions are current.
- Once the draft is saved for the first time, Studio saves in short batches. It waits about 200 ms for a pause in typing, or sends progress after about 380 ms of uninterrupted typing if no save is pending. If you pause while a save is in flight, that pause counts toward the next save once Studio has synced the saved version. Autosave still waits for composition, the image picker, and active image interactions. Only **Publish now** changes the public article.
- On the updated module, Studio sends the changed blocks and title, not a full document, when the block count stays the same. The server accepts writes to unchanged blocks even if someone else has already saved a different block. New drafts, publishing, and changes to the block count still use revision-checked snapshots. Older modules use snapshots for every save.
- Library subscribes to draft metadata without downloading the bodies. Opening a draft subscribes to its blocks; collaborators receive only blocks that change, plus a small revision marker. Reconnecting reloads the current block set. If that set can't be assembled into a complete revision, Studio switches that post to full snapshots rather than applying an incomplete draft. Older modules and clients can still use the original draft feed.
- If a block has also changed on the server, Studio tries to merge your edits into the saved draft. This works for common changes within a block: writing in different parts of a paragraph, inserting simultaneously at the same caret (saved text first), or changing text while another editor moves the image. If two edits replace the same text or Studio can't reliably match up reordered or repeated blocks, **Review overlapping edits** keeps your work in Studio and shows the conflict. If the block structure can't be matched safely, the resolution applies to the entire body. Both choices work on the same draft—no separate copies or auto-publishing.

## Upgrading an existing journal

The expanded formatting, removed limits and draft presence require the updated SpaceTimeDB module **and** the rebuilt clients. Existing post data remains readable: the post tables and write reducer keep their signatures. Block saves add a private table that tracks the latest revision of each block, a capability view, and a reducer. The server doesn't store extra copies of the document. A full snapshot save resets the block revision tracking, so edits based on earlier block positions must merge again before saving. **Custom image positions** and **Heading 3–6 and custom text/highlight colors** require a module that recognizes those document fields. Existing left/center/right placements and highlight marks remain readable. Close older editors and upgrade your public reader before publishing with the new formats.

When you are ready to upgrade the shared default journal, use the existing database-owner login and the pinned `$cli` from the [README](../README.md#run-on-windows). Publish **in place**, without deleting data or changing `CRABTIME_BLOG_ADMIN`:

```powershell
cargo build --locked -p crabtime-server --release --target wasm32-unknown-unknown
& $cli publish crabtime-journal --server http://127.0.0.1:3100 `
    --bin-path target/wasm32-unknown-unknown/release/crabtime_server.wasm `
    --delete-data=never --yes=skip-login
```

For a journal already running at another endpoint, use that existing server and database instead. Rebuild the desktop and browser clients with the matching endpoint and `CRABTIME_DATABASE=crabtime-journal`.

## Authorization and data

`CRABTIME_BLOG_ADMIN` is an optional **identity**, not a token. Add separate identities in `CRABTIME_BLOG_EDITORS` (comma-separated) rather than sharing a bearer. If neither is configured, all sessions are readers. Every blog write verifies `ctx.sender()` on the server. The caller-scoped `blog_access` view determines whether Studio is shown; `editor_drafts`, `editor_cursors`, and `editor_names` return rows only to authorized editors. Display names are session labels, not verified identities. The public post table contains only deliberately published snapshots.

The configuration uses [SpaceTimeDB's module environment](https://spacetimedb.com/docs/databases/environment-variables/). With a retained database owner login you can change the administrator using `spacetime publish crabtime-journal --env-only --server http://127.0.0.1:3100` with a new `CRABTIME_BLOG_ADMIN` value supplied in the publishing process's environment.

The desktop takes the matching bearer from `CRABTIME_ADMIN_TOKEN` on first use and stores it in Windows Credential Manager only after the server confirms editor access. Relaunches read the credential scoped to that host and database. An explicit token takes precedence; use `--session-only` with an explicit token to avoid storing it, or `--reader` to ignore both supplied and saved tokens. There is no browser admin login UI, and no credential is baked into either binary.

The database name appears in both window and tab titles. The default desktop and the reader served on port `8080` use `crabtime-journal`. Give an isolated writing preview its own database name and reader port. Relaunching or refreshing never migrates posts between databases.

The new database name leaves the original counter demo intact. For a real deployment, use production authentication, keep a recoverable database-owner credential, and paginate the public feed rather than caching all posts.

## Smoke test

1. Open Windows Studio and a visible browser reader against a [disposable test journal](../README.md#start-an-isolated-journal). Open the reader’s **Archive**.
2. Click **New post** and verify that a second editor can open **Untitled draft** from Library without a manual save. Type a title and two paragraphs, then check that the changes reach the other editor but not the reader. Try splitting and joining a paragraph, formatting a selection, continuing a list with Enter, and exiting the list on a blank item.
3. Choose **Preview**, then **Publish now**. Verify the post appears in the archive without refreshing. Open it, copy its link, and open that link in another tab. Edit it, save privately, and verify the prior public text remains. Publish again and verify the same article URL shows the new version.
4. With an independent reader identity, verify `blog_access` reports no admin access, `editor_drafts` returns no records, direct access to `blog_draft` is denied, and `write_post` is rejected. UI button visibility alone is not an authorization test.
5. Drag across a paragraph and part of the following block. Right-click inside the selection, copy it, and paste where you can verify the selected text. The dashboard and note composer also offer Cut and Paste; a published article stays read-only. In Chrome, check both keyboard paste and the menu with clipboard permission granted.
6. Open a saved draft in several editor sessions. Change different paragraphs before autosave, then change different parts of one paragraph. Verify each edit makes it into the saved draft. Move an image while another editor types in that paragraph. Replace the same word in two sessions to verify the overlap review, and check that both sessions stay in the collaborator list while the conflict is unresolved. Repeat **Add image** in a browser and check that a canceled or invalid file does not change the draft.
7. Close the test clients and press Enter in the test-server terminal to discard the database and remove its temporary files, whether or not the checks passed. For automated tests that need disk persistence across restarts, create a fresh data directory for that run and remove it in teardown after stopping its server. Never use the existing journal’s data directory for a disposable test.

## Validation results

- The Windows MSVC release build opened the live admin dashboard. The editor accepted native text input and displayed heading, bold and italic styles. The desktop trace confirmed saves/publishes, and the demo database contained one published post.
- The WASM release build ran in a visible Chrome for Testing 159.0.8154.107 window with sync and extensions disabled. GPUI selected WebGPU. The reader reported zero drafts and one published post, and the crab emoji rendered in both clients.
- In a separate local database, authenticated HTTP calls and SQL independently verified that a reader cannot invoke the write reducer or query the private draft table; the same reader sees no rows in the editor view. The admin could save privately, publish structured text, privately revise a published post, then republish into the same public row. A stale revision was rejected.
- `cargo test --locked --release --workspace --offline` passed, including document round-trip, invalid-content checks, and merges involving rich text and images.
- In an isolated journal, six Chrome Studio sessions wrote 48 tagged edits to different blocks of one draft. All 48 saved, and all six carets reached the final revision. Two overlapping replacements stayed visible in the collaborator list and were resolved in the same draft. The browser picker rejected a non-image file and saved a PNG. These checks did not include a mixed Windows/browser stress retest or cross-browser coverage.
- With block saves enabled, the same six-paragraph draft retained all tags across 40 browser runs at 0, 50, 150, and 300 ms of added round-trip delay. No disjoint save was rejected. At 300 ms, the median time for all clients to report the final revision fell from 3.80 s with snapshots to 0.80 s with block saves. An in-place upgrade of the isolated module preserved the existing draft; a late patch against a snapshot and an unauthorized reader's patch were both rejected.
- A sustained typing check used two Windows and four Chrome sessions with 150 ms of fixed round-trip delay. Four editors typed into separate paragraphs for about 1.4 s in each trial. Across three trials all 192 tagged inputs persisted. A browser observer's first sampled frame with new text from a Windows writer came about 0.96 s after typing began (median); all six clients reported the final revision about 0.59 s after the last input. The test did not change the autosave timing.
- Repeating the mixed-client check with the shorter continuous-typing interval and block-relative caret mapping put the first sampled frame at 0.55 s (median). All 192 tagged inputs saved in order. The tradeoff was 14 saved revisions instead of 8 per trial, and final revision reporting took 0.70 s after the last input instead of 0.59 s.
- In the 48-block, two-image benchmark, the block feed delivered about 11 KB total to six browser editors for a one-block text edit, down from about 2.56 MB with the full-draft feed. Initial opens still receive the complete draft. Switching drafts and reconnecting after two revisions made while offline both reached the expected current revision.

### Continuous editor recheck

Rebuilt both release targets. In an isolated `crabtime-writing-check` database, Windows input created paragraphs, a bold heading and list items in one focused surface; Enter on an empty list item returned to paragraph text. A visible Chrome reader received the publication without refreshing. SQL confirmed that the heading, list items and inline bold were preserved. Workspace tests also cover splitting and joining at the caret, UTF-16 offsets, and formatting or pasting across paragraphs.

For an isolated build, set `CRABTIME_SPACETIME_URI` and `CRABTIME_DATABASE` when building **both** clients, publish and configure that database separately, and serve its WASM output on a different local port. Without overrides, the clients use `crabtime-journal` on `http://127.0.0.1:3100`.

### Windows admin relaunch recheck

On an isolated database, an explicit admin token opened the dashboard. Closing and reopening without the environment variable restored the same verified admin identity. `--reader` opened as a reader, and a valid non-admin token did not replace the saved administrator. The test credential was removed afterward. No existing journal data or access policy was changed.

### Local editable journal

The local recovery deployment uses `crabtime-journal`. It originally imported two published posts from `crabtime-blog`, keeping their IDs, titles, and rich-text documents. Private drafts were not copied; imported posts received a new publication timestamp.

The local Windows executable and reader at `http://127.0.0.1:8080/` now default to this journal. The journal's owner is also its editor. The desktop saves a verified editor credential in Windows Credential Manager for the specific backend URI and database.

`crabtime-journal` is the only retained CrabTime database on the shared local server. The original `crabtime-blog` and `crabtime-poc` databases were deleted. For testing, start a [disposable journal](../README.md#start-an-isolated-journal) instead of recreating either name.

### Selection and clipboard recheck

In the isolated `crabtime-clipboard-check` database, the Windows editor copied a drag selection spanning a paragraph and bullet with `Ctrl+C`; the right-click menu cut that same text, and `Ctrl+V` inserted it again. Visible Chrome copied a selection from a published article and pasted it into the note composer with `Ctrl+V`. Menu Paste also replaced a note selection when Chrome had clipboard permission. The release workspace tests passed, including the single-line paste and length-limit check. No writes were made to `crabtime-journal` during these checks.
