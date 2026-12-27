use std::ops::Range;

use asciidoc_parser::{Document, Span, parser::Fidelity};

/// Whether a range can be used for precise source navigation or only as a line anchor.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Precision {
    #[default]
    Exact,
    Line,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SourceRange {
    pub bytes: Range<usize>,
    pub precision: Precision,
}

impl SourceRange {
    pub(crate) fn exact(bytes: Range<usize>) -> Self {
        Self {
            bytes,
            precision: Precision::Exact,
        }
    }
}

/// Byte offsets in the original UTF-8 editor buffer, not the preprocessed document.
pub(crate) struct SourceIndex<'a> {
    pub(crate) text: &'a str,
    starts: Vec<usize>,
}

impl<'a> SourceIndex<'a> {
    pub(crate) fn new(text: &'a str) -> Self {
        Self {
            text,
            starts: std::iter::once(0)
                .chain(text.match_indices('\n').map(|(index, _)| index + 1))
                .collect(),
        }
    }

    fn line(&self, number: usize) -> Option<Range<usize>> {
        let index = number.checked_sub(1)?;
        let start = *self.starts.get(index)?;
        let end = self
            .starts
            .get(index + 1)
            .copied()
            .unwrap_or(self.text.len());
        Some(start..end)
    }

    /// The parser reports Unicode scalar columns, whereas Zed uses UTF-8 byte ranges.
    pub(crate) fn span(&self, document: &Document<'_>, span: Span<'_>) -> SourceRange {
        let start = document.origin_of(span);
        if start.file.is_none()
            && start.fidelity == Fidelity::Verbatim
            && let Some(column) = start.col
            && let Some(line) = self.line(start.line)
            && let Some(offset) = byte_column(&self.text[line.clone()], column)
        {
            let from = line.start + offset;
            if let Some(to) = from.checked_add(span.data().len())
                && self.text.get(from..to) == Some(span.data())
                && span.data().split('\n').enumerate().all(|(delta, _)| {
                    let origin = document.source_map().origin_at(span.line() + delta, 1);
                    origin.file.is_none()
                        && origin.line == start.line + delta
                        && origin.fidelity == Fidelity::Verbatim
                })
            {
                return SourceRange::exact(from..to);
            }
        }

        self.lines(document, span)
    }

    /// Coarse origin anchor; never claim an exact column on a rewritten line.
    pub(crate) fn lines(&self, document: &Document<'_>, span: Span<'_>) -> SourceRange {
        let start = document.origin_of(span);
        let last = span.line() + span.data().bytes().filter(|byte| *byte == b'\n').count();
        let end = document.source_map().origin_at(last, 1);
        let bytes = match (
            start.file,
            end.file,
            self.line(start.line),
            self.line(end.line),
        ) {
            (None, None, Some(first), Some(last)) if first.start <= last.end => {
                first.start..last.end
            }
            _ => 0..self.text.len(),
        };
        SourceRange {
            bytes,
            precision: Precision::Line,
        }
    }

    pub(crate) fn raw_lines(&self, document: &Document<'_>, span: Span<'_>) -> String {
        if span.data().is_empty() {
            return String::new();
        }
        self.text[self.lines(document, span).bytes].to_owned()
    }
}

fn byte_column(line: &str, column: usize) -> Option<usize> {
    let index = column.checked_sub(1)?;
    line.char_indices()
        .map(|(offset, _)| offset)
        .chain(std::iter::once(line.len()))
        .nth(index)
}
