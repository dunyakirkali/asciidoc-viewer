//! Headless feasibility gate for feeding Zed's Markdown event processing with
//! a second parser. No Markdown text conversion, HTML, GPUI or external I/O.
use std::ops::Range;

use pulldown_cmark::{CodeBlockKind, Event, HeadingLevel, LinkType, Tag, TagEnd};

use crate::{Kind, Precision, Row, Run, SourceRange, parse};

#[derive(Debug)]
pub struct MappedEvent {
    pub event: Event<'static>,
    pub source: SourceRange,
}

#[derive(Debug, Default)]
pub struct EventDocument {
    pub events: Vec<MappedEvent>,
    pub diagnostics: Vec<String>,
}

impl EventDocument {
    /// The event/range pair consumed by Zed's current Markdown parser.
    /// Use only for an experiment: callers must handle coarse line anchors,
    /// not mistake them for precise per-character navigation.
    pub fn offset_events(&self) -> impl Iterator<Item = (Event<'static>, Range<usize>)> + '_ {
        self.events
            .iter()
            .map(|event| (event.event.clone(), event.source.bytes.clone()))
    }
}

/// Parse the unsaved editor buffer using the existing secure parser and
/// emit the same event *type* Zed receives from pulldown-cmark.
/// Syntax unsupported by the viewer remains visible as a raw code block.
pub fn parse_events(source: &str) -> EventDocument {
    let preview = parse(source);
    let mut result = EventDocument {
        diagnostics: preview.diagnostics,
        ..Default::default()
    };
    let mut rows = preview.rows.iter().peekable();

    while let Some(row) = rows.next() {
        if let Some(number) = flat_list(row) {
            // Each contiguous group of equally typed, top-level items is one list.
            // Nested and continuation rows are projected visibly, but not promised
            // to have native hierarchical list semantics in this gate.
            let mut items = vec![row];
            while rows.peek().is_some_and(|next| {
                let Some(next_number) = flat_list(next) else {
                    return false;
                };
                match number {
                    None => next_number.is_none(),
                    Some(first) => next_number == first.checked_add(items.len() as u64),
                }
            }) {
                items.push(rows.next().expect("peeked row"));
            }

            let last = items.last().expect("first row");
            let list_range = SourceRange {
                bytes: row.source.bytes.start..last.source.bytes.end,
                precision: Precision::Line,
            };
            result.start(Tag::List(number), &list_range);
            for item in items {
                result.start(Tag::Item, &item.source);
                result.row(item, false);
                result.end(TagEnd::Item, &item.source);
            }
            result.end(TagEnd::List(number.is_some()), &list_range);
        } else {
            result.row(row, true);
        }
    }

    result
}

fn flat_list(row: &Row) -> Option<Option<u64>> {
    if row.indent != 0 || row.kind != Kind::Paragraph {
        return None;
    }
    match row.marker.as_deref()? {
        "•" => Some(None),
        marker => marker.strip_suffix('.')?.parse::<u64>().ok().map(Some),
    }
}

impl EventDocument {
    fn emit(&mut self, event: Event<'static>, source: &SourceRange) {
        self.events.push(MappedEvent {
            event,
            source: source.clone(),
        });
    }

    fn start(&mut self, tag: Tag<'static>, source: &SourceRange) {
        self.emit(Event::Start(tag), source);
    }

    fn end(&mut self, tag: TagEnd, source: &SourceRange) {
        self.emit(Event::End(tag), source);
    }

    fn row(&mut self, row: &Row, show_marker: bool) {
        let tag = match row.kind {
            Kind::Heading(level) => Tag::Heading {
                level: heading_level(level),
                id: None,
                classes: vec![],
                attrs: vec![],
            },
            Kind::Paragraph => Tag::Paragraph,
            Kind::Code | Kind::Raw => Tag::CodeBlock(CodeBlockKind::Fenced("".into())),
        };
        let end = tag.to_end();
        self.start(tag, &row.source);
        if show_marker && let Some(marker) = &row.marker {
            let text = format!("{}{} ", "  ".repeat(row.indent.min(32)), marker);
            let mut anchor = row.source.clone();
            anchor.precision = Precision::Line;
            self.emit(Event::Text(text.into()), &anchor);
        }

        for run in &row.runs {
            let source = run.source.as_ref().unwrap_or(&row.source);
            if matches!(row.kind, Kind::Code | Kind::Raw) {
                self.emit(Event::Text(run.text.clone().into()), source);
            } else {
                self.inline(run, source);
            }
        }
        self.end(end, &row.source);
    }

    fn inline(&mut self, run: &Run, source: &SourceRange) {
        if let Some(url) = run.url.as_ref().and_then(|url| crate::web_url(url)) {
            self.start(
                Tag::Link {
                    link_type: LinkType::Inline,
                    dest_url: url.into(),
                    title: "".into(),
                    id: "".into(),
                },
                source,
            );
        }
        if run.bold {
            self.start(Tag::Strong, source);
        }
        if run.italic {
            self.start(Tag::Emphasis, source);
        }

        let event = if run.monospace {
            Event::Code(run.text.clone().into())
        } else if run.text == "\n" {
            Event::HardBreak
        } else {
            Event::Text(run.text.clone().into())
        };
        self.emit(event, source);

        if run.italic {
            self.end(TagEnd::Emphasis, source);
        }
        if run.bold {
            self.end(TagEnd::Strong, source);
        }
        if run
            .url
            .as_ref()
            .and_then(|url| crate::web_url(url))
            .is_some()
        {
            self.end(TagEnd::Link, source);
        }
    }
}

fn heading_level(level: usize) -> HeadingLevel {
    match level {
        0 | 1 => HeadingLevel::H1,
        2 => HeadingLevel::H2,
        3 => HeadingLevel::H3,
        4 => HeadingLevel::H4,
        5 => HeadingLevel::H5,
        _ => HeadingLevel::H6,
    }
}
