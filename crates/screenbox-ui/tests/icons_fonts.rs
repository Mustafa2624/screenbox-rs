//! P6-B1 gate: the `Icon` enum covers every glyph used by active upstream code and every glyph
//! exists in the bundled font it declares.
//!
//! The fonts are parsed straight from the embedded bytes with a small `cmap` reader (formats 4 and
//! 12), so the test needs no external crate and fails if a font is swapped for one that lacks a
//! codepoint the UI would draw.

use std::collections::BTreeSet;

use screenbox_ui::fonts::{FLUENT_ICONS_FAMILY, FLUENT_SYSTEM_ICONS_FAMILY, IconFont, MDL2_ASSETS_FAMILY};
use screenbox_ui::icons::Icon;

const FLUENT_ICONS: &[u8] = include_bytes!("../../../assets/fonts/ScreenboxFluentIcons.ttf");
const MDL2_ASSETS: &[u8] = include_bytes!("../../../assets/fonts/ScreenboxMDL2Assets.ttf");
const FLUENT_SYSTEM_ICONS: &[u8] = include_bytes!("../../../assets/fonts/FluentSystemIcons-Regular.ttf");

/// A parsed `cmap` table: the set of codepoints mapped to a non-zero glyph.
struct Cmap {
    glyphs: BTreeSet<u32>,
}

impl Cmap {
    fn parse(data: &[u8]) -> Self {
        let num_tables = usize::from(be_u16(data, 4));
        let mut cmap_offset = None;
        for index in 0..num_tables {
            let record = 12 + index * 16;
            if &data[record..record + 4] == b"cmap" {
                cmap_offset = Some(be_u32(data, record + 8) as usize);
                break;
            }
        }
        let offset = cmap_offset.expect("font has no cmap table");
        let count = usize::from(be_u16(data, offset + 2));
        let mut glyphs = BTreeSet::new();
        for index in 0..count {
            let subtable = offset + be_u32(data, offset + 4 + index * 8 + 4) as usize;
            match be_u16(data, subtable) {
                4 => Self::read_format_4(data, subtable, &mut glyphs),
                12 => Self::read_format_12(data, subtable, &mut glyphs),
                _ => {}
            }
        }
        Self { glyphs }
    }

    fn read_format_4(data: &[u8], start: usize, out: &mut BTreeSet<u32>) {
        let seg_count = usize::from(be_u16(data, start + 6)) / 2;
        let end_codes = start + 14;
        let start_codes = end_codes + seg_count * 2 + 2;
        let deltas = start_codes + seg_count * 2;
        let range_offsets = deltas + seg_count * 2;
        for segment in 0..seg_count {
            let end = u32::from(be_u16(data, end_codes + segment * 2));
            let first = u32::from(be_u16(data, start_codes + segment * 2));
            let delta = u32::from(be_u16(data, deltas + segment * 2));
            let range_offset = usize::from(be_u16(data, range_offsets + segment * 2));
            if first > end {
                continue;
            }
            for codepoint in first..=end {
                if codepoint == 0xFFFF {
                    continue;
                }
                let glyph = if range_offset == 0 {
                    (codepoint + delta) & 0xFFFF
                } else {
                    let address =
                        range_offsets + segment * 2 + range_offset + (codepoint - first) as usize * 2;
                    if address + 2 > data.len() {
                        continue;
                    }
                    let raw = u32::from(be_u16(data, address));
                    if raw == 0 { 0 } else { (raw + delta) & 0xFFFF }
                };
                if glyph != 0 {
                    out.insert(codepoint);
                }
            }
        }
    }

    fn read_format_12(data: &[u8], start: usize, out: &mut BTreeSet<u32>) {
        let groups = be_u32(data, start + 12) as usize;
        for group in 0..groups {
            let base = start + 16 + group * 12;
            let first = be_u32(data, base);
            let last = be_u32(data, base + 4);
            let glyph = be_u32(data, base + 8);
            for codepoint in first..=last {
                if glyph + (codepoint - first) != 0 {
                    out.insert(codepoint);
                }
            }
        }
    }

    fn contains(&self, codepoint: char) -> bool {
        self.glyphs.contains(&(codepoint as u32))
    }
}

fn be_u16(data: &[u8], offset: usize) -> u16 {
    u16::from_be_bytes([data[offset], data[offset + 1]])
}

fn be_u32(data: &[u8], offset: usize) -> u32 {
    u32::from_be_bytes([data[offset], data[offset + 1], data[offset + 2], data[offset + 3]])
}

