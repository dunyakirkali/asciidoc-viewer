use asciidoc_viewer::{read_source, zed_adapter::parse_events};
use std::path::Path;

fn main() -> Result<(), String> {
    let file = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "examples/document.adoc".into());
    let source = read_source(Path::new(&file))?;
    let document = parse_events(&source);
    for event in &document.events {
        println!(
            "{:?} {:?} {:?}",
            event.source.bytes, event.source.precision, event.event
        );
    }
    for diagnostic in &document.diagnostics {
        eprintln!("{diagnostic}");
    }
    eprintln!(
        "{} mapped events; {} diagnostic(s)",
        document.events.len(),
        document.diagnostics.len()
    );
    Ok(())
}
