# Changelog

libnevis follows semantic versioning from 0.1.0. Each API change gets an entry here.

## 0.1.5 (2026-12-23)

- GPUI's `Window` has `set_zoom(zoom, cx)` and `zoom()`: everything in the window drawn that many
  times as big, text, icons and spacing alike, the window itself its own size.
- GPUI's cached views (`Entity::cached`) no longer vanish from what a screen reader gets.
- Undo is right after an edit in the middle of a composition (a paste, a dropped file).
- A note's first save writes its links to pasted images also when one is linked twice or another
  is missing: the file kept links to where the images no longer were.
- `Editor::moved_to` keeps in mind what another program wrote to the file before the move, so the
  next save asks.
- A save while text is composed leaves the note unsaved until the composition ends, and
  `is_modified` is true while text is composed.
- A file dropped on a note isn't linked in another one opened while it is copied.
- Files with Windows line breaks keep them; `text()` has "\n" for each. A file with both kinds is
  saved with its first line's.
- A formula nested without end, a Gantt chart of billions of years or thousands of quotes in each
  other no longer crash or freeze the app that shows them.

## 0.1.4 (2026-12-04)

- GPUI's `TextStyle` has `direction: Option<TextDirection>` (`Styled::text_direction`): `Ltr` keeps a code line that starts with Persian left to right; `None` (the default) takes each line's direction from its first strong letter, as before.

## 0.1.3 (2026-12-04)

- `Input` has a right-click menu: Undo, Redo, Cut, Copy, Paste and Select All, each greyed
  out while it cannot run, then the host's own rows (`Input::menu_items`, none by default).
  Shift+F10 and the Menu key open it at the caret (`InputContextMenu`); ↑ ↓ Enter Esc work in
  it under the new `InputMenu` key context (`keys::Scope::InputMenu`). In right-to-left text it
  opens towards the left.
- The note's menu and the input's share one look (`menu.rs`), and both now take the pointer
  for themselves: what lies under them is neither hovered nor clicked.

## 0.1.2 (2026-12-02)

- `Vault::attachments(note) -> Option<vault::Attachments>` (optional, `None` by default): the
  host names the folder of the vault that pasted and dropped files go in
  (`Attachments::new`, or `Attachments::obsidian(root)` for an Obsidian vault). Those files
  are then saved there under a free name a `[[link]]` can hold and linked from the vault's
  root (`![[Attachments/x.png]]`, `[[Attachments/report.pdf]]`), never relative to the note
  or absolute; a file already in the vault is linked from the root too. An unsaved note's
  files kept aside move there on its first save, keeping the alt text or label typed on
  their links, and at a later save if a move failed.
- nevis-core: `obsidian::attachment_folder(root)` (one folder per Obsidian vault, from
  `.obsidian/app.json`'s `attachmentFolderPath`, "/" the root, else `Attachments/`; a value
  that could lead out of the vault or into a hidden folder falls back), `attachments::
  settle_in_vault`, `vault_link`, `wiki_safe`, `wiki_safe_name` and `copy_in_named`.

## 0.1.1 (2026-11-30)

- Right-to-left text truncated in the middle, or clamped to more than one row from the end
  or the start, is measured shaped: no longer cut too early or spilling into a hidden row, and
  no space left beside the "…".
- A URL or path too wide for its row breaks after a "/" or "?", not before one.

## 0.1.0 (2026-11-29)

The first version: nevis's GPUI editor as a library.

- `Editor`: one note's text, drawn and edited, as an `Entity<Editor>` (`Render`, `Focusable`,
  `EventEmitter<Event>`). `Editor::new(path, text, stamp, style, options, window, cx)`;
  `set_style`, `set_options`, `options`, `set_vault`; `text`, `text_now`, `is_modified`,
  `path`, `title`; `save_now`, `save_as_to`, `may_close`, `moved_to`; `select`, `move_to`,
  `go_to_place`, `jump_to_heading`.
- `Event` (`#[non_exhaustive]`): `Edited`, `DirtyChanged`, `SaveRequested`,
  `SaveAsRequested`, `OpenUrl`, `Link`, `Tag`, `Open`, `CloseRequested`, `FocusOut`,
  `AddWord`, `OptionsChanged`, `Scrolled`, `EditAt`, `Tick`. The library opens no URL and no
  other file itself.
- `Style`: `from_palette`, `from_colors`, `Default`, and the `with_*` builders (surface, quiet,
  line, error, warning, success, fonts, text size, line height, radius).
- `Options` (`#[non_exhaustive]`): `Default` plus `with_*` setters and getters; `MenuItem` for
  the right-click menu.
- `Vault` (optional, the `vault` feature): `root`, `listing`, `resolve`, `read`, `backlinks`;
  `Listing` and `Linked`.
- `init`, `bind_default_keys(cx, context)`, `keys::DEFAULT_KEYS`, `keys::DEFAULT_CONTEXT`,
  `keys::HOST_KEYS` (never bound), `keys::KeysError`.
