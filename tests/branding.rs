#![allow(missing_docs, clippy::unwrap_used)]

use std::fs;
use std::path::Path;

const SVG_ASSETS: [&str; 6] = [
    "mirt-mark.svg",
    "mirt-logo.svg",
    "mirt-logo-reverse.svg",
    "gorgone-mascot.svg",
    "gorgone-logo.svg",
    "mirt-brand-board.svg",
];

const ALL_ASSETS: [&str; 8] = [
    "mirt-mark.svg",
    "mirt-logo.svg",
    "mirt-logo-reverse.svg",
    "gorgone-mascot.svg",
    "gorgone-logo.svg",
    "mirt-brand-board.svg",
    "mirt-social-card.png",
    "mirt-palette.css",
];

const PALETTE: [(&str, &str); 7] = [
    ("night", "#16324F"),
    ("canopy", "#0F766E"),
    ("mint", "#DDF4EC"),
    ("sap", "#F2B134"),
    ("coral", "#C24838"),
    ("cloud", "#F7FAF9"),
    ("slate", "#52677A"),
];

const MASCOT_ACCENTS: [(&str, &str); 2] = [("gorgone", "#D98E32"), ("polyp", "#F4A7B9")];

fn read(relative: &str) -> String {
    fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join(relative)).unwrap()
}

fn asset(name: &str) -> String {
    read(&format!("docs/assets/branding/{name}"))
}

fn luminance(hex: &str) -> f64 {
    let channel = |index: usize| {
        let value = u8::from_str_radix(&hex[index..index + 2], 16).unwrap() as f64 / 255.0;
        if value <= 0.04045 {
            value / 12.92
        } else {
            ((value + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * channel(1) + 0.7152 * channel(3) + 0.0722 * channel(5)
}

fn contrast(foreground: &str, background: &str) -> f64 {
    let first = luminance(foreground);
    let second = luminance(background);
    (first.max(second) + 0.05) / (first.min(second) + 0.05)
}

#[test]
fn svg_assets_are_accessible_self_contained_and_outlined() {
    for name in SVG_ASSETS {
        let svg = asset(name);
        assert!(
            svg.contains("xmlns=\"http://www.w3.org/2000/svg\""),
            "{name}"
        );
        assert!(svg.contains("viewBox=\""), "{name}");
        assert!(svg.contains("role=\"img\""), "{name}");
        assert!(svg.contains("aria-labelledby=\"title desc\""), "{name}");
        assert!(svg.contains("<title id=\"title\">"), "{name}");
        assert!(svg.contains("<desc id=\"desc\">"), "{name}");
        assert!(!svg.contains("<script"), "{name}");
        assert!(!svg.contains("<image"), "{name}");
        for reference in ["href=\"http", "href='http", "href=\"//", "href='//"] {
            assert!(!svg.contains(reference), "{name}: external reference");
        }
        assert!(!svg.contains("<text"), "{name}: text must be outlined");
    }
}

#[test]
fn guides_and_css_document_every_asset_and_color() {
    let css = asset("mirt-palette.css");
    let guides = [read("docs/branding.md"), read("docs/en/branding.md")];
    for (token, hex) in PALETTE.into_iter().chain(MASCOT_ACCENTS) {
        assert!(css.contains(&format!("--mirt-{token}: {hex};")), "{token}");
        for guide in &guides {
            assert!(guide.contains(hex), "{hex} missing from guide");
            assert!(guide.contains(&format!("--mirt-{token}")), "{token}");
        }
    }
    for name in ALL_ASSETS {
        for guide in &guides {
            assert!(guide.contains(name), "{name} missing from guide");
        }
    }
}

#[test]
fn palette_text_pairs_meet_wcag_contrast() {
    let pairs = [
        ("#16324F", "#F7FAF9", 7.0),
        ("#F7FAF9", "#16324F", 7.0),
        ("#16324F", "#DDF4EC", 7.0),
        ("#0F766E", "#F7FAF9", 4.5),
        ("#F7FAF9", "#0F766E", 4.5),
        ("#16324F", "#F2B134", 4.5),
        ("#C24838", "#F7FAF9", 4.5),
        ("#52677A", "#F7FAF9", 4.5),
    ];
    for (foreground, background, minimum) in pairs {
        let ratio = contrast(foreground, background);
        assert!(
            ratio >= minimum,
            "{foreground} on {background}: {ratio:.2} is below {minimum}"
        );
    }
}

#[test]
fn social_card_is_a_1280_by_640_png() {
    let path =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("docs/assets/branding/mirt-social-card.png");
    let png = fs::read(path).unwrap();
    assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
    assert_eq!(&png[12..16], b"IHDR");
    assert_eq!(u32::from_be_bytes(png[16..20].try_into().unwrap()), 1280);
    assert_eq!(u32::from_be_bytes(png[20..24].try_into().unwrap()), 640);
}

#[test]
fn readmes_display_the_logo_and_link_the_guides() {
    let english = read("README.md");
    let french = read("README.fr.md");
    for readme in [&english, &french] {
        assert!(readme.contains("docs/assets/branding/mirt-logo.svg"));
    }
    assert!(english.contains("docs/en/branding.md"));
    assert!(french.contains("docs/branding.md"));
}

#[test]
fn gorgone_replaces_miri_and_preserves_species_details() {
    let svg = asset("gorgone-mascot.svg");
    assert!(svg.contains("Paramuricea clavata"));
    assert!(svg.contains("#D98E32"));
    assert!(svg.contains("#F4A7B9"));
    assert!(!svg.to_lowercase().contains("paramicurela"));
    let polyp = svg
        .split("<g id=\"polyp\">")
        .nth(1)
        .unwrap()
        .split("</g>")
        .next()
        .unwrap();
    assert_eq!(polyp.matches("<ellipse").count(), 8);
    assert_eq!(svg.matches("<use href=\"#polyp\"").count(), 10);

    let documents = [
        "docs/branding.md",
        "docs/en/branding.md",
        "docs/README.md",
        "docs/en/README.md",
        "docs/assets/branding/mirt-brand-board.svg",
        "CHANGELOG.md",
        "CHANGELOG.fr.md",
    ];
    for path in documents {
        let content = read(path).to_lowercase();
        assert!(!content.contains("miri"), "{path} still references Miri");
        assert!(!content.contains("paramicurela"), "{path} has a typo");
    }
    let old_asset =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("docs/assets/branding/miri-mascot.svg");
    assert!(!old_asset.exists(), "the old Miri asset still exists");
}
