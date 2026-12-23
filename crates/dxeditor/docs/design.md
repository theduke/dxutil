# Rust editor design

`dxeditor` edits component documents in Rust. The platform-neutral engine operates
on the existing `ComponentDocumentV2` block schema; the browser adapter owns the
contenteditable DOM through `web-sys`. Dioxus renders the host, contextual surfaces,
and application islands. There is no JavaScript editing engine or message bridge.

## Profiles and persisted formats

All browser editors use the same engine:

- `ComponentEditor` uses the block-document catalog or the restricted graph-node catalog.
  Its public handle invokes Rust commands directly. The stored
  `semantic.block-document` v2 document shape is unchanged.
- `Editor` and `MarkdownEditor` decode the selected standard document format and
  project it through `engine::markdown_blocks` to block containers. Saving reverses
  that transform and uses the existing format codec. Markdown remains a string.
  Opaque Markdown source survives neighboring edits. Inline paragraph images split
  into before/image/after blocks; images inside inline-only table cells are inert
  opaque atoms and restore their exact standard node on save.
- `profiles::composer::ComposerEditor` maps text/chip segments to paragraph blocks
  and chip atoms. Its `ComposerValue`, chip payloads and host events remain compatible.

The notes transform preserves original codec identities. A namespaced metadata
sidecar stores shallow list/quote/paragraph/row shells that flattening would
otherwise discard. The inverse uses current edited inline content, restores the
shell identities, and removes the sidecar. Source metadata is retained, including
an existing value under the sidecar key.

The full editing UI targets browser wasm32 builds. Native builds render block
documents with the Rust read-only renderer and an editing notice, while notes and
composer use textarea fallbacks. The engine itself compiles and tests natively.

## Module ownership

| Module | Responsibility |
| --- | --- |
| `engine/model`, `selection`, `schema`, `profile` | Block lookup, inline units, selections and catalog/profile capabilities |
| `engine/transaction`, `history`, `identity` | Invertible block operations, bounded grouped history, UUIDv7 repair and copied-island identity rekeying |
| `engine/text`, `commands` | Text, block, table, media and island commands |
| `engine/keymap`, `input_types`, `input_rules`, `suggestion` | Shortcut precedence, beforeinput translation, Markdown rules, cancellable trigger state |
| `engine/containers`, `commands/containers` | Columns and tabs: rules, repair, borders and commands |
| `engine/clipboard`, `html`, `markdown_blocks` | Clipboard envelopes, safe HTML, TSV and persisted Markdown projection |
| `engine/ui_state` | Platform-neutral contextual state |
| `dom` | Keyed rendering, DOM/model mapping, selection, input/composition, clipboard/drop, geometry, media and island adoption |
| `ui` | Dioxus format/link/block/table/image/entity surfaces and pure placement math |
| `component_editor`, `component`, `profiles/composer` | Public components, controlled values, host callbacks and lifecycle |
| `islands`, `fallback`, `render_v2` | Dioxus island roots, native fallback and retained read-only rendering |

Engine modules do not import Dioxus, web-sys, js-sys or wasm-bindgen. The browser
boundary is `EngineInput`/`Command` in and `EngineOutput` out. Host providers run as
Rust futures, with generation checks discarding stale suggestion and preview
responses. Public host events are direct Rust values, without protocol sessions.

## Transactions and host updates

Commands produce invertible operations over blocks or their content. History
stores operations, rather than full document snapshots. Adjacent typing and
deleting transactions group within the configured window; structural commands and
input rules retain separate undo entries. Identity repair and caret-safe
normalization belong to the same transaction. Transient upload attributes and
collapsed state stay outside persisted snapshots.

Every local document change validates and synchronously emits `ComponentChange`
with the document, revision and dirty block IDs. Invalid changes remain live but
call `on_invalid_change` instead of reporting a valid save. No extra change is
emitted on blur or unmount. `snapshot_document` reads live Rust state immediately.
An indexed block lookup avoids scanning the document during ordinary typing.
Text-only changes can reuse a previously validated structure when their exact
operation preserves its schema and limits; other changes run full validation.
The host still receives one owned document snapshot for every valid change.
Controlled external revisions acknowledge matching local state, replace clean
state, or report a conflict when pending local edits differ. Explicit replacement
uses `Reset` or `Preserve` history and emits no local change. `Preserve` folds the
external replacement into the preceding history entry, so undo/redo stays valid
even when block identities or structure change; `Reset` clears history.

Handles become inert on unmount. The browser adapter releases listeners,
observers and adopted roots when destroyed. Browser callbacks restore the captured
Dioxus runtime and component scope before publishing signals or spawning tasks.

## Browser input, rendering and selection

The adapter handles cancellable beforeinput events as engine commands. Native
composition remains in the active inline container: no rendering touches that
container until composition ends. Read-back computes a changed text interval,
preserves surrounding marks/atoms, and commits one edit. Target ranges support
replacement text and browser word/line deletes. A MutationObserver reconciles
unexpected simple text edits and restores unsupported DOM mutations.

