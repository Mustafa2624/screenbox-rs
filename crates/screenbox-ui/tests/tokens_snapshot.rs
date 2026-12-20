//! P6-B1 gate: the token snapshot embedded in `context/ui-design.md` matches the code.
//!
//! `DESIGN_TOKENS` is serialised to JSON and compared value-for-value with the ```json block in
//! the doc, so a token change cannot land without the design record being updated (regenerate
//! the block with `cargo run --offline -p screenbox-ui --example tokens_json -- --fenced`).

use screenbox_ui::tokens::{
    BreakpointTokens, DESIGN_TOKENS, DesignTokens, ElevationTokens, FocusTokens, LayoutTokens, MotionTokens,
    PaletteTokens, RadiusTokens,
};

const UI_DESIGN: &str = include_str!("../../../context/ui-design.md");

fn fenced_token_json(document: &str) -> &str {
    let mut lines = document.lines();
    loop {
        let line = lines.next().expect("context/ui-design.md has a token JSON block");
        if line.trim() == "```json" && lines.clone().next().is_some() {
            // Only the first json block after the token snapshot heading counts.
            let start = line.as_ptr() as usize - document.as_ptr() as usize + line.len() + 1;
            let rest = &document[start..];
            let end = rest.find("\n```").expect("unterminated token JSON fence");
            return &rest[..end];
        }
    }
}

#[test]
fn snapshot_in_docs_equals_the_compiled_tokens() {
    let embedded: serde_json::Value =
        serde_json::from_str(fenced_token_json(UI_DESIGN)).expect("embedded snapshot is valid JSON");
    let compiled = serde_json::to_value(DESIGN_TOKENS).expect("DESIGN_TOKENS serialises");
    assert_eq!(
        embedded, compiled,
        "context/ui-design.md token snapshot is stale; regenerate it with tokens_json --fenced"
    );
}

#[test]
fn snapshot_covers_every_token_group() {
    let value = serde_json::to_value(DESIGN_TOKENS).expect("serialises");
    let object = value.as_object().expect("top-level object");
    let mut keys: Vec<&str> = object.keys().map(String::as_str).collect();
    keys.sort_unstable();
    assert_eq!(
        keys,
        [
            "breakpoints",
            "elevation",
            "focus",
            "layout",
            "motion",
            "palette_dark",
            "palette_high_contrast",
            "palette_light",
            "radii",
        ]
    );

    let palette_keys = |palette: &PaletteTokens| {
        let mut keys: Vec<String> = serde_json::to_value(palette)
            .expect("serialises")
            .as_object()
            .expect("palette object")
            .keys()
            .cloned()
            .collect();
        keys.sort_unstable();
        keys
    };
    assert_eq!(
        palette_keys(&DESIGN_TOKENS.palette_light),
        palette_keys(&DESIGN_TOKENS.palette_dark)
    );
    assert_eq!(
        palette_keys(&DESIGN_TOKENS.palette_light),
        palette_keys(&DESIGN_TOKENS.palette_high_contrast)
    );
    assert_eq!(palette_keys(&DESIGN_TOKENS.palette_light).len(), 23);
    assert_eq!(
        serde_json::to_value(DESIGN_TOKENS.palette_light).unwrap()["background"],
        "#F3F3F3FF"
    );
    assert_eq!(
        serde_json::to_value(DESIGN_TOKENS.palette_dark).unwrap()["background"],
        "#202020FF"
    );

    let layout = serde_json::to_value(DESIGN_TOKENS.layout).unwrap();
    assert_eq!(layout.as_object().unwrap().len(), 27);
    assert_eq!(layout["control_height_small"], 32.0);
    assert_eq!(layout["control_height_medium"], 40.0);
    assert_eq!(layout["control_height_large"], 48.0);

    let _: (
        PaletteTokens,
        RadiusTokens,
        ElevationTokens,
        LayoutTokens,
        FocusTokens,
        MotionTokens,
        BreakpointTokens,
    ) = (
        DESIGN_TOKENS.palette_light,
        DESIGN_TOKENS.radii,
        DESIGN_TOKENS.elevation,
        DESIGN_TOKENS.layout,
        DESIGN_TOKENS.focus,
        DESIGN_TOKENS.motion,
        DESIGN_TOKENS.breakpoints,
    );
}

#[test]
fn embedded_snapshot_round_trips_into_design_tokens() {
    let embedded: DesignTokens =
        serde_json::from_str(fenced_token_json(UI_DESIGN)).expect("embedded snapshot parses");
    assert_eq!(embedded, DESIGN_TOKENS);
}
