# Native AsciiDoc preview in Zed: a small rendering experiment

**Draft for review. Not posted upstream.** The proof of concept in this
repository is headless; it has not yet been compiled into the Zed editor.

## Proposed discussion reply

I maintain the [AsciiDoc extension](https://github.com/dunyakirkali/zed-asciidoc)
and would like to explore a native preview for it. I understand that adding
arbitrary UI to the extension API or introducing a WebView is not currently
in scope.

A while ago I built a [standalone AsciiDoc viewer](https://github.com/dunyakirkali/asciidoc-viewer)
using GPUI and an existing Rust AsciiDoc parser. I would rather reuse Zed's
existing Markdown renderer than build another rendering component inside Zed.

I have prepared a small headless experiment that takes AsciiDoc source and
produces the same `pulldown_cmark::Event` type that Zed already consumes, with
byte ranges in the original document. Headings, paragraphs, emphasis, links,
code and flat lists map to existing events. Unsupported constructs retain
their source rather than disappearing. The experiment doesn't use a WebView
or convert the document to Markdown first.

Would you be open to a small refactor to separate event generation from
processing those events in the Markdown crate? That would let me experiment
with an AsciiDoc parser as a second input without changing the existing
Markdown rendering behavior. If that is not the direction you would prefer,
what seam would you recommend instead?

I would start with an opt-in preview action for AsciiDoc and the existing
native renderer. I would leave full Asciidoctor compatibility, external
includes, and a generic extension API out of the first PR.

Related discussions: [AsciiDoc rendered preview](https://github.com/zed-industries/zed/discussions/26082),
[general preview](https://github.com/zed-industries/zed/discussions/27163)
and [read-only preview providers](https://github.com/zed-industries/zed/discussions/59598).

## Technical note (not part of the discussion reply)

### Where the seam is

Inspected against Zed main at
[`653d9b9`](https://github.com/zed-industries/zed/tree/653d9b9fb1201edc55902db5996e190e260f720c).

```text
existing:
  source → pulldown-cmark OffsetIter → ParsedMarkdownData → MarkdownElement

experiment:
  AsciiDoc source → asciidoc-parser → existing viewer projection
                 → Event<'static> + original UTF-8 byte range + precision

proposed Zed change:
  Markdown or AsciiDoc parser → common offset event processing
                             → ParsedMarkdownData → existing MarkdownElement
```

- [`crates/markdown/src/parser.rs`](https://github.com/zed-industries/zed/blob/653d9b9fb1201edc55902db5996e190e260f720c/crates/markdown/src/parser.rs):
  `parse_markdown_with_options` parses Markdown and iterates a peekable
  `(Event, Range<usize>)` stream. Extract the event-consuming portion into a
  helper, preserving the existing Markdown frontmatter/reference handling.
  Zed already has `SubstitutedText` and `SubstitutedCode` events when displayed
  text differs from original source, which can represent attribute expansion.
- [`crates/markdown/src/markdown.rs`](https://github.com/zed-industries/zed/blob/653d9b9fb1201edc55902db5996e190e260f720c/crates/markdown/src/markdown.rs):
  `Markdown` owns the buffer text and parsed state; `MarkdownElement`
  consumes the resulting events. Introduce a narrowly scoped preview-source
  format, defaulting to current Markdown behavior. AsciiDoc must not enable
  raw HTML rendering or implicit external resources.
- [`crates/markdown_preview/src/markdown_preview_view.rs`](https://github.com/zed-industries/zed/blob/653d9b9fb1201edc55902db5996e190e260f720c/crates/markdown_preview/src/markdown_preview_view.rs):
  the existing preview subscribes to editor buffer changes, so reuse that
  lifecycle for unsaved text, selection and scrolling. Do not copy the existing
  standalone app's file-polling loop.

Before developing further, confirm the maintainers want this seam. Test the
refactor on unmodified Markdown first, including selection, source offsets,
link navigation, code blocks, tables, heading slugs and preview refresh. Then
add one AsciiDoc fixture showing headings, nested emphasis, attribute
substitution and code. Coarse mappings must be visibly treated as line
anchors; do not enable precise click-to-source/search selection for a
transformed line until proven safe. The current gate's `offset_events()`
does not carry that fidelity bit, so a native integration must explicitly
preserve it or limit source navigation to exact mappings.

### What the current gate verifies

Run from the root (graphics-free):

```sh
cargo test --locked --no-default-features --features zed-adapter
cargo run --locked --no-default-features --features zed-adapter \
  --example zed_event_gate -- examples/document.adoc
```

The example emits real `pulldown-cmark` 0.13.6 events (the version resolved by
Zed at the inspected revision), with original byte ranges and fidelity. The
committed sample produced 97 events with no diagnostics. Tests prove that
nested emphasis, substituted attributes, repeated Unicode/CRLF locations,
flat lists, code/raw fallback, and dangerous links/includes behave as scoped.
The original headless viewer test still passes.

This tests the proposed input boundary, not the Zed renderer itself. It is
not a Zed extension, and no Zed binary has been built or modified. Nested
lists and continuation layout are only approximate. Rich titles, images,
tables, admonitions, cross-references and includes still fall back to source.
The current projection flattens styles and sometimes uses line anchors,
so it does not establish one-to-one cursor mapping for arbitrary input.
A future integration should carry exact vs coarse ranges through the renderer
and validate performance and visual behavior with real editor buffers.

### Relationship to acdc-lsp

[The separate acdc-lsp integration](https://github.com/dunyakirkali/zed-asciidoc/pull/61)
provides syntax and language-server features. The
[server](https://github.com/nlopes/acdc/tree/main/acdc-lsp) also exposes
HTML/PDF preview commands that open an external viewer, including from an
unsaved buffer. That may be the simplest immediate workaround if the Zed
client can invoke them. It does not expose a native preview surface.
The native prototype retains the already-tested asciidoc-parser for now;
consider acdc-parser's source mapping and licensing before choosing the
upstream dependency, especially if reuse between LSP and native preview is
valuable.

### Before upstream submission

- Confirm the preferred parser seam with maintainers.
- Decide on an explicit compatible license for the viewer's reusable code;
  the public repository currently has no detected license, and Zed's
  Markdown crate is GPL-3.0-or-later. Do not copy the viewer into Zed before
  settling that.
- Build the actual Zed prototype on a target platform and run its Markdown
  regression and AsciiDoc fixture tests. No arbitrary extension UI,
  WebView, external process or network/file include access is required
  for the headless experiment.