Model offsets count Unicode scalars and inline atoms; DOM offsets are UTF-16.
Conversion is confined to `dom/mapping`. Grapheme-aware deletion uses Unicode
segmentation. Text, whole-block, atomic-node and rectangular-cell selections share
one model selection type. DOM selection writes avoid echoes; non-text selections
use `data-selected` styling.

Blocks reconcile by stable UID. An unchanged inline mark structure can update its
text node directly. Empty containers have a caret anchor, and inline atoms have
zero-width boundary anchors. The adapter owns the editable subtree; Dioxus never
renders editable text into it.
Collapsed carets at text-node ends use an equivalent parent boundary, preserving
the native range during text updates and avoiding redundant selection writes.
When that boundary has no browser rectangle, geometry measures an equivalent
detached text-node range without moving the native selection. Empty containers
fall back to their block rectangle.

Dioxus roots park outside the editable subtree and are adopted into island
placeholders. Roots already in place are left untouched so focused inputs and
open dialogs survive attribute saves. Removed island state has a 250 ms grace
period for moves/undo. Islands isolate their input from the outer editor.

Built-in and application islands are declared the same way: a `ComponentSpec` with
an `IslandSpec`. An application adds its own kind with
`EditorCatalog::register_block` and registers a renderer for it in
`IslandRegistry`:

```rust
let spec = ComponentSpec::island(
    "chart",
    "Chart",
    IslandSpec::default().identity(IslandIdentity::Owned("series/*/uid".into())),
)
.attribute("series", AttributeSpec::required(AttributeType::Array))
.insert(BlockInsert::new("bar", entry).attributes(attrs));
let mut catalog = EditorCatalog::block_document();
catalog.register_block(spec)?;
```

- Attributes are validated on load and on every change; undeclared ones are refused.
- `identities` name by exact path what a copy must not share with its original.
  Only UUIDs at these paths are replaced. Strings elsewhere in the same island
  that equal one of them follow, as references. An attribute merely named `id`,
  such as a query parameter, is never touched. `IslandIdentity::Block` is for a
  repetition of the block's own identity and `IslandIdentity::Nodes` for embedded
  component nodes. Nodes of standard documents may have names that are no UUIDs;
  a copy gets new ones, without a search for references.
- `ComponentSpec::inserts` are slash menu entries with initial attributes, so one
  kind can offer several. Kinds that take children can also start with some. An
  entry that would insert an invalid block is refused when it is registered.
  Icons are built-in names or `path:` followed by SVG path data. An open editor
  follows the entries of its `catalog` as long as the kinds stay the same; new
  names of kinds wait for the next editor.
- `ClipboardPolicy::TextOnly` copies an island as text. Otherwise editors whose
  catalogs admit the same documents exchange it unchanged; labels and insert
  entries may differ. `plain_text` is what other applications get.
- `EditorCatalog::update_block` adjusts a built-in kind: the insert entries of any
  block, and everything about an island. The content of `unsupported` is opaque to
  a block document, so an application that keeps identities there declares them.
- `component_version` keeps incompatible versions of a kind apart in the clipboard:
  editors with different versions exchange HTML or text instead. Raise it when
  the shape *inside* an object or array attribute changes incompatibly, which the
  attribute declarations cannot show. Nodes do not record it, so it does not
  protect stored documents.
- `identity::rekey`, `clipboard::encode_internal_clipboard` and the like know the
  built-in kinds only. Their counterparts `rekey_in`, `encode_slice` and so on
  take the catalog.

### Columns and tabs

An application registers containers that arrange blocks, parts first:

```rust
catalog.register_block(
    ComponentSpec::part("column", "Column")
        .attribute("width", AttributeSpec::optional(AttributeType::Number)),
)?;
catalog.register_block(
    ComponentSpec::container("columns", "Columns", ContainerSpec::columns("column"))
        .insert(BlockInsert::new("two", entry)),
)?;
```

- A container is a block whose children are only its parts; a part is a block with
  ordinary blocks as children. Neither has text of its own. `width` is a column's
  share relative to its siblings, `label` the name of a tab. The names of the
  kinds are the application's; the built-in catalogs have none.
- `validate_component_document` refuses what breaks the rules (`invalid_container`):
  a wrong number of parts, a part elsewhere, a container inside one of its own
  kind at any depth. The engine repairs a document it opens and after every
  change, in the same undo step. Repair never drops a block; a container that
  must go leaves its blocks, and the names people gave its tabs as level 3
  headings. "Tab", "Tab 2" and the declared default are no such names. What repair
  adds needs defaults, so registration refuses parts and containers with a
  required attribute that has none.
- Repair gives the paragraphs and parts it adds new identities and does not report
  them. Two people who open the same broken document get different ones, and a
  merge can keep both. An application that merges documents repairs them itself
  first, with identities derived from the document.
- The border of a part is a wall for editing. Backspace, Delete, Enter, Tab and
  joins never act across it, and a text selection that crosses it becomes one of
  blocks (`respect_borders`). What moves blocks on purpose crosses it: dragging,
  moving up and down, the menus. Arrow keys follow reading order.
- What a selection passes over in hidden tabs is not part of it, unless the whole
  container is: the selection ends at the container itself or outside of it
  (`blocks_between`). Nobody would see that it is about to go.
