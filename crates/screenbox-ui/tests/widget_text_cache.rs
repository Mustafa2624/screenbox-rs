//! Regression test for the widget text cache.
//!
//! The library caches one laid-out `Galley` per widget id so painting text allocates nothing. A
//! galley stores the glyph-atlas texel rectangle of every glyph, so the cache has to be invalidated
//! whenever epaint rebuilds the atlas. The case that broke in the gallery: an eframe app's first
//! frame runs with the default `TextOptions`, and the second frame reports the renderer's real
//! `max_texture_side`, which makes epaint clear the atlas and every galley that points into it.

use egui::{Context, Pos2, RawInput, Rect, Vec2};
use screenbox_ui::theme::{SystemAppearance, Theme, ThemeTokens};
use screenbox_ui::tokens::MotionPreferences;
use screenbox_ui::widgets::button::Button;

fn tokens() -> ThemeTokens {
    ThemeTokens::resolve(
        Theme::Light,
        SystemAppearance {
            motion: MotionPreferences {
                reduce_motion: true,
                animations_enabled: true,
            },
            ..SystemAppearance::default()
        },
    )
}

/// Every text shape the frame painted, as `(text, glyph atlas min-uv per glyph)`.
fn painted_text(out: &egui::FullOutput) -> Vec<(String, Vec<[u16; 2]>)> {
    let mut found = Vec::new();
    for clipped in &out.shapes {
        collect(&clipped.shape, &mut found);
    }
    found
}

fn collect(shape: &egui::Shape, out: &mut Vec<(String, Vec<[u16; 2]>)>) {
    match shape {
        egui::Shape::Text(text) => {
            let chars: String = text
                .galley
                .rows
                .iter()
                .flat_map(|row| row.row.glyphs.iter().map(|glyph| glyph.chr))
                .collect();
            let uvs = text
                .galley
                .rows
                .iter()
                .flat_map(|row| row.row.glyphs.iter().map(|glyph| glyph.uv_rect.min))
                .collect();
            out.push((chars, uvs));
        }
        egui::Shape::Vec(shapes) => {
            for shape in shapes {
                collect(shape, out);
            }
        }
        _ => {}
    }
}

/// The UVs a fresh layout of `text` produces right now.
fn fresh_uvs(ctx: &Context, text: &str) -> Vec<[u16; 2]> {
    let style = screenbox_ui::typography::TextRole::Body.style();
    let mut job =
        egui::text::LayoutJob::single_section(text.to_owned(), style.text_format(egui::Color32::BLACK));
    job.wrap.max_width = f32::INFINITY;
    let galley = ctx.fonts_mut(|fonts| fonts.layout_job(job));
    galley
        .rows
        .iter()
        .flat_map(|row| row.row.glyphs.iter().map(|glyph| glyph.uv_rect.min))
        .collect()
}

#[test]
fn cached_text_survives_the_first_frame_text_options_change() {
    let ctx = Context::default();
    screenbox_ui::fonts::install(&ctx);
    screenbox_ui::typography::apply_text_styles(&ctx);
    let tokens = tokens();
    let mut frame = 0u32;

    // Frame 1 runs with the default options (`max_texture_side: None`), exactly like the first
    // frame of an eframe app before the renderer has reported its limits. Frame 2 onwards reports a
    // real limit, which changes `TextOptions` and makes epaint rebuild the glyph atlas.
    for max_texture_side in [None, Some(8192), Some(8192)] {
        frame += 1;
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1280.0, 720.0))),
            time: Some(f64::from(frame) * 0.016),
            max_texture_side,
            ..RawInput::default()
        };
        let output = ctx.run_ui(input, |ui| {
            Button::new("Add to queue")
                .with_icon(screenbox_ui::icons::Icon::Add)
                .show(ui, &tokens);
            Button::new("Shuffle").show(ui, &tokens);
        });
        let texts = painted_text(&output);
        output.drop_without_applying_deltas();

        let painted = texts
            .iter()
            .find(|(text, _)| text == "Add to queue")
            .unwrap_or_else(|| panic!("frame {frame}: the button painted no text"));
        assert_eq!(
            painted.1,
            fresh_uvs(&ctx, "Add to queue"),
            "frame {frame}: the cached galley points at glyphs that moved in the atlas"
        );
    }
}

#[test]
fn cached_text_survives_a_theme_change() {
    let ctx = Context::default();
    screenbox_ui::fonts::install(&ctx);
    screenbox_ui::typography::apply_text_styles(&ctx);
    let light = tokens();
    let dark = ThemeTokens::resolve(
        Theme::Dark,
        SystemAppearance {
            motion: MotionPreferences {
                reduce_motion: true,
                animations_enabled: true,
            },
            ..SystemAppearance::default()
        },
    );
    let mut frame = 0u32;
    // The same widget id paints the same label in a new colour: the cached galley must be replaced,
    // not painted with the old colour baked in.
    for (label, tokens) in [("first", &light), ("second", &dark)] {
        frame += 1;
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1280.0, 720.0))),
            time: Some(f64::from(frame) * 0.016),
            ..RawInput::default()
        };
        let output = ctx.run_ui(input, |ui| {
            Button::new("Shuffle").show(ui, tokens);
        });
        let texts = painted_text(&output);
        output.drop_without_applying_deltas();
        let painted = texts
            .iter()
            .find(|(text, _)| text == "Shuffle")
            .unwrap_or_else(|| panic!("{label}: the button painted no text"));
        assert_eq!(
            painted.1,
            fresh_uvs(&ctx, "Shuffle"),
            "{label}: the cached galley is stale"
        );
    }
}

#[test]
fn cached_text_still_allocates_nothing_when_unchanged() {
    // A steady-state frame must not re-lay out text: the cached galley is reused, and the layout
    // job (which allocates a `String`) is never built. Counting galleys in epaint's own cache is a
    // proxy: a re-layout inserts a new one.
    let ctx = Context::default();
    screenbox_ui::fonts::install(&ctx);
    screenbox_ui::typography::apply_text_styles(&ctx);
    let tokens = tokens();
    let mut frame = 0u32;
    let mut counts = Vec::new();
    for _ in 0..4 {
        frame += 1;
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1280.0, 720.0))),
            time: Some(f64::from(frame) * 0.016),
            max_texture_side: Some(8192),
            ..RawInput::default()
        };
        let output = ctx.run_ui(input, |ui| {
            Button::new("Shuffle").show(ui, &tokens);
            Button::new("Add to queue")
                .with_icon(screenbox_ui::icons::Icon::Add)
                .show(ui, &tokens);
        });
        output.drop_without_applying_deltas();
        counts.push(ctx.fonts(|fonts| fonts.num_galleys_in_cache()));
    }
    let steady = &counts[2..];
    assert_eq!(
        steady[0], steady[1],
        "a steady-state frame re-laid out text (galley cache went {counts:?})"
    );
}
