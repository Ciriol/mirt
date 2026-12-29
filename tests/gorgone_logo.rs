#![allow(missing_docs, clippy::unwrap_used)]

use std::fs;
use std::path::Path;

fn read(relative: &str) -> String {
    fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join(relative)).unwrap()
}

fn asset(name: &str) -> String {
    read(&format!("docs/assets/branding/{name}"))
}

#[test]
fn vegetal_logo_preserves_structure_and_species() {
    let svg = asset("gorgone-logo.svg");
    assert!(svg.contains(concat!("Param", "uricea", " clavata")));
    assert!(svg.contains("id=\"sea-fan\""));
    assert!(svg.contains("sans visage"));
    assert!(svg.contains("#D98E32"));
    assert!(svg.contains("#F4A7B9"));

    let main = svg
        .split("stroke-width=\"28\"")
        .nth(1)
        .unwrap()
        .split("<path d=\"")
        .nth(1)
        .unwrap()
        .split('"')
        .next()
        .unwrap();
    assert_eq!(main.matches('M').count(), 5);

    let polyp = svg
        .split("<g id=\"polyp\">")
        .nth(1)
        .unwrap()
        .split("</g>")
        .next()
        .unwrap();
    assert_eq!(polyp.matches("data-tentacles=\"8\"").count(), 1);
    assert_eq!(polyp.matches("<path").count(), 1);
    assert_eq!(svg.matches("<use href=\"#polyp\"").count(), 9);
    assert!(read("docs/branding.md").contains("sans visage"));
    assert!(read("docs/en/branding.md").contains("face-free"));
}

#[test]
fn board_and_guides_use_the_vegetal_logo() {
    let board = asset("mirt-brand-board.svg");
    assert_eq!(board.matches("id=\"sea-fan\"").count(), 1);
    assert_eq!(board.matches("data-tentacles=\"8\"").count(), 1);
    assert_eq!(board.matches("<use href=\"#polyp\"").count(), 9);

    for guide in [read("docs/branding.md"), read("docs/en/branding.md")] {
        assert!(guide.contains("gorgone-logo.svg"));
        assert!(guide.contains("gorgone-mascot.svg"));
    }
}