- An input method writes into the document by itself, at a caret. So a selection
  it could not replace, of blocks or across blocks, is removed before it starts.
- A document that arrives while someone composes waits for the end. It is applied
  before the composed text, which then goes to its place in the new one. Where
  both changed the same words, both stay, the composed ones behind. What others
  changed is found word by word (`engine/changes.rs`), so that text composed
  between two of their changes stays there. The same edit on both sides is made
  once. If the block is gone, so is the text.
  A table column has no identity and is found by what its cells hold
  (`tables::column_after`). A line of the composer keeps its identity as long as
  the lines before or behind it stay.
- Which tab is open is view state in the engine, not content. Whatever puts the
  caret in a hidden tab, undo or a link for example, opens it (`reveal`).
  Changes from the host do not; they would take a reader away from the text.
  The same tab stays open even if others are put before it. Alt+PageDown and
  Alt+PageUp switch tabs from within the text. A click on a tab leaves the focus
  there, unless the text of that container was being written.
- `ContainerCommand` holds all commands. Blocks dropped at the side of a block
  make columns (`BlockPlacement::Left`, `Right`); on the left that zone begins
  beyond the controls of the blocks at the edge of the document or part. With
  several kinds of columns, new ones are of the kind whose name sorts first.
- Columns stand side by side from a width of 560 px of their container, not of the
  window. Below that they are stacked, and nothing is dropped at the side.
- `dom/hit` finds the block at a point. Side by side, blocks share their height, so
  it looks for the part first. A part gets half the gap to its neighbour.
- Containers are copied whole within the editor. Other applications, and
  places that render without the browser, get their blocks one after another.

Clipboard copy writes the validated internal envelope, HTML and plain text. File
clipboard data creates upload placeholders and host requests. Textual paste
prefers validated internal data, then safe parsed HTML and TSV/Markdown/plain text.
Internal pasted identities are refreshed. Tables keep widths in the
model; rectangular paste and structural actions form one undoable transaction.

## Contextual UI and accessibility

One `EditorUiState` feeds Dioxus surfaces inside the overlay container. DOM
geometry converts client rectangles into wrapper-local coordinates, including
independent X/Y scale factors and visual-viewport bounds. Pure placement math
flips, shifts and clamps surfaces. Mobile suggestion lists use a bottom sheet.

The editable root has a label, `role=textbox`, and `aria-multiline`. Suggestions
use listbox/option roles and `aria-activedescendant`, retaining editor focus.
Checkboxes and disclosure buttons keep native semantics. Controls have accessible
names, visible focus and touch-sized targets. Status/errors use a polite live
region. Read-only mode disables mutations.
Tab indents in a document of blocks. To leave the editor, press Escape and then
Tab or Shift+Tab; the description of the editable root says so. The focus goes to
an empty element at that edge of the editor, and the browser moves on from there.
An Escape that closes a menu does not count, and any other key or a click takes it
back.
Toolbars use roving tabindex and arrow-key navigation. Focus in the editor's own
contextual surfaces retains its selection; adopted islands keep independent focus.
Dynamic search and URL fields receive explicit focus when mounted.

## Validation

Run from the workspace root, using the Nix `ui` devshell when Nix is available:

```sh
make install-js
make test-editor-native test-editor-wasm test-editor-e2e
make check-wasm check-desktop
cargo fmt --all
```

The wasm target runs `wasm-bindgen-test` with headless Chromium/chromedriver. Its
runner currently rejects Cargo's forwarded `--quiet`, so only that target omits
the flag and retains short compiler diagnostics. Native tests cover engine
commands, history, Markdown fidelity, clipboard policy and positioning.

`dxeditor_harness` mounts the real public components at `/blocks`, `/graph-node`,
`/notes`, `/composer`, `/islands` and `/perf`. Playwright projects cover Chromium,
Firefox and WebKit. Test-only scripts exercise browser input, clipboard,
composition through CDP, contextual surfaces, adopted islands and axe checks.
Performance cases attach mount and 30-keystroke p95 measurements for 2k/10k blocks
with 50 islands. Test scripts and generated wasm binding glue are distinct from
editor implementation code.

CI uploads browser reports, traces, and screenshots as the
`editor-browser-results` artifact. Local reports live under `e2e/test-results/`
and `e2e/playwright-report/`; record any additional device-specific limitations
with the change that introduces or verifies them.

## Deliberate limitations and device follow-up

The approved feature cuts are the URL-paste choice menu, margin rubber-band
selection, searchable table actions (the plain menu retains the actions), selected
text drag/drop, draggable table column resizing, and image resize handles. Image
width presets remain available in the image menu. These features can be
reconsidered independently without changing persisted formats.

**TODO(android-builds):** when Android builds are added, run real-device GBoard
composition in paragraph/list/table/caption/composer, autocorrect replacement,
Enter/Backspace during composition, bottom-sheet placement with the keyboard,
long-press selection and pinch zoom. Add an iOS Safari pass for autocorrect,
Shift+Enter and visual-viewport docking. Automated composition tests run now;
Android/iOS device verification is explicitly deferred.
