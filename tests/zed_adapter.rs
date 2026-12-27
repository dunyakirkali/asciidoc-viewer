#![cfg(feature = "zed-adapter")]

use asciidoc_viewer::{Precision, zed_adapter::parse_events};
use pulldown_cmark::{Event, HeadingLevel, Tag, TagEnd};

fn validate(source: &str) {
    let doc = parse_events(source);
    let mut stack = Vec::new();
    for mapped in &doc.events {
        let range = mapped.source.bytes.clone();
        assert!(
            source.get(range.clone()).is_some(),
            "invalid UTF-8 range {range:?}"
        );
        match &mapped.event {
            Event::Start(tag) => stack.push(tag.to_end()),
            Event::End(tag) => assert_eq!(stack.pop(), Some(*tag)),
            _ => {}
        }
    }
    assert!(stack.is_empty());
    assert_eq!(doc.offset_events().count(), doc.events.len());
}

#[test]
fn existing_fixture_emits_markdown_events_without_markdown_conversion() {
    let source = include_str!("../examples/document.adoc");
    validate(source);
    let doc = parse_events(source);
    assert!(doc.diagnostics.is_empty(), "{:?}", doc.diagnostics);
    assert!(doc.events.iter().any(|e| matches!(
        e.event,
        Event::Start(Tag::Heading {
            level: HeadingLevel::H1,
            ..
        })
    )));
    assert!(
        doc.events
            .iter()
            .any(|e| matches!(e.event, Event::Start(Tag::Strong)))
    );
    assert!(
        doc.events
            .iter()
            .any(|e| matches!(e.event, Event::Start(Tag::Emphasis)))
    );
    assert!(
        doc.events
            .iter()
            .any(|e| matches!(e.event, Event::Start(Tag::List(None))))
    );
    assert!(doc.events.iter().any(|e| matches!(&e.event, Event::Start(Tag::Link { dest_url, .. }) if dest_url.as_ref() == "https://example.org/")));
    let expanded = doc
        .events
        .iter()
        .find(|e| matches!(&e.event, Event::Text(text) if text.as_ref() == "Widget"))
        .unwrap();
    assert_eq!(&source[expanded.source.bytes.clone()], "{product-name}");
    assert_eq!(expanded.source.precision, Precision::Exact);
    for marker in [
        "include::missing.adoc[]",
        ".Unsupported table",
        "image::missing.png",
    ] {
        assert!(
            doc.events
                .iter()
                .any(|e| matches!(&e.event, Event::Text(text) if text.contains(marker)))
        );
    }
}

#[test]
fn repeated_unicode_and_crlf_map_to_original_utf8_bytes() {
    let source = "= Café\r\n\r\nλ *東京* and *東京*.\r\n";
    validate(source);
    let doc = parse_events(source);
    let matching: Vec<_> = doc
        .events
        .iter()
        .filter(|e| matches!(&e.event, Event::Text(text) if text.as_ref() == "東京"))
        .collect();
    assert_eq!(matching.len(), 2);
    for event in &matching {
        assert_eq!(event.source.precision, Precision::Exact);
        assert_eq!(&source[event.source.bytes.clone()], "東京");
    }
    assert!(matching[0].source.bytes.end < matching[1].source.bytes.start);
}

#[test]
fn flat_ordered_and_unordered_lists_emit_balanced_native_list_tags() {
    for (source, ordered) in [
        (". First\n. Second\n", true),
        ("* First\n* Second\n", false),
    ] {
        validate(source);
        let doc = parse_events(source);
        let starts: Vec<_> = doc
            .events
            .iter()
            .filter_map(|event| match event.event {
                Event::Start(Tag::List(number)) => Some(number),
                _ => None,
            })
            .collect();
        assert_eq!(starts, vec![ordered.then_some(1)]);
        assert_eq!(
            doc.events
                .iter()
                .filter(|e| matches!(e.event, Event::End(TagEnd::Item)))
                .count(),
            2
        );
    }
}

#[test]
fn transformed_and_malformed_source_never_becomes_a_remote_include_or_html() {
    for source in [
        "Before.\ninclude::https://example.org/private.adoc[]\nAfter.\n",
        "Before.\t*bold*\n",
        "----\nunfinished\n",
        "= *Rich title*\n\nBody.\n",
        "++++\n<script>alert(1)</script>\n++++\n",
        "link:javascript:alert(1)[Bad] link:file:///etc/passwd[Bad]\n",
        "",
    ] {
        validate(source);
        let doc = parse_events(source);
        assert!(doc.events.iter().all(|e| !matches!(
            e.event,
            Event::Html(_) | Event::InlineHtml(_) | Event::Start(Tag::Image { .. })
        )));
        assert!(doc.events.iter().all(|e| !matches!(&e.event, Event::Start(Tag::Link { dest_url, .. }) if !dest_url.starts_with("https://") && !dest_url.starts_with("http://"))));
        if source.contains("include::") {
            assert!(doc.events.iter().any(|e| e.source.precision == Precision::Line && matches!(&e.event, Event::Text(text) | Event::Code(text) if text.contains("include::"))));
            assert!(
                doc.events
                    .iter()
                    .all(|e| !matches!(e.event, Event::Start(Tag::Link { .. })))
            );
        }
        if source.contains("unfinished") {
            assert!(
                doc.events
                    .iter()
                    .any(|e| matches!(&e.event, Event::Text(text) if text.as_ref() == source))
            );
        }
    }
}