- `Error` (`Io`, `Keys`): fallible functions return it, no panics on input.
- `file::save`, `file::stamp`, `file::rename_noreplace`, `file::move_noreplace`;
  `editor::add_word`; `fonts::load`.
- Cargo features `preview`, `diagrams`, `spell`, `syntax`, `vault` (default, additive) and
  `bench`.
- No globals, no environment reads (outside `bench`), no settings files: checked by
  `tests/host.rs`.
- `examples/embed.rs`: the smallest host.
- `input::Input`, a text input for any host: one line or
  several (`multi_line`, `auto_grow(min_rows, max_rows)`), `submit_on_enter`,
  `keep_on_submit`, `bare`, `label`, `placeholder`, `style`; `set_text`, `text`, `select`,
  `select_all`, `selection`, `cursor`, `collapse_selection`, `replace_range`, `submit`,
  `focus`, `is_focused`, `set_style`, `set_placeholder`. `InputEvent` (`#[non_exhaustive]`):
  `Changed`, `Submit`, `UpAtTop`, `DownAtBottom`, `PastePictures`. Its actions are
  `libnevis::Input…` under the `Input` key context (`keys::Scope::Input`).
  `examples/chat.rs`: a chat box on it.
- `input::Input`: a long line in one-line mode scrolls sideways to keep the caret in view
  (Persian lines too, overflowing to the left); clicks and the IME's window follow it. `Debug`.
- `tooltip`: `TooltipLayer` (one per window: `new`, `set_style`, `set_timing`, `shown`,
  `dismiss`), `Tooltip` (`new`, `keys`, `focus`), `Timing`, and `WithTooltip::with_tooltip`
  (`#[must_use]`): tooltips in an overlay with a show delay, a grace period, focus tooltips,
  Escape and right-to-left placement. A press puts away only the pressed element's tooltip.
- `select`: a selection over many read-only text segments (a chat's messages):
  `SelectableText`, `TextSelection`, `SharedSelection`, `Painted`, `Selection`, `Pos`,
  `Unit`, `Links`, `selected_text`, `word_at`. `TextSelection::release` returns a link's
  target unchecked: hosts check its scheme before opening it.
- Go to Line (the `libnevis::GoToLine` action, Ctrl+I): a one-line bar above the note taking "line" or
  "line:column" in Latin, Persian or Arabic-Indic digits; `Editor::go_to_centred`. Escape
  puts the caret, the scroll and the rendered view back; focus leaving it closes it.
- `keys::shortcut_text`: key bindings as people type them ("Ctrl+W"), for tooltips.
- Faster long paragraphs (vendored patches, vendor/PATCHES.md): cosmic-text looks only at the
  attribute spans each word overlaps, and GPUI wraps a paragraph in linear time (a 1 MB
  one-paragraph note opened in 9 to 11 s before).
- `history::History`: undo and redo grouped by `Intent` (typing, Backspace, Delete, or one step each),
  bounded by `MAX_STEPS` (1000) and `MAX_BYTES` (64 MB); `mark_saved` and `is_modified`.
- `autoscroll::Autoscroll`: scrolling while a drag selection is held past the view's edge.
- `caret`: `Caret` (blinking, paused while typing) and `CaretBlink` (`from_desktop`,
  `try_from_desktop`: the desktop's blink settings, clamped to 100 to 2500 ms).
- `scrollbar`: `vertical`, `Scrollbar::color`, `ScrollbarHandle`, `WIDTH`.
- `a11y::TextRuns`: the text a screen reader reads (`new`, `from_rope`, `push`,
  `with_bounds`, `byte_offset`), up to `FULL_TEXT_LIMIT`.
- `words`: `next_end`, `prev_start`, and double-click words with `around`, `around_glyph`
  and `around_hit` (Unicode word bounds; a Persian word with a zero-width non-joiner is one
  word).
- `bidi`: `Row`, `wrapped_rows`, `cluster_starts`, `index_for_x_in`, `selected_spans`,
  `align_offset`, `first_strong_rtl`, `strong_dir`.
- `keys::shortcut_aria`; `theme::focus_ring` and `theme::focus_button`.
- Editing: brackets and quotes close themselves, Enter between a pair opens an indented
  line, Tab renumbers ordered lists; find and replace takes whole words (Unicode),
  `$1`-style groups and Find in Selection (Alt+L).
- Truncated right-to-left text (`.truncate()`) keeps as much as fits, cut between graphemes,
  with the ellipsis at its left (vendored patches, vendor/PATCHES.md).
- Live Preview tables fill the text column; a right-to-left table runs right to left, and
  long cells wrap within their column.

- `pub use nevis_core`: the core crate whose types the API uses (`Style::from_palette`'s
  palette, `file::Stamp`), so a host needs no dependency of its own on it.
- The editor's inner modules (`blocks`, `lines`, `markdown`, `rendered`, `syntax`, `aids`,
  `gutter`, `clock`, `bench`, `diagrams`) stay public for nevis's own app but are hidden from
  the docs: they are not part of the stable API and may change in any version.