fn cmap(font: IconFont) -> Cmap {
    match font {
        IconFont::FluentIcons => Cmap::parse(FLUENT_ICONS),
        IconFont::Mdl2Assets => Cmap::parse(MDL2_ASSETS),
        IconFont::FluentSystemIcons => Cmap::parse(FLUENT_SYSTEM_ICONS),
    }
}

#[test]
fn every_icon_glyph_exists_in_its_bundled_font() {
    let maps = [
        (IconFont::FluentIcons, cmap(IconFont::FluentIcons)),
        (IconFont::Mdl2Assets, cmap(IconFont::Mdl2Assets)),
        (IconFont::FluentSystemIcons, cmap(IconFont::FluentSystemIcons)),
    ];
    let mut missing = Vec::new();
    for icon in Icon::ALL {
        let (_, map) = maps
            .iter()
            .find(|(font, _)| *font == icon.font())
            .expect("every icon font has a parsed cmap");
        if !map.contains(icon.glyph()) {
            missing.push(format!(
                "{icon:?} (U+{:04X} in {:?})",
                icon.glyph() as u32,
                icon.font()
            ));
        }
    }
    assert!(
        missing.is_empty(),
        "{} icons are missing from their font: {missing:?}",
        missing.len()
    );
}

#[test]
fn icon_inventory_matches_the_upstream_extraction() {
    assert_eq!(Icon::ALL.len(), 117);
    assert_eq!(Icon::COUNT, 117);

    let count = |font: IconFont| Icon::ALL.iter().filter(|icon| icon.font() == font).count();
    assert_eq!(count(IconFont::FluentIcons), 55);
    assert_eq!(count(IconFont::Mdl2Assets), 1);
    assert_eq!(count(IconFont::FluentSystemIcons), 61);

    let upstream: BTreeSet<u32> = Icon::ALL.iter().map(|icon| icon.upstream() as u32).collect();
    assert_eq!(upstream.len(), Icon::ALL.len(), "upstream codepoints are unique");
    assert!(
        !upstream.contains(&0xE714),
        "E714 is commented out upstream and must not be in the set"
    );

    let names: BTreeSet<String> = Icon::ALL.iter().map(|icon| format!("{icon:?}")).collect();
    assert_eq!(names.len(), Icon::ALL.len(), "variant names are unique");
}

#[test]
fn upstream_fonts_cover_their_icons_and_fallbacks_are_distinct() {
    let fluent = cmap(IconFont::FluentIcons);
    let mdl2 = cmap(IconFont::Mdl2Assets);
    let system = cmap(IconFont::FluentSystemIcons);
    // The upstream fonts map a few more codepoints than Screenbox itself uses: 59 in Fluent
    // Icons and 53 in MDL2 Assets in the pinned files.
    assert!(
        fluent.glyphs.len() >= 55,
        "Fluent Icons cmap: {}",
        fluent.glyphs.len()
    );
    assert!(mdl2.glyphs.len() >= 53, "MDL2 Assets cmap: {}", mdl2.glyphs.len());
    assert!(
        system.glyphs.len() > 10_000,
        "Fluent System Icons cmap: {}",
        system.glyphs.len()
    );

    for icon in Icon::ALL {
        match icon.font() {
            IconFont::FluentIcons => {
                assert!(fluent.contains(icon.glyph()));
                assert_eq!(icon.glyph(), icon.upstream(), "{icon:?} keeps its upstream glyph");
            }
            IconFont::Mdl2Assets => {
                assert!(mdl2.contains(icon.glyph()));
                assert_eq!(icon.glyph(), icon.upstream());
                assert!(!fluent.contains(icon.glyph()), "{icon:?} is MDL2-only");
            }
            IconFont::FluentSystemIcons => {
                assert!(system.contains(icon.glyph()));
                assert!(
                    !fluent.contains(icon.upstream()) && !mdl2.contains(icon.upstream()),
                    "{icon:?} fell back even though an upstream font covers U+{:04X}",
                    icon.upstream() as u32
                );
            }
        }
    }
}

#[test]
fn families_are_distinct_per_font() {
    let families = [
        IconFont::FluentIcons.family_name(),
        IconFont::Mdl2Assets.family_name(),
        IconFont::FluentSystemIcons.family_name(),
    ];
    assert_eq!(
        families,
        [
            FLUENT_ICONS_FAMILY,
            MDL2_ASSETS_FAMILY,
            FLUENT_SYSTEM_ICONS_FAMILY
        ]
    );
    let unique: BTreeSet<&str> = families.into_iter().collect();
    assert_eq!(unique.len(), 3, "each icon font needs its own egui family");
    for icon in Icon::ALL {
        let egui::FontFamily::Name(name) = icon.family() else {
            panic!("icon families must be named families");
        };
        assert_eq!(name.as_ref(), icon.font().family_name());
    }
}
