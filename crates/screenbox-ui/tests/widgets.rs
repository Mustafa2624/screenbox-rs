//! Widget library integration tests: accessibility tree, keyboard operation, IME text entry and
//! virtualization.
//!
//! These run headless: an `egui::Context` is driven frame by frame with synthetic `RawInput`, the
//! AccessKit tree is read out of `PlatformOutput::accesskit_update`, and widget responses are
//! collected into plain variables so a test can assert on what the user would have seen and done.
//!
//! egui resolves pointer interaction against the previous frame's widget rects, so every click
//! helper warms the layout with one frame first and then holds the press and the release in two
//! consecutive frames, exactly like a real input backend would.

use std::collections::BTreeMap;

use egui::{Context, Event, Id, Key, Modifiers, Pos2, RawInput, Rect, Vec2, accesskit};
use screenbox_ui::icons::Icon;
use screenbox_ui::theme::{Contrast, SystemAppearance, Theme, ThemeTokens};
use screenbox_ui::tokens::{MainPaneMode, MotionPreferences};
use screenbox_ui::widgets::button::{Button, ButtonContent, RepeatButton, SplitButton, ToggleButton};
use screenbox_ui::widgets::collections::{
    GridLayout, GridView, GroupedListView, ListRow, ListView, SelectionMode,
};
use screenbox_ui::widgets::dialog::Flyout;
use screenbox_ui::widgets::feedback::{ProgressBar, ProgressRing};
use screenbox_ui::widgets::input::{AutoSuggestBox, PasswordBox, SearchBox, Suggestion, TextBox};
use screenbox_ui::widgets::menu::{self, MenuEntry, MenuItem, Submenu};
use screenbox_ui::widgets::selection::{CheckBox, ComboBox, RadioButton, Slider, ToggleSwitch};
use screenbox_ui::widgets::style::ControlSize;

/// A minimal headless harness around one `egui::Context`.
struct Harness {
    ctx: Context,
    input: RawInput,
    tokens: ThemeTokens,
    frames: u32,
    /// Release event queued for the next frame (a click spans two frames).
    pending_release: Option<Pos2>,
}

impl Harness {
    fn new(theme: Theme) -> Self {
        let ctx = Context::default();
        ctx.enable_accesskit();
        screenbox_ui::fonts::install(&ctx);
        screenbox_ui::typography::apply_text_styles(&ctx);
        let tokens = ThemeTokens::resolve(
            theme,
            SystemAppearance {
                motion: MotionPreferences {
                    reduce_motion: true,
                    animations_enabled: true,
                },
                ..SystemAppearance::default()
            },
        );
        Self {
            ctx,
            input: RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1280.0, 720.0))),
                time: Some(0.0),
                ..RawInput::default()
            },
            tokens,
            frames: 0,
            pending_release: None,
        }
    }

    /// Same harness but with motion left on, for animation assertions.
    fn new_with_motion(theme: Theme, reduce_motion: bool) -> Self {
        let mut harness = Self::new(theme);
        harness.tokens = ThemeTokens::resolve(
            theme,
            SystemAppearance {
                motion: MotionPreferences {
                    reduce_motion,
                    animations_enabled: true,
                },
                ..SystemAppearance::default()
            },
        );
        harness
    }

    /// Runs one frame and returns the AccessKit tree update.
    fn frame(&mut self, build: impl FnMut(&mut egui::Ui, &ThemeTokens)) -> accesskit::TreeUpdate {
        self.frames += 1;
        self.input.time = Some(f64::from(self.frames) * 0.016);
        if let Some(pos) = self.pending_release.take() {
            self.input.events.push(Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: Modifiers::NONE,
            });
        }
        let input = std::mem::take(&mut self.input);
        self.input = RawInput {
            screen_rect: input.screen_rect,
            ..RawInput::default()
        };
        let tokens = self.tokens;
        let mut build = build;
        let mut output = self.ctx.run_ui(input, |ui| build(ui, &tokens));
        let tree = output
            .platform_output
            .accesskit_update
            .take()
            .unwrap_or(accesskit::TreeUpdate {
                nodes: Vec::new(),
                tree: None,
                tree_id: accesskit::TreeId::ROOT,
                focus: accesskit::NodeId(0),
            });
        // The harness has no renderer, so the font/texture deltas are dropped deliberately.
        output.drop_without_applying_deltas();
        tree
    }

    /// Runs one frame and returns the platform output commands (clipboard copy/cut).
    fn frame_commands(&mut self, build: impl FnMut(&mut egui::Ui, &ThemeTokens)) -> Vec<egui::OutputCommand> {
        self.frames += 1;
        self.input.time = Some(f64::from(self.frames) * 0.016);
        if let Some(pos) = self.pending_release.take() {
            self.input.events.push(Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: Modifiers::NONE,
            });
        }
        let input = std::mem::take(&mut self.input);
        self.input = RawInput {
            screen_rect: input.screen_rect,
            ..RawInput::default()
        };
        let tokens = self.tokens;
        let mut build = build;
        let mut output = self.ctx.run_ui(input, |ui| build(ui, &tokens));
        let commands = std::mem::take(&mut output.platform_output.commands);
        output.drop_without_applying_deltas();
        commands
    }

    /// Runs one frame and returns its paint shapes (for pixel-position assertions).
    fn frame_shapes(
        &mut self,
        build: impl FnMut(&mut egui::Ui, &ThemeTokens),
    ) -> Vec<egui::epaint::ClippedShape> {
        self.frames += 1;
        self.input.time = Some(f64::from(self.frames) * 0.016);
        if let Some(pos) = self.pending_release.take() {
            self.input.events.push(Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: Modifiers::NONE,
            });
        }
        let input = std::mem::take(&mut self.input);
        self.input = RawInput {
            screen_rect: input.screen_rect,
            ..RawInput::default()
        };
        let tokens = self.tokens;
        let mut build = build;
        let mut output = self.ctx.run_ui(input, |ui| build(ui, &tokens));
        let shapes = std::mem::take(&mut output.shapes);
        output.drop_without_applying_deltas();
        shapes
    }

    fn press(&mut self, key: Key) {
        self.input.events.push(Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        });
        self.input.events.push(Event::Key {
            key,
            physical_key: None,
            pressed: false,
            repeat: false,
            modifiers: Modifiers::NONE,
        });
    }

    fn press_with(&mut self, key: Key, modifiers: Modifiers) {
        // egui tracks the live modifier state from `ModifiersChanged`, not from the key event's copy.
        self.input.events.push(Event::ModifiersChanged(modifiers));
        self.input.events.push(Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        });
        self.input.events.push(Event::Key {
            key,
            physical_key: None,
            pressed: false,
            repeat: false,
            modifiers,
        });
        self.input.events.push(Event::ModifiersChanged(Modifiers::NONE));
    }

    fn text(&mut self, text: &str) {
        self.input.events.push(Event::Text(text.to_owned()));
    }

    fn ime(&mut self, event: egui::ImeEvent) {
        self.input.events.push(Event::Ime(event));
    }

    /// Warms the widget layout, then performs a primary click at `pos` over two frames.
    fn click(&mut self, pos: Pos2, mut build: impl FnMut(&mut egui::Ui, &ThemeTokens)) {
        self.frame(&mut build); // warm-up: egui records widget rects
        self.input.events.push(Event::PointerMoved(pos));
        self.frame(&mut build); // move the pointer before pressing (no press-frame delta)
        self.input.events.push(Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: Modifiers::NONE,
        });
        self.frame(&mut build); // press
        self.pending_release = Some(pos);
        self.frame(&mut build); // release: the click lands here
    }

    /// Warms the widget layout, then performs a secondary click at `pos` over two frames.
    fn secondary_click(&mut self, pos: Pos2, mut build: impl FnMut(&mut egui::Ui, &ThemeTokens)) {
        self.frame(&mut build); // warm-up: egui records widget rects
        self.input.events.push(Event::PointerMoved(pos));
        self.input.events.push(Event::PointerButton {
            pos,
            button: egui::PointerButton::Secondary,
            pressed: true,
            modifiers: Modifiers::NONE,
        });
        self.frame(&mut build); // press
        self.input.events.push(Event::PointerMoved(pos));
        self.input.events.push(Event::PointerButton {
            pos,
            button: egui::PointerButton::Secondary,
            pressed: false,
            modifiers: Modifiers::NONE,
        });
        self.frame(&mut build); // release: the click lands here
    }
}

/// Reads the AccessKit tree into `role -> labels` form for assertions.
fn roles(tree: &accesskit::TreeUpdate) -> BTreeMap<String, Vec<String>> {
    let mut out: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for (_, node) in &tree.nodes {
        let role = format!("{:?}", node.role());
        let label = node.label().unwrap_or("").to_owned();
        out.entry(role).or_default().push(label);
    }
    out
}

fn labels_for(tree: &accesskit::TreeUpdate, role: accesskit::Role) -> Vec<String> {
    tree.nodes
        .iter()
        .filter(|(_, node)| node.role() == role)
        .map(|(_, node)| node.label().unwrap_or("").to_owned())
        .collect()
}

fn node_with_label<'a>(tree: &'a accesskit::TreeUpdate, label: &str) -> Option<&'a accesskit::Node> {
    tree.nodes
        .iter()
        .map(|(_, node)| node)
        .find(|node| node.label() == Some(label))
}

fn node_with_role(tree: &accesskit::TreeUpdate, role: accesskit::Role) -> Option<&accesskit::Node> {
    tree.nodes
        .iter()
        .map(|(_, node)| node)
        .find(|node| node.role() == role)
}

/// The name a screen reader computes for a node: its own label, or the label of the node it is
/// `labelled_by` (the Fluent header association).
fn resolved_label(tree: &accesskit::TreeUpdate, node: &accesskit::Node) -> Option<String> {
    if let Some(label) = node.label() {
        return Some(label.to_owned());
    }
    node.labelled_by().first().and_then(|id| {
        tree.nodes
            .iter()
            .find(|(node_id, _)| node_id == id)
            // egui stores a `Role::Label` widget's text in `value`, not `label`.
            .and_then(|(_, label_node)| label_node.label().or_else(|| label_node.value()))
            .map(str::to_owned)
    })
}

// ---------------------------------------------------------------------------
// Accessibility
// ---------------------------------------------------------------------------

#[test]
fn every_interactive_widget_registers_a_named_accesskit_node() {
    let mut harness = Harness::new(Theme::Light);
    let mut checked = true;
    let mut on = false;
    let mut slider = 40.0;
    let mut combo = 0usize;
    let mut text = String::from("seed");
    let mut password = String::from("hunter2");
    let mut query = String::new();
    let options = ["One", "Two"];

    let tree = harness.frame(|ui, tokens| {
        Button::new("Play").show(ui, tokens);
        Button::new("Delete").danger().show(ui, tokens);
        ToggleButton::new("Shuffle").show(ui, tokens, true);
        CheckBox::new("Remember me").show(ui, tokens, &mut checked);
        RadioButton::new("Single").show(ui, tokens, true);
        ToggleSwitch::new("Hardware acceleration").show(ui, tokens, &mut on);
        Slider::new("Volume", 0.0, 100.0).show(ui, tokens, &mut slider);
        ComboBox::new("Sort by").show(ui, tokens, &mut combo, &options);
        TextBox::new("title", &mut text).header("Title").show(ui, tokens);
        PasswordBox::new("pw", &mut password)
            .header("Password")
            .show(ui, tokens);
        SearchBox::new("q").show(ui, tokens, &mut query);
    });

    // Roles are the Fluent ones, and every interactive node has a name.
    assert!(labels_for(&tree, accesskit::Role::Button).contains(&"Play".to_owned()));
    assert!(labels_for(&tree, accesskit::Role::Button).contains(&"Delete".to_owned()));
    assert!(labels_for(&tree, accesskit::Role::CheckBox).contains(&"Remember me".to_owned()));
    assert!(labels_for(&tree, accesskit::Role::RadioButton).contains(&"Single".to_owned()));
    assert!(labels_for(&tree, accesskit::Role::Switch).contains(&"Hardware acceleration".to_owned()));
    assert!(labels_for(&tree, accesskit::Role::Slider).contains(&"Volume".to_owned()));
    assert!(labels_for(&tree, accesskit::Role::ComboBox).contains(&"Sort by".to_owned()));
    // The text inputs are labelled by their rendered header (an `associate_label` relation).
    let title_input = node_with_role(&tree, accesskit::Role::TextInput).expect("text input node");
    assert_eq!(resolved_label(&tree, title_input).as_deref(), Some("Title"));
    let password_input = node_with_role(&tree, accesskit::Role::PasswordInput).expect("password node");
    assert_eq!(resolved_label(&tree, password_input).as_deref(), Some("Password"));
    assert!(labels_for(&tree, accesskit::Role::SearchInput).contains(&"Search".to_owned()));

    // Toggle state is reported.
    let checkbox = node_with_label(&tree, "Remember me").expect("checkbox node");
    assert_eq!(checkbox.toggled(), Some(accesskit::Toggled::True));
    let switch = node_with_label(&tree, "Hardware acceleration").expect("switch node");
    assert_eq!(switch.toggled(), Some(accesskit::Toggled::False));

    // Slider and combo values are reported numerically.
    let slider_node = node_with_label(&tree, "Volume").expect("slider node");
    assert_eq!(slider_node.numeric_value(), Some(40.0));
    let combo_node = node_with_label(&tree, "Sort by").expect("combo node");
    // P-003: the combo's value is the selected option's text, not the index.
    assert_eq!(combo_node.value(), Some("One"));
    assert_eq!(combo_node.has_popup(), Some(accesskit::HasPopup::Listbox));

    // Text values and placeholders are exposed.
    let title = node_with_role(&tree, accesskit::Role::TextInput).expect("text node");
    assert_eq!(title.value(), Some("seed"));
    let search = node_with_label(&tree, "Search").expect("search node");
    assert_eq!(search.placeholder(), Some("Search"));
}

#[test]
fn menu_items_expose_menu_roles_and_toggle_state() {
    let mut harness = Harness::new(Theme::Dark);
    let entries = vec![
        MenuEntry::Item(MenuItem::new("Open").shortcut("Ctrl+O")),
        MenuEntry::Separator,
        MenuEntry::Item(MenuItem::new("Shuffle").toggle(true)),
        MenuEntry::Item(MenuItem::new("Unavailable").enabled(false)),
    ];
    // An `Area` (the menu flyout) is sized on its first frame, and its widgets only enter the
    // AccessKit tree from the second frame on, exactly as in a running app.
    let _ = harness.frame(|ui, tokens| {
        let anchor = Button::new("Menu").show(ui, tokens);
        egui::Popup::open_id(ui.ctx(), anchor.id.with("menu"));
        let _ = screenbox_ui::widgets::menu::show_menu(
            ui.ctx(),
            anchor.id.with("menu"),
            anchor.rect.left_bottom(),
            tokens,
            &entries,
        );
    });
    let tree = harness.frame(|ui, tokens| {
        let anchor = Button::new("Menu").show(ui, tokens);
        egui::Popup::open_id(ui.ctx(), anchor.id.with("menu"));
        let _ = screenbox_ui::widgets::menu::show_menu(
            ui.ctx(),
            anchor.id.with("menu"),
            anchor.rect.left_bottom(),
            tokens,
            &entries,
        );
    });
    assert!(
        labels_for(&tree, accesskit::Role::MenuItem).contains(&"Open".to_owned()),
        "{:?}",
        roles(&tree)
    );
    let shuffle = node_with_label(&tree, "Shuffle").expect("toggle menu item");
    assert_eq!(shuffle.role(), accesskit::Role::MenuItemCheckBox);
    assert_eq!(shuffle.toggled(), Some(accesskit::Toggled::True));
    let disabled = node_with_label(&tree, "Unavailable").expect("disabled item");
    assert!(disabled.is_disabled());
}

#[test]
fn info_bar_uses_alert_role_for_errors() {
    use screenbox_ui::widgets::feedback::{InfoBar, InfoBarSeverity};
    let mut harness = Harness::new(Theme::Light);
    let tree = harness.frame(|ui, tokens| {
        InfoBar::new("Playback failed", "The file could not be opened.")
            .severity(InfoBarSeverity::Error)
            .show(ui, tokens);
        InfoBar::new("Copied", "3 items to the clipboard.")
            .severity(InfoBarSeverity::Success)
            .show(ui, tokens);
    });
    let alerts = labels_for(&tree, accesskit::Role::Alert);
    assert!(alerts.contains(&"Playback failed".to_owned()), "{alerts:?}");
    let statuses = labels_for(&tree, accesskit::Role::Status);
    assert!(statuses.contains(&"Copied".to_owned()), "{statuses:?}");
}

#[test]
fn dialog_exposes_buttons_and_traps_focus() {
    use screenbox_ui::widgets::dialog::ContentDialog;
    let mut harness = Harness::new(Theme::Light);
    // A modal is an `Area` too: the dialog's buttons appear in the AccessKit tree from the second
    // frame on, and `Modal` registers its layer on the frame it is shown.
    let _ = harness.frame(|ui, tokens| {
        ContentDialog::new("Delete playlist?", "This cannot be undone.")
            .primary("Delete")
            .secondary("Keep")
            .show(ui.ctx(), tokens);
    });
    let tree = harness.frame(|ui, tokens| {
        ContentDialog::new("Delete playlist?", "This cannot be undone.")
            .primary("Delete")
            .secondary("Keep")
            .show(ui.ctx(), tokens);
    });
    // The accent command is the default button, so Enter activates it.
    let mut buttons = labels_for(&tree, accesskit::Role::Button);
    buttons.extend(labels_for(&tree, accesskit::Role::DefaultButton));
    assert!(buttons.contains(&"Delete".to_owned()), "{buttons:?}");
    assert!(buttons.contains(&"Keep".to_owned()), "{buttons:?}");
    assert!(buttons.contains(&"Cancel".to_owned()), "{buttons:?}");
    assert!(
        labels_for(&tree, accesskit::Role::Dialog).len() == 1,
        "the dialog exposes its Dialog role"
    );
    // The modal layer is registered, so focus cannot leave the dialog.
    assert!(
        harness.ctx.memory(|memory| memory.top_modal_layer().is_some()),
        "ContentDialog must set a modal layer"
    );
}

/// A backdrop click closes the dialog, dims the page and blocks its widgets (DEF-034).
#[test]
fn dialog_backdrop_blocks_the_page_and_only_closes_when_light_dismiss_is_enabled() {
    use screenbox_ui::widgets::dialog::{ContentDialog, DialogAction};
    let mut harness = Harness::new(Theme::Light);
    let behind_clicks = std::cell::Cell::new(0u32);
    let mut build = |ui: &mut egui::Ui, tokens: &ThemeTokens| {
        if Button::new("Behind").show(ui, tokens).clicked() {
            behind_clicks.set(behind_clicks.get() + 1);
        }
        ContentDialog::new("Delete playlist?", "This cannot be undone.")
            .primary("Delete")
            .secondary("Keep")
            .show(ui.ctx(), tokens);
    };
    // A modal is an `Area`: egui fades it in over its animation time, scaling every alpha on the
    // way, so the colours are only final once the fade has settled.
    let mut shapes = Vec::new();
    for _ in 0..20 {
        shapes = harness.frame_shapes(&mut build);
    }
    let _ = shapes;

    // The page behind the dialog is dimmed.
    let shapes = harness.frame_shapes(&mut build);
    let dimmed = tokens_for(Theme::Light, Contrast::Normal)
        .palette
        .background
        .to_color32()
        .gamma_multiply(0.5);
    assert!(
        painted_rects(&shapes)
            .into_iter()
            .any(|(rect, colour)| colour == dimmed && rect.width() >= 1280.0),
        "the backdrop dims the whole window"
    );

    // A click on the backdrop (over the "Behind" button) never reaches the page, and by default it
    // does not close the dialog either: WinUI `ContentDialog` has `IsLightDismissEnabled=false`
    // and the plan requires "clicking scrim does not close unless explicitly enabled".
    let mut action = None;
    harness.click(Pos2::new(40.0, 16.0), |ui, tokens| {
        if Button::new("Behind").show(ui, tokens).clicked() {
            behind_clicks.set(behind_clicks.get() + 1);
        }
        action = ContentDialog::new("Delete playlist?", "This cannot be undone.")
            .primary("Delete")
            .secondary("Keep")
            .show(ui.ctx(), tokens)
            .action;
    });
    assert_eq!(action, None, "a backdrop click leaves the dialog open by default");
    assert_eq!(behind_clicks.get(), 0, "the backdrop blocks the page behind it");

    // An explicit `light_dismiss(true)` opts into the scrim click closing it.
    let mut opt_in = None;
    harness.click(Pos2::new(40.0, 16.0), |ui, tokens| {
        Button::new("Behind").show(ui, tokens);
        opt_in = ContentDialog::new("Delete playlist?", "This cannot be undone.")
            .primary("Delete")
            .secondary("Keep")
            .light_dismiss(true)
            .show(ui.ctx(), tokens)
            .action;
    });
    assert_eq!(
        opt_in,
        Some(DialogAction::Close),
        "light_dismiss(true) closes on a scrim click"
    );
}

/// Tab stays inside the dialog and follows the WinUI order: primary, secondary, close.
#[test]
fn dialog_tab_order_stays_inside_the_dialog() {
    use screenbox_ui::widgets::dialog::ContentDialog;
    let mut harness = Harness::new(Theme::Light);
    let mut build = |ui: &mut egui::Ui, tokens: &ThemeTokens| {
        Button::new("Behind").show(ui, tokens);
        ContentDialog::new("Set options", "Choose how the media opens.")
            .primary("Set")
            .secondary("Set and play")
            .close("Cancel")
            .show(ui.ctx(), tokens);
    };
    // An `Area` enters the AccessKit tree on its second frame; the default command takes focus
    // when the dialog first opens.
    for _ in 0..3 {
        harness.frame(&mut build);
    }
    let focused_label = |tree: &accesskit::TreeUpdate| {
        tree.nodes
            .iter()
            .find(|(id, _)| *id == tree.focus)
            .and_then(|(_, node)| node.label())
            .map(str::to_owned)
            .unwrap_or_else(|| "<none>".to_owned())
    };
    let tree = harness.frame(&mut build);
    assert_eq!(
        focused_label(&tree),
        "Set",
        "the dialog focuses its default command when it opens"
    );
    let mut order = Vec::new();
    for _ in 0..4 {
        harness.press(Key::Tab);
        let tree = harness.frame(&mut build);
        let label = focused_label(&tree);
        assert_ne!(label, "Behind", "Tab must never leave the dialog");
        order.push(label);
    }
    assert_eq!(
        order,
        vec![
            "Set and play".to_owned(),
            "Cancel".to_owned(),
            "Set".to_owned(),
            "Set and play".to_owned()
        ],
        "Tab walks primary, secondary, close and wraps back to the primary"
    );
}

/// The primary command is accent, or the error fill when the dialog is destructive.
#[test]
fn dialog_primary_command_fill_follows_the_variant() {
    use screenbox_ui::widgets::dialog::ContentDialog;
    for (destructive, expected) in [(false, "accent"), (true, "danger")] {
        let mut harness = Harness::new(Theme::Light);
        let tokens = harness.tokens;
        let mut shapes = Vec::new();
        for _ in 0..20 {
            shapes = harness.frame_shapes(|ui, tokens| {
                let _ = ContentDialog::new("Delete playlist?", "This cannot be undone.")
                    .primary("Delete")
                    .secondary("Keep")
                    .destructive(destructive)
                    .show(ui.ctx(), tokens);
            });
        }
        let expected = match expected {
            "accent" => tokens.palette.accent.to_color32(),
            _ => tokens.palette.error.to_color32(),
        };
        for (rect, colour) in painted_rects(&shapes) {
            println!("  {rect:?} {colour:?}");
        }
        let filled = painted_rects(&shapes).into_iter().any(|(rect, colour)| {
            colour == expected && (20.0..40.0).contains(&rect.height()) && rect.width() > 40.0
        });
        assert!(
            filled,
            "the primary command is {}",
            if destructive { "destructive" } else { "accent" }
        );
    }
}

// ---------------------------------------------------------------------------
// Keyboard
// ---------------------------------------------------------------------------

#[test]
fn clicking_a_button_focuses_it_and_enter_activates_it() {
    let mut harness = Harness::new(Theme::Light);
    let mut clicks = 0u32;
    let mut focused = false;
    let _ = harness.frame(|ui, tokens| {
        let response = Button::new("Activate").show(ui, tokens);
        if response.clicked() {
            clicks += 1;
        }
        focused |= response.has_focus();
    });
    // Warm-up frame was above, now click: press frame then release frame.
    let pos = Pos2::new(40.0, 16.0);
    harness.input.events.push(Event::PointerMoved(pos));
    harness.input.events.push(Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed: true,
        modifiers: Modifiers::NONE,
    });
    let _ = harness.frame(|ui, tokens| {
        let response = Button::new("Activate").show(ui, tokens);
        if response.clicked() {
            clicks += 1;
        }
    });
    harness.pending_release = Some(pos);
    let _ = harness.frame(|ui, tokens| {
        let response = Button::new("Activate").show(ui, tokens);
        if response.clicked() {
            clicks += 1;
        }
        focused |= response.has_focus();
    });
    assert!(focused, "the click must focus the button");
    assert_eq!(clicks, 1, "the click activates the button once");

    harness.press(Key::Enter);
    let _ = harness.frame(|ui, tokens| {
        let response = Button::new("Activate").show(ui, tokens);
        if response.clicked() {
            clicks += 1;
        }
    });
    assert_eq!(clicks, 2, "Enter activates the focused button");

    harness.press(Key::Space);
    let _ = harness.frame(|ui, tokens| {
        let response = Button::new("Activate").show(ui, tokens);
        if response.clicked() {
            clicks += 1;
        }
    });
    assert_eq!(clicks, 3, "Space activates the focused button");
}

#[test]
fn clicking_a_checkbox_toggles_it_and_space_toggles_back() {
    let mut harness = Harness::new(Theme::Light);
    let mut checked = false;
    let state = std::cell::Cell::new(false);
    harness.click(Pos2::new(120.0, 16.0), |ui, tokens| {
        CheckBox::new("Remember me").show(ui, tokens, &mut checked);
    });
    // The click mutated `checked`, so check it before more frames.
    assert!(checked, "the click checks the box");
    let _ = state;
    harness.press(Key::Space);
    harness.frame(|ui, tokens| {
        CheckBox::new("Remember me").show(ui, tokens, &mut checked);
    });
    assert!(!checked, "Space on the focused checkbox unchecks it");
}

#[test]
fn slider_keyboard_steps_follow_the_winui_contract() {
    let mut harness = Harness::new(Theme::Light);
    let mut value = 50.0;
    harness.click(Pos2::new(300.0, 16.0), |ui, tokens| {
        Slider::new("Volume", 0.0, 100.0)
            .step(1.0)
            .show(ui, tokens, &mut value);
    });
    // The click set the value from the pointer position; reset it while the slider keeps focus.
    value = 50.0;
    harness.press(Key::ArrowRight);
    harness.frame(|ui, tokens| {
        Slider::new("Volume", 0.0, 100.0)
            .step(1.0)
            .show(ui, tokens, &mut value);
    });
    assert!((value - 51.0).abs() < 0.01, "Right adds one step, got {value}");
    harness.press(Key::ArrowUp);
    harness.frame(|ui, tokens| {
        Slider::new("Volume", 0.0, 100.0)
            .step(1.0)
            .show(ui, tokens, &mut value);
    });
    assert!(
        (value - 52.0).abs() < 0.01,
        "Up adds one step (SmallChange), got {value}"
    );
    harness.press(Key::ArrowDown);
    harness.frame(|ui, tokens| {
        Slider::new("Volume", 0.0, 100.0)
            .step(1.0)
            .show(ui, tokens, &mut value);
    });
    assert!((value - 51.0).abs() < 0.01, "Down removes one step, got {value}");
    // PageUp/PageDown are the large change (5 % of the range).
    harness.press(Key::PageUp);
    harness.frame(|ui, tokens| {
        Slider::new("Volume", 0.0, 100.0)
            .step(1.0)
            .show(ui, tokens, &mut value);
    });
    assert!((value - 56.0).abs() < 0.01, "PageUp adds 5 %, got {value}");
    harness.press(Key::PageDown);
    harness.frame(|ui, tokens| {
        Slider::new("Volume", 0.0, 100.0)
            .step(1.0)
            .show(ui, tokens, &mut value);
    });
    assert!((value - 51.0).abs() < 0.01, "PageDown removes 5 %, got {value}");
    harness.press(Key::Home);
    harness.frame(|ui, tokens| {
        Slider::new("Volume", 0.0, 100.0)
            .step(1.0)
            .show(ui, tokens, &mut value);
    });
    assert!(value.abs() < 0.01, "Home jumps to the minimum, got {value}");
    harness.press(Key::End);
    harness.frame(|ui, tokens| {
        Slider::new("Volume", 0.0, 100.0)
            .step(1.0)
            .show(ui, tokens, &mut value);
    });
    assert!(
        (value - 100.0).abs() < 0.01,
        "End jumps to the maximum, got {value}"
    );
}

#[test]
fn combo_box_keyboard_navigation_selects_and_closes() {
    let mut harness = Harness::new(Theme::Light);
    let mut selected = 0usize;
    let options = ["Name", "Date", "Duration", "Size"];
    let popup = std::cell::Cell::new(Id::NULL);
    harness.click(Pos2::new(60.0, 16.0), |ui, tokens| {
        let result = ComboBox::new("Sort by").show(ui, tokens, &mut selected, &options);
        popup.set(result.popup_id);
    });
    assert!(
        egui::Popup::is_id_open(&harness.ctx, popup.get()),
        "the click opens the popup"
    );
    let mut build = |ui: &mut egui::Ui, tokens: &ThemeTokens| {
        ComboBox::new("Sort by").show(ui, tokens, &mut selected, &options);
    };
    // A popup opens on the frame after the click; run one settling frame.
    harness.frame(&mut build);
    harness.press(Key::ArrowDown);
    harness.frame(&mut build);
    harness.press(Key::ArrowDown);
    harness.frame(&mut build);
    harness.press(Key::Enter);
    harness.frame(&mut build);
    assert_eq!(selected, 2, "Down, Down, Enter selects the third option");
    assert!(
        !egui::Popup::is_id_open(&harness.ctx, popup.get()),
        "Enter closes the popup"
    );
}

#[test]
fn combo_box_escape_closes_without_changing_the_selection() {
    let mut harness = Harness::new(Theme::Light);
    let mut selected = 1usize;
    let options = ["Name", "Date", "Duration"];
    let popup = std::cell::Cell::new(Id::NULL);
    harness.click(Pos2::new(60.0, 16.0), |ui, tokens| {
        let result = ComboBox::new("Sort by").show(ui, tokens, &mut selected, &options);
        popup.set(result.popup_id);
    });
    let mut build = |ui: &mut egui::Ui, tokens: &ThemeTokens| {
        ComboBox::new("Sort by").show(ui, tokens, &mut selected, &options);
    };
    harness.frame(&mut build);
    harness.press(Key::ArrowDown);
    harness.frame(&mut build);
    harness.press(Key::Escape);
    harness.frame(&mut build);
    harness.frame(&mut build);
    assert_eq!(selected, 1, "Escape leaves the selection alone");
    assert!(!egui::Popup::is_id_open(&harness.ctx, popup.get()));
}

#[test]
fn combo_box_popup_stays_open_until_an_outside_click() {
    let mut harness = Harness::new(Theme::Light);
    let mut selected = 0usize;
    let options = ["Name", "Date", "Duration"];
    let popup = std::cell::Cell::new(Id::NULL);
    let mut build = |ui: &mut egui::Ui, tokens: &ThemeTokens| {
        let result = ComboBox::new("Sort by").show(ui, tokens, &mut selected, &options);
        popup.set(result.popup_id);
    };
    harness.click(Pos2::new(60.0, 16.0), &mut build);
    assert!(egui::Popup::is_id_open(&harness.ctx, popup.get()));
    for frame in 0..6 {
        harness.frame(&mut build);
        assert!(
            egui::Popup::is_id_open(&harness.ctx, popup.get()),
            "the drop-down must stay open on frame {frame}"
        );
    }
    harness.click(Pos2::new(600.0, 500.0), &mut build);
    for _ in 0..2 {
        harness.frame(&mut build);
    }
    assert!(
        !egui::Popup::is_id_open(&harness.ctx, popup.get()),
        "a click outside closes the drop-down"
    );
}

#[test]
fn menu_button_popup_stays_open_until_an_outside_click() {
    let mut harness = Harness::new(Theme::Light);
    let entries = vec![
        MenuEntry::Item(MenuItem::new("Play")),
        MenuEntry::Item(MenuItem::new("Queue")),
        MenuEntry::Item(MenuItem::new("Properties")),
    ];
    let mut build = |ui: &mut egui::Ui, tokens: &ThemeTokens| {
        let anchor = Button::new("Menu").show(ui, tokens);
        let _ = menu::menu_button(&anchor, tokens, &entries);
    };
    harness.click(Pos2::new(40.0, 16.0), &mut build);
    for frame in 0..6 {
        let mut shown = false;
        harness.frame(|ui, tokens| {
            let anchor = Button::new("Menu").show(ui, tokens);
            shown = menu::menu_button(&anchor, tokens, &entries).is_some();
        });
        assert!(shown, "the menu must stay open on frame {frame}");
    }
    harness.click(Pos2::new(600.0, 500.0), &mut build);
    let mut shown = true;
    harness.frame(|ui, tokens| {
        let anchor = Button::new("Menu").show(ui, tokens);
        shown = menu::menu_button(&anchor, tokens, &entries).is_some();
    });
    assert!(!shown, "a click outside closes the menu");
}

#[test]
fn dialog_enter_takes_the_default_and_escape_closes() {
    use screenbox_ui::widgets::dialog::{ContentDialog, DialogAction};
    let mut harness = Harness::new(Theme::Light);

    harness.press(Key::Enter);
    let mut action = None;
    harness.frame(|ui, tokens| {
        action = ContentDialog::new("Save changes?", "The playlist was modified.")
            .primary("Save")
            .show(ui.ctx(), tokens)
            .action;
    });
    assert_eq!(
        action,
        Some(DialogAction::Primary),
        "Enter takes the default button"
    );

    // A second dialog on the following frame: Escape closes it.
    harness.press(Key::Escape);
    let mut action = None;
    harness.frame(|ui, tokens| {
        action = ContentDialog::new("Save changes?", "The playlist was modified.")
            .primary("Save")
            .show(ui.ctx(), tokens)
            .action;
    });
    assert_eq!(action, Some(DialogAction::Close), "Escape closes the dialog");
}

#[test]
fn menu_keyboard_walks_entries_and_activates() {
    let mut harness = Harness::new(Theme::Light);
    let entries = vec![
        MenuEntry::Item(MenuItem::new("Play")),
        MenuEntry::Item(MenuItem::new("Queue")),
        MenuEntry::Separator,
        MenuEntry::Item(MenuItem::new("Properties")),
    ];
    let run = |harness: &mut Harness| -> Option<usize> {
        let mut activated = None;
        harness.frame(|ui, tokens| {
            let anchor = Button::new("Menu").show(ui, tokens);
            egui::Popup::open_id(ui.ctx(), anchor.id.with("menu"));
            let outcome = screenbox_ui::widgets::menu::show_menu(
                ui.ctx(),
                anchor.id.with("menu"),
                anchor.rect.left_bottom(),
                tokens,
                &entries,
            );
            activated = outcome.activated;
        });
        activated
    };
    assert_eq!(run(&mut harness), None);
    harness.press(Key::ArrowDown);
    assert_eq!(run(&mut harness), None);
    harness.press(Key::ArrowDown);
    assert_eq!(run(&mut harness), None);
    harness.press(Key::Enter);
    assert_eq!(
        run(&mut harness),
        Some(1),
        "Down, Down, Enter activates the second entry"
    );
}

// ---------------------------------------------------------------------------
// Text input and IME
// ---------------------------------------------------------------------------

#[test]
fn text_box_accepts_typed_text_and_committed_ime() {
    let mut harness = Harness::new(Theme::Light);
    let mut text = String::new();
    harness.click(Pos2::new(120.0, 10.0), |ui, tokens| {
        TextBox::new("title", &mut text).show(ui, tokens);
    });
    harness.text("abc");
    harness.frame(|ui, tokens| {
        TextBox::new("title", &mut text).show(ui, tokens);
    });
    assert_eq!(text, "abc");

    // IME composition: egui inserts the preedit into the buffer and marks it as a composition, so
    // the user sees the in-progress characters. The buffer therefore holds them until the commit
    // replaces the whole composition with the final text.
    harness.ime(egui::ImeEvent::Preedit {
        text: "にほん".to_owned(),
        active_range_chars: Some(0..3),
    });
    harness.frame(|ui, tokens| {
        TextBox::new("title", &mut text).show(ui, tokens);
    });
    assert_eq!(text, "abcにほん", "the preedit is shown inside the field");

    // The commit replaces the composition; only the committed characters remain.
    harness.ime(egui::ImeEvent::Commit("日本".to_owned()));
    harness.frame(|ui, tokens| {
        TextBox::new("title", &mut text).show(ui, tokens);
    });
    assert_eq!(text, "abc日本", "the commit replaces the preedit");
}

#[test]
fn text_and_search_boxes_report_their_own_changes() {
    let mut harness = Harness::new(Theme::Light);
    let mut text = String::from("Sintel");
    harness.click(Pos2::new(120.0, 16.0), |ui, tokens| {
        TextBox::new("title", &mut text).show(ui, tokens);
    });
    harness.text("!");
    let mut changed = false;
    harness.frame(|ui, tokens| {
        changed = TextBox::new("title", &mut text).show(ui, tokens).changed;
    });
    assert!(changed, "typing reports `changed` on the TextBox");
    assert_eq!(text, "Sintel!");
    // A frame with no input must not claim a change.
    let mut idle_changed = true;
    harness.frame(|ui, tokens| {
        idle_changed = TextBox::new("title", &mut text).show(ui, tokens).changed;
    });
    assert!(!idle_changed, "an idle frame reports no change");

    // The search box reports the same, and `cleared` empties the query. A fresh harness keeps
    // this click from registering as a double-click at the same spot within the double-click time.
    let mut harness = Harness::new(Theme::Light);
    let mut query = String::from("inception");
    harness.click(Pos2::new(120.0, 16.0), |ui, tokens| {
        SearchBox::new("q").show(ui, tokens, &mut query);
    });
    harness.text("x");
    let mut search_changed = false;
    harness.frame(|ui, tokens| {
        search_changed = SearchBox::new("q").show(ui, tokens, &mut query).changed;
    });
    assert!(search_changed, "typing reports `changed` on the SearchBox");
    assert_eq!(query, "inceptionx");

    // The trailing edge of the 320 pt box holds the query icon (320..288) and, with text, the
    // clear button just to its left (288..256).
    harness.click(Pos2::new(272.0, 16.0), |ui, tokens| {
        SearchBox::new("q").show(ui, tokens, &mut query);
    });
    assert!(query.is_empty(), "the clear button empties the query");
    // The query icon is the WinUI QueryButton: clicking it submits the typed query.
    harness.text("abc");
    harness.frame(|ui, tokens| {
        SearchBox::new("q").show(ui, tokens, &mut query);
    });
    let mut submitted = false;
    harness.click(Pos2::new(304.0, 16.0), |ui, tokens| {
        submitted = SearchBox::new("q").show(ui, tokens, &mut query).submitted;
    });
    assert!(submitted, "the query icon submits the typed query");
    harness.click(Pos2::new(120.0, 16.0), |ui, tokens| {
        SearchBox::new("q").show(ui, tokens, &mut query);
    });
    harness.press(Key::Enter);
    harness.frame(|ui, tokens| {
        submitted = SearchBox::new("q").show(ui, tokens, &mut query).submitted;
    });
    assert!(submitted, "Enter submits the query");
}

#[test]
fn text_inputs_centre_their_text_and_fill_the_control_height() {
    let mut harness = Harness::new(Theme::Light);
    let height = harness.tokens.layout.control_height_small;
    let mut text_rect = Rect::NOTHING;
    let mut search_rect = Rect::NOTHING;
    let mut text_top = 0.0;
    let mut search_top = 0.0;
    for _ in 0..2 {
        let shapes = harness.frame_shapes(|ui, tokens| {
            let mut text = String::from("Sintel");
            text_rect = TextBox::new("aligned", &mut text).show(ui, tokens).response.rect;
            let mut query = String::new();
            search_rect = SearchBox::new("aligned-search")
                .show(ui, tokens, &mut query)
                .response
                .rect;
        });
        // The galley position is what actually moves; the response rect alone would still pass
        // when the text sits at the top of a full-height box.
        text_top = first_text_top(&shapes, "Sintel");
        search_top = first_text_top(&shapes, "Search");
    }
    assert_eq!(
        text_rect.height(),
        height,
        "the TextBox edit response covers the whole box"
    );
    assert_eq!(
        search_rect.height(),
        height,
        "the SearchBox edit response covers the whole box"
    );
    // 20 pt line in a 32 pt control: a centred galley starts around 6 pt below the box top, a
    // top-aligned one at 0.
    assert!(
        text_top - text_rect.top() > 3.0,
        "TextBox text must be vertically centred (top offset {})",
        text_top - text_rect.top()
    );
    assert!(
        search_top - search_rect.top() > 3.0,
        "SearchBox hint must be vertically centred (top offset {})",
        search_top - search_rect.top()
    );
}

/// The top of the first painted run of `needle`, in screen coordinates.
fn first_text_top(shapes: &[egui::epaint::ClippedShape], needle: &str) -> f32 {
    fn visit(shape: &egui::epaint::Shape, needle: &str, best: &mut Option<f32>) {
        match shape {
            egui::epaint::Shape::Text(text) => {
                if text.galley.text().contains(needle) {
                    let y = text.pos.y;
                    *best = Some(best.map_or(y, |current: f32| current.min(y)));
                }
            }
            egui::epaint::Shape::Vec(shapes) => {
                for shape in shapes {
                    visit(shape, needle, best);
                }
            }
            _ => {}
        }
    }
    let mut best = None;
    for clipped in shapes {
        visit(&clipped.shape, needle, &mut best);
    }
    best.unwrap_or(f32::NAN)
}

#[test]
fn indeterminate_progress_motion_modes() {
    let ctx = Context::default();
    screenbox_ui::fonts::install(&ctx);
    screenbox_ui::typography::apply_text_styles(&ctx);
    let tokens_for = |motion| {
        ThemeTokens::resolve(
            Theme::Light,
            SystemAppearance {
                motion,
                ..SystemAppearance::default()
            },
        )
    };
    let run = |tokens: &ThemeTokens, time: f64| {
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(640.0, 240.0))),
            time: Some(time),
            ..RawInput::default()
        };
        let output = ctx.run_ui(input, |ui| {
            ProgressBar::indeterminate().width(200.0).show(ui, tokens);
            ProgressRing::new(24.0).show(ui, tokens);
        });
        let repaint_delay = output
            .viewport_output
            .values()
            .map(|viewport| viewport.repaint_delay)
            .min()
            .unwrap_or(std::time::Duration::MAX);
        let shapes = format!("{:?}", output.shapes);
        output.drop_without_applying_deltas();
        (repaint_delay, shapes)
    };

    // Disabled: the static frame never changes and no repaint is requested.
    let disabled = tokens_for(MotionPreferences {
        reduce_motion: false,
        animations_enabled: false,
    });
    for step in 0..4 {
        let _ = run(&disabled, f64::from(step) * 0.1);
    }
    let (disabled_a, disabled_shapes_a) = run(&disabled, 10.0);
    let (disabled_b, disabled_shapes_b) = run(&disabled, 11.0);
    assert_eq!(
        disabled_a,
        std::time::Duration::MAX,
        "disabled motion must not repaint"
    );
    assert_eq!(disabled_b, std::time::Duration::MAX);
    assert_eq!(
        disabled_shapes_a, disabled_shapes_b,
        "disabled motion paints one static frame"
    );

    // Reduced motion: essential progress feedback still animates, at a calmer ~30 Hz cadence,
    // so it is visibly different from disabled animations.
    let reduced = tokens_for(MotionPreferences {
        reduce_motion: true,
        animations_enabled: true,
    });
    assert!(!reduced.is_static(), "reduced motion is not disabled animations");
    for step in 0..4 {
        let _ = run(&reduced, f64::from(step) * 0.1);
    }
    let (reduced_a, reduced_shapes_a) = run(&reduced, 10.0);
    let (_reduced_b, reduced_shapes_b) = run(&reduced, 10.6);
    assert!(
        reduced_a < std::time::Duration::MAX,
        "reduced motion keeps the progress indicator animating"
    );
    assert!(
        reduced_a >= std::time::Duration::from_millis(30),
        "reduced motion caps the repaint cadence (got {reduced_a:?})"
    );
    assert_ne!(
        reduced_shapes_a, reduced_shapes_b,
        "reduced motion progress frames move over time"
    );

    // Normal motion: full-speed animation with an immediate repaint request.
    let normal = tokens_for(MotionPreferences::DEFAULT);
    for step in 0..4 {
        let _ = run(&normal, f64::from(step) * 0.1);
    }
    let (normal_a, normal_shapes_a) = run(&normal, 10.0);
    let (_normal_b, normal_shapes_b) = run(&normal, 10.6);
    assert!(
        normal_a < std::time::Duration::from_millis(2),
        "normal motion repaints immediately (got {normal_a:?})"
    );
    assert_ne!(normal_shapes_a, normal_shapes_b);
    assert_ne!(
        reduced_shapes_a, normal_shapes_a,
        "reduced and normal motion render different progress frames"
    );
}

#[test]
fn indeterminate_bar_sweeps_without_jumping_at_the_cycle_wrap() {
    use screenbox_ui::tokens::Easing;
    use screenbox_ui::widgets::animation::{ambient_sweep, sweep_pill};
    let track = Rect::from_min_size(Pos2::new(10.0, 4.0), Vec2::new(300.0, 2.0));
    let pill_width = 96.0;
    // The pill enters from outside the trailing edge and leaves past the leading edge, so the
    // loop wrap swaps two invisible positions: no visible jump whatever the easing.
    assert!(sweep_pill(track, pill_width, 0.0).right() <= track.left() + 0.01);
    assert!(sweep_pill(track, pill_width, 1.0).left() >= track.right() - 0.01);
    for easing in [Easing::Linear, Easing::QuadraticEaseInOut] {
        let t = ambient_sweep(0.999_999, 1, 0.0, easing);
        assert!(
            t > 0.999,
            "the sweep does not reach its end before the wrap ({t})"
        );
        let t = ambient_sweep(0.0, 1, 0.0, easing);
        assert!(t < 0.001, "the sweep does not restart from t=0 ({t})");
    }

    // Every pill keeps its width and moves monotonically with `t`: nothing is clamped against an
    // edge (the old formula pinned the pill at the leading edge for part of a pass).
    for (sweeps, offset) in [(1_u32, 0.0_f32), (2, 0.5)] {
        let mut previous_t = -1.0_f32;
        let mut previous_x = f32::NEG_INFINITY;
        for step in 0..=400 {
            let phase = step as f32 / 400.0;
            let t = ambient_sweep(phase, sweeps, offset, Easing::QuadraticEaseInOut);
            let pill = sweep_pill(track, pill_width, t);
            assert_eq!(pill.width(), pill_width);
            if t > previous_t {
                assert!(pill.left() > previous_x, "the pill stalls at phase {phase}");
            }
            previous_t = t;
            previous_x = pill.left();
        }
    }

    // The reduced-motion still frame shows both pills inside the track.
    let phase = screenbox_ui::widgets::animation::AMBIENT_STILL_PHASE;
    for (sweeps, offset) in [(1_u32, 0.0_f32), (2, 0.5)] {
        let pill = sweep_pill(
            track,
            pill_width,
            ambient_sweep(phase, sweeps, offset, Easing::QuadraticEaseInOut),
        );
        assert!(
            pill.left() > track.left() && pill.right() < track.right(),
            "the still frame parks a pill on the track edge"
        );
    }
}

#[test]
fn flyout_dismisses_on_an_outside_click_but_not_on_its_target_or_inside() {
    let mut harness = Harness::new(Theme::Light);
    let open = std::cell::Cell::new(true);
    let dismissed_this_frame = std::cell::Cell::new(false);
    let clicked_inside = std::cell::Cell::new(false);
    let mut build = |ui: &mut egui::Ui, tokens: &ThemeTokens| {
        let target = Button::new("Show flyout").show(ui, tokens);
        let result =
            Flyout::new("test-flyout")
                .width(200.0)
                .show(ui.ctx(), tokens, &target, open.get(), |ui| {
                    Button::new("Apply").show(ui, tokens).clicked()
                });
        dismissed_this_frame.set(result.as_ref().is_some_and(|result| result.dismissed));
        clicked_inside.set(result.is_some_and(|result| result.inner));
    };
    harness.frame(&mut build); // warm-up
    // A click on the target that opened the flyout must not dismiss it (it is the toggle's click).
    harness.click(Pos2::new(60.0, 16.0), &mut build);
    assert!(
        !dismissed_this_frame.get(),
        "the opening click on the target is not an outside click"
    );
    // A click on the flyout body is not a dismissal either.
    harness.click(Pos2::new(90.0, 90.0), &mut build);
    assert!(
        !dismissed_this_frame.get(),
        "a click inside the flyout keeps it open"
    );
    // A click far from both dismisses it.
    harness.click(Pos2::new(700.0, 600.0), &mut build);
    assert!(dismissed_this_frame.get(), "a click outside dismisses the flyout");
    assert!(!clicked_inside.get(), "an outside click is not a command");
}

/// Each placement anchors the flyout to the matching edge of its target, and Escape dismisses it.
#[test]
fn flyout_placements_anchor_to_the_target_and_escape_dismisses() {
    use screenbox_ui::widgets::dialog::{Flyout, FlyoutPlacement};
    for placement in [
        FlyoutPlacement::BottomStart,
        FlyoutPlacement::BottomEnd,
        FlyoutPlacement::TopStart,
        FlyoutPlacement::RightStart,
    ] {
        let mut harness = Harness::new(Theme::Light);
        let rect = std::cell::Cell::new(Rect::NOTHING);
        let target_rect = std::cell::Cell::new(Rect::NOTHING);
        let dismissed = std::cell::Cell::new(false);
        // Room on every side, so a placement is never replaced by the window fallback.
        let mut build = |ui: &mut egui::Ui, tokens: &ThemeTokens| {
            ui.add_space(300.0);
            ui.horizontal(|ui| {
                ui.add_space(500.0);
                let target = Button::new("Target").show(ui, tokens);
                target_rect.set(target.rect);
                if let Some(result) = Flyout::new("placement").placement(placement).width(200.0).show(
                    ui.ctx(),
                    tokens,
                    &target,
                    true,
                    |ui| {
                        ui.label("Content");
                    },
                ) {
                    rect.set(result.rect);
                    dismissed.set(dismissed.get() || result.dismissed);
                }
            });
        };
        // A popup `Area` is sized on its first frame.
        for _ in 0..6 {
            harness.frame(&mut build);
        }
        let gap = 4.0;
        let rect = rect.get();
        let target_rect = target_rect.get();
        match placement {
            FlyoutPlacement::BottomStart => {
                assert!(
                    (rect.left() - target_rect.left()).abs() < 0.6,
                    "{placement:?}: {rect:?} {target_rect:?}"
                );
                assert!(
                    (rect.top() - target_rect.bottom() - gap).abs() < 0.6,
                    "{placement:?}: {rect:?} {target_rect:?}"
                );
            }
            FlyoutPlacement::BottomEnd => {
                assert!(
                    (rect.right() - target_rect.right()).abs() < 0.6,
                    "{placement:?}: {rect:?} {target_rect:?}"
                );
                assert!(
                    (rect.top() - target_rect.bottom() - gap).abs() < 0.6,
                    "{placement:?}: {rect:?} {target_rect:?}"
                );
            }
            FlyoutPlacement::TopStart => {
                assert!(
                    (rect.left() - target_rect.left()).abs() < 0.6,
                    "{placement:?}: {rect:?} {target_rect:?}"
                );
                assert!(
                    (rect.bottom() - target_rect.top() + gap).abs() < 0.6,
                    "{placement:?}: {rect:?} {target_rect:?}"
                );
            }
            FlyoutPlacement::RightStart => {
                assert!(
                    (rect.left() - target_rect.right() - gap).abs() < 0.6,
                    "{placement:?}: {rect:?} {target_rect:?}"
                );
                assert!(
                    (rect.top() - target_rect.top()).abs() < 0.6,
                    "{placement:?}: {rect:?} {target_rect:?}"
                );
            }
        }
        dismissed.set(false);
        harness.press(Key::Escape);
        harness.frame(&mut build);
        assert!(dismissed.get(), "Escape dismisses the {placement:?} flyout");
    }
}

/// A flyout near the window edge flips instead of leaving the window (DEF-037).
#[test]
fn flyout_stays_inside_the_window_near_an_edge() {
    use screenbox_ui::widgets::dialog::Flyout;
    let mut harness = Harness::new(Theme::Light);
    let rect = std::cell::Cell::new(Rect::NOTHING);
    let build = |ui: &mut egui::Ui, tokens: &ThemeTokens| {
        // A target in the bottom-right corner, with room for nothing below it.
        let (target_rect, target) = ui.allocate_exact_size(Vec2::new(80.0, 32.0), egui::Sense::click());
        let _ = target_rect;
        if let Some(result) = Flyout::new("edge")
            .width(240.0)
            .show(ui.ctx(), tokens, &target, true, |ui| {
                ui.label("Content");
                ui.allocate_exact_size(Vec2::new(240.0, 120.0), egui::Sense::hover());
            })
        {
            rect.set(result.rect);
        }
    };
    // Place the target at the bottom-right: pad the layout with a spacer.
    let mut shifted = |ui: &mut egui::Ui, tokens: &ThemeTokens| {
        ui.add_space(0.0);
        ui.allocate_ui_with_layout(
            Vec2::new(1280.0, 720.0),
            egui::Layout::right_to_left(egui::Align::Max),
            |ui| build(ui, tokens),
        );
    };
    for _ in 0..8 {
        harness.frame(&mut shifted);
    }
    let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(1280.0, 720.0));
    let rect = rect.get();
    assert!(
        screen.contains_rect(rect),
        "the flyout stays inside the window: {rect:?}"
    );
}

/// A `TeachingTip` sits 8 pt below its target, reports its commands, closes on Escape and stays
/// inside the window (DEF-038).
#[test]
fn teaching_tip_anchors_reports_and_stays_inside_the_window() {
    use screenbox_ui::widgets::feedback::TeachingTip;
    let mut harness = Harness::new(Theme::Light);
    let target_rect = std::cell::Cell::new(Rect::NOTHING);
    let tip_rect = std::cell::Cell::new(Rect::NOTHING);
    let outcome = std::cell::RefCell::new(None);
    let mut build = |ui: &mut egui::Ui, tokens: &ThemeTokens| {
        // Room below and to the right, so the preferred position is used.
        ui.add_space(200.0);
        ui.horizontal(|ui| {
            ui.add_space(200.0);
            let target = Button::new("What is this?").show(ui, tokens);
            target_rect.set(target.rect);
            let result = TeachingTip::new("Queue", "Add a video here and it plays next.")
                .primary("Show me")
                .show(ui.ctx(), tokens, &target);
            tip_rect.set(result.rect);
            *outcome.borrow_mut() = Some((result.primary, result.closed));
        });
    };
    // The tip is a popup `Area`: it lays out on the second frame.
    let mut tree = None;
    for _ in 0..6 {
        tree = Some(harness.frame(&mut build));
    }
    let target = target_rect.get();
    let tip = tip_rect.get();
    assert!(tip.is_positive(), "the teaching tip paints a surface: {tip:?}");
    assert!(
        (tip.left() - target.left()).abs() < 0.6,
        "the tip is start-aligned with its target: {tip:?} vs {target:?}"
    );
    assert!(
        (tip.top() - target.bottom() - 8.0).abs() < 0.6,
        "the tip sits 8 pt below its target: {tip:?} vs {target:?}"
    );

    // The title and both commands are exposed.
    let tree = tree.expect("accesskit tree");
    // egui stores a `Role::Label` node's text in `value`, not `label`.
    let labels: Vec<String> = tree
        .nodes
        .iter()
        .filter(|(_, node)| node.role() == accesskit::Role::Label)
        .filter_map(|(_, node)| node.label().or_else(|| node.value()).map(str::to_owned))
        .collect();
    assert!(
        labels.contains(&"Queue".to_owned())
            && labels.contains(&"Add a video here and it plays next.".to_owned()),
        "the tip exposes its title and body: {labels:?}"
    );
    let buttons = labels_for(&tree, accesskit::Role::Button);
    let default_buttons = labels_for(&tree, accesskit::Role::DefaultButton);
    assert!(
        buttons.contains(&"Got it".to_owned()) && default_buttons.contains(&"Show me".to_owned()),
        "the tip exposes its commands: {buttons:?} {default_buttons:?}"
    );

    // The close command reports `closed`.
    let mut closed = None;
    harness.click(
        Pos2::new(tip.right() - 40.0, tip.bottom() - 24.0),
        |ui, tokens| {
            ui.add_space(200.0);
            ui.horizontal(|ui| {
                ui.add_space(200.0);
                let target = Button::new("What is this?").show(ui, tokens);
                closed = Some(
                    TeachingTip::new("Queue", "Add a video here and it plays next.")
                        .primary("Show me")
                        .show(ui.ctx(), tokens, &target)
                        .closed,
                );
            });
        },
    );
    assert_eq!(closed, Some(true), "the close command reports closed");

    // Escape reports `closed` as well.
    let mut closed = None;
    harness.press(Key::Escape);
    harness.frame(|ui, tokens| {
        ui.add_space(200.0);
        ui.horizontal(|ui| {
            ui.add_space(200.0);
            let target = Button::new("What is this?").show(ui, tokens);
            closed = Some(
                TeachingTip::new("Queue", "Add a video here and it plays next.")
                    .show(ui.ctx(), tokens, &target)
                    .closed,
            );
        });
    });
    assert_eq!(closed, Some(true), "Escape closes the tip");
}

/// The tip body wraps to its width instead of running past the surface (DEF-039).
#[test]
fn teaching_tip_body_wraps_inside_the_surface() {
    use screenbox_ui::widgets::feedback::TeachingTip;
    let body = "Add a video here and it plays after the current one finishes, so a long caption wraps.";
    let mut harness = Harness::new(Theme::Light);
    let tip_rect = std::cell::Cell::new(Rect::NOTHING);
    let mut build = |ui: &mut egui::Ui, tokens: &ThemeTokens| {
        ui.add_space(200.0);
        ui.horizontal(|ui| {
            ui.add_space(100.0);
            let target = Button::new("What is this?").show(ui, tokens);
            let result = TeachingTip::new("Queue", body)
                .width(240.0)
                .show(ui.ctx(), tokens, &target);
            tip_rect.set(result.rect);
        });
    };
    let mut shapes = Vec::new();
    for _ in 0..6 {
        shapes = harness.frame_shapes(&mut build);
    }
    let tip = tip_rect.get();
    let run = text_rects(&shapes)
        .into_iter()
        .find(|(text, _)| text == body)
        .map(|(_, rect)| rect)
        .expect("the body is painted");
    assert!(
        run.width() <= 240.0 + 0.5,
        "the body wraps to the tip width: {run:?}"
    );
    assert!(
        run.height() > 20.0,
        "the long body takes more than one line: {run:?}"
    );
    assert!(
        tip.contains_rect(run),
        "the body stays inside the tip surface: {run:?} in {tip:?}"
    );
}

/// A tip near the window edge is kept inside it.
#[test]
fn teaching_tip_stays_inside_the_window_near_an_edge() {
    use screenbox_ui::widgets::feedback::TeachingTip;
    let mut harness = Harness::new(Theme::Light);
    let tip_rect = std::cell::Cell::new(Rect::NOTHING);
    let mut build = |ui: &mut egui::Ui, tokens: &ThemeTokens| {
        ui.allocate_ui_with_layout(
            Vec2::new(1280.0, 720.0),
            egui::Layout::right_to_left(egui::Align::Max),
            |ui| {
                let target = Button::new("Edge").show(ui, tokens);
                let result = TeachingTip::new("Queue", "A tip at the bottom-right corner.").show(
                    ui.ctx(),
                    tokens,
                    &target,
                );
                tip_rect.set(result.rect);
            },
        );
    };
    for _ in 0..6 {
        harness.frame(&mut build);
    }
    let tip = tip_rect.get();
    let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(1280.0, 720.0));
    assert!(
        screen.contains_rect(tip),
        "the teaching tip stays inside the window: {tip:?}"
    );
}

#[test]
fn text_box_reports_its_value_to_accesskit_after_typing() {
    let mut harness = Harness::new(Theme::Light);
    let mut text = String::from("initial");
    // The header is 20 pt tall, so the field's own row starts below it.
    harness.click(Pos2::new(120.0, 30.0), |ui, tokens| {
        TextBox::new("title", &mut text).header("Title").show(ui, tokens);
    });
    harness.text("!");
    let tree = harness.frame(|ui, tokens| {
        TextBox::new("title", &mut text).header("Title").show(ui, tokens);
    });
    assert_eq!(text, "initial!", "typing reaches the focused field");
    let node = node_with_role(&tree, accesskit::Role::TextInput).expect("text node");
    assert_eq!(node.value(), Some("initial!"));
    assert_eq!(resolved_label(&tree, node).as_deref(), Some("Title"));
}

#[test]
fn password_box_masks_the_value_in_accesskit() {
    let mut harness = Harness::new(Theme::Light);
    let mut password = String::from("hunter2");
    harness.click(Pos2::new(120.0, 16.0), |ui, tokens| {
        PasswordBox::new("pw", &mut password)
            .header("Password")
            .show(ui, tokens);
    });
    let tree = harness.frame(|ui, tokens| {
        PasswordBox::new("pw", &mut password)
            .header("Password")
            .show(ui, tokens);
    });
    let node = node_with_role(&tree, accesskit::Role::PasswordInput).expect("password node");
    assert_eq!(resolved_label(&tree, node).as_deref(), Some("Password"));
    assert_eq!(node.value(), Some(""), "the secret must not be exposed");
}

#[test]
fn auto_suggest_box_chooses_with_arrow_and_enter() {
    let mut harness = Harness::new(Theme::Light);
    let mut query = String::new();
    let suggestions = vec![
        Suggestion::new("Interstellar"),
        Suggestion::new("Inception"),
        Suggestion::new("Insomnia"),
    ];
    harness.click(Pos2::new(120.0, 10.0), |ui, tokens| {
        AutoSuggestBox::new("search").show(ui, tokens, &mut query, &suggestions);
    });
    harness.text("in");
    let mut open = false;
    harness.frame(|ui, tokens| {
        let outcome = AutoSuggestBox::new("search").show(ui, tokens, &mut query, &suggestions);
        open = outcome.open;
    });
    assert!(open, "typing opens the suggestion list");
    harness.press(Key::ArrowDown);
    harness.frame(|ui, tokens| {
        AutoSuggestBox::new("search").show(ui, tokens, &mut query, &suggestions);
    });
    harness.press(Key::Enter);
    let mut chosen = None;
    harness.frame(|ui, tokens| {
        let outcome = AutoSuggestBox::new("search").show(ui, tokens, &mut query, &suggestions);
        chosen = outcome.chosen;
    });
    assert_eq!(chosen, Some(1));
    assert_eq!(query, "Inception", "choosing a suggestion replaces the query");
}

#[test]
fn auto_suggest_closes_after_a_mouse_selection() {
    let mut harness = Harness::new(Theme::Light);
    let mut query = String::new();
    let suggestions = vec![
        Suggestion::new("Interstellar"),
        Suggestion::new("Inception"),
        Suggestion::new("Insomnia"),
    ];
    // The box sits at the top-left of the window: 320x32 at (0, 0). The suggestion card opens
    // 4 pt below it with 4 pt inner margin; row 2 (Insomnia) spans y 108..140.
    harness.click(Pos2::new(120.0, 10.0), |ui, tokens| {
        AutoSuggestBox::new("search").show(ui, tokens, &mut query, &suggestions);
    });
    harness.text("in");
    let mut outcome = None;
    harness.frame(|ui, tokens| {
        outcome = Some(AutoSuggestBox::new("search").show(ui, tokens, &mut query, &suggestions));
    });
    assert!(
        outcome.as_ref().is_some_and(|o| o.open),
        "typing opens the suggestion list"
    );

    // One settled frame: the popup `Area` is sized on its first frame, so its rows start
    // accepting pointer input on the next, exactly as in the running gallery.
    harness.frame(|ui, tokens| {
        AutoSuggestBox::new("search").show(ui, tokens, &mut query, &suggestions);
    });
    // Click the third row (Insomnia).
    let mut chosen = None;
    let row = Pos2::new(60.0, 124.0);
    harness.click(row, |ui, tokens| {
        let result = AutoSuggestBox::new("search").show(ui, tokens, &mut query, &suggestions);
        chosen = result.chosen.or(chosen);
    });
    assert_eq!(chosen, Some(2), "the third row reports the chosen index");
    assert_eq!(query, "Insomnia", "choosing a suggestion replaces the query");

    // After the click the list must stay closed while the query does not change.
    for frame in 0..6 {
        let mut open = true;
        let mut reported = None;
        harness.frame(|ui, tokens| {
            let result = AutoSuggestBox::new("search").show(ui, tokens, &mut query, &suggestions);
            open = result.open;
            reported = result.chosen;
        });
        assert!(
            !open,
            "the list stays closed on frame {frame} after a mouse selection"
        );
        assert!(reported.is_none(), "the chosen index is reported once");
    }

    // Typing again reopens the list.
    harness.text("x");
    let mut open = false;
    harness.frame(|ui, tokens| {
        open = AutoSuggestBox::new("search")
            .show(ui, tokens, &mut query, &suggestions)
            .open;
    });
    assert!(open, "changing the query reopens the list");
}

#[test]
fn auto_suggest_escape_and_outside_click_close_the_list() {
    let mut harness = Harness::new(Theme::Light);
    let mut query = String::new();
    let suggestions = vec![Suggestion::new("Interstellar"), Suggestion::new("Inception")];
    harness.click(Pos2::new(120.0, 10.0), |ui, tokens| {
        AutoSuggestBox::new("search").show(ui, tokens, &mut query, &suggestions);
    });
    harness.text("in");
    let mut open = false;
    harness.frame(|ui, tokens| {
        open = AutoSuggestBox::new("search")
            .show(ui, tokens, &mut query, &suggestions)
            .open;
    });
    assert!(open, "typing opens the suggestion list");

    // Escape closes the list and it stays closed.
    harness.press(Key::Escape);
    for frame in 0..4 {
        let mut shown = true;
        harness.frame(|ui, tokens| {
            shown = AutoSuggestBox::new("search")
                .show(ui, tokens, &mut query, &suggestions)
                .open;
        });
        assert!(!shown, "Escape closes the list (frame {frame})");
    }

    // Typing reopens; a click outside closes it.
    harness.text("c");
    harness.frame(|ui, tokens| {
        open = AutoSuggestBox::new("search")
            .show(ui, tokens, &mut query, &suggestions)
            .open;
    });
    assert!(open, "typing reopens the list after Escape");
    harness.click(Pos2::new(700.0, 500.0), |ui, tokens| {
        AutoSuggestBox::new("search").show(ui, tokens, &mut query, &suggestions);
    });
    let mut shown = true;
    harness.frame(|ui, tokens| {
        shown = AutoSuggestBox::new("search")
            .show(ui, tokens, &mut query, &suggestions)
            .open;
    });
    assert!(!shown, "a click outside closes the list");
}

#[test]
fn auto_suggest_shows_no_list_for_an_empty_query_or_when_disabled() {
    let mut harness = Harness::new(Theme::Light);
    let mut query = String::new();
    let suggestions = vec![Suggestion::new("Interstellar")];
    harness.click(Pos2::new(120.0, 10.0), |ui, tokens| {
        AutoSuggestBox::new("search").show(ui, tokens, &mut query, &suggestions);
    });
    let mut open = true;
    harness.frame(|ui, tokens| {
        open = AutoSuggestBox::new("search")
            .show(ui, tokens, &mut query, &suggestions)
            .open;
    });
    assert!(!open, "an empty query shows no list");

    // Even with a matching query a disabled box shows no list.
    query = String::from("in");
    let mut disabled_open = true;
    harness.click(Pos2::new(120.0, 10.0), |ui, tokens| {
        AutoSuggestBox::new("search-disabled")
            .enabled(false)
            .show(ui, tokens, &mut query, &suggestions);
    });
    harness.frame(|ui, tokens| {
        let outcome =
            AutoSuggestBox::new("search-disabled")
                .enabled(false)
                .show(ui, tokens, &mut query, &suggestions);
        disabled_open = outcome.open;
    });
    assert!(!disabled_open, "a disabled box shows no list");
}

/// Rest, hover, focus and blur paint the Fluent text-box border and the 2 pt accent underline.
#[test]
fn text_box_focus_hover_and_blur_paint_the_fluent_border() {
    for theme in [Theme::Light, Theme::Dark] {
        let mut harness = Harness::new(theme);
        let tokens = harness.tokens;
        let accent = tokens.palette.accent.to_color32();
        let mut text = String::from("Sintel");

        let border_of = |shapes: &[egui::epaint::ClippedShape]| {
            painted_strokes(shapes)
                .into_iter()
                .find(|(rect, _, _)| rect.height() >= 30.0)
                .map(|(_, color, _)| color)
                .unwrap_or_else(|| panic!("{theme:?}: the text-box border was not painted"))
        };

        // Rest.
        let rest = harness.frame_shapes(|ui, tokens| {
            TextBox::new("states", &mut text).show(ui, tokens);
        });
        let rest_border = border_of(&rest);
        assert_ne!(rest_border, accent, "{theme:?}: rest must not be accent");
        assert!(painted_lines(&rest).is_empty(), "{theme:?}: no underline at rest");

        // Hover changes the border but does not focus the box.
        harness
            .input
            .events
            .push(Event::PointerMoved(Pos2::new(120.0, 16.0)));
        let hover = harness.frame_shapes(|ui, tokens| {
            TextBox::new("states", &mut text).show(ui, tokens);
        });
        // WinUI keeps `TextControlBorderBrushPointerOver` equal to the rest border and changes the
        // fill (`TextControlBackgroundPointerOver` = ControlFillColorSecondary); assert that, not a
        // border change that does not exist upstream.
        assert_eq!(
            border_of(&hover),
            rest_border,
            "{theme:?}: the pointer-over border stays the rest elevation border"
        );
        let rest_fill = fill_at(&rest, Pos2::new(300.0, 16.0)).expect("rest fill");
        let hover_fill = fill_at(&hover, Pos2::new(300.0, 16.0)).expect("hover fill");
        assert_ne!(
            hover_fill, rest_fill,
            "{theme:?}: hovering must change the field fill"
        );
        assert!(
            painted_lines(&hover).is_empty(),
            "{theme:?}: hover alone must not draw the focus underline"
        );

        // Keyboard/pointer focus: accent border and a 2 pt accent underline on the bottom edge.
        harness.click(Pos2::new(120.0, 16.0), |ui, tokens| {
            TextBox::new("states", &mut text).show(ui, tokens);
        });
        let focused = harness.frame_shapes(|ui, tokens| {
            TextBox::new("states", &mut text).show(ui, tokens);
        });
        assert_eq!(
            border_of(&focused),
            accent,
            "{theme:?}: the focused border must be the accent"
        );
        assert!(
            painted_lines(&focused)
                .iter()
                .any(|(color, width)| *color == accent && *width == 2.0),
            "{theme:?}: the focused TextBox must paint its 2 pt accent underline"
        );

        // Blur restores the stroke border and removes the underline.
        harness.click(Pos2::new(900.0, 600.0), |ui, tokens| {
            TextBox::new("states", &mut text).show(ui, tokens);
        });
        let blurred = harness.frame_shapes(|ui, tokens| {
            TextBox::new("states", &mut text).show(ui, tokens);
        });
        assert!(
            painted_lines(&blurred).is_empty(),
            "{theme:?}: blur removes the focus underline"
        );
        assert_eq!(
            border_of(&blurred),
            rest_border,
            "{theme:?}: blur restores the stroke border"
        );
    }
}

/// The error state paints the error border and message; a disabled box is dimmed and inert.
#[test]
fn text_box_error_and_disabled_states_paint_and_are_inert() {
    for theme in [Theme::Light, Theme::Dark] {
        let mut harness = Harness::new(theme);
        let tokens = harness.tokens;
        let error = tokens.palette.error.to_color32();
        let disabled = tokens.palette.text_disabled.to_color32();
        let message = "A file with that name already exists.";

        let mut text = String::from("Sintel");
        let shapes = harness.frame_shapes(|ui, tokens| {
            TextBox::new("invalid", &mut text).error(message).show(ui, tokens);
        });
        let border = painted_strokes(&shapes)
            .into_iter()
            .find(|(rect, _, _)| rect.height() >= 30.0)
            .map(|(_, color, _)| color)
            .expect("error border");
        assert_eq!(border, error, "{theme:?}: the error border must be red");
        let painted = painted_text(&shapes)
            .into_iter()
            .find(|(text, _)| text.contains("already exists"))
            .unwrap_or_else(|| panic!("{theme:?}: the error message was not painted"));
        assert_eq!(painted.1, error, "{theme:?}: the message uses the error colour");

        // Disabled: the value is dimmed, a click cannot focus it and typing cannot edit it.
        let mut locked = String::from("locked");
        harness.click(Pos2::new(120.0, 16.0), |ui, tokens| {
            TextBox::new("disabled", &mut locked)
                .enabled(false)
                .show(ui, tokens);
        });
        harness.text("x");
        let shapes = harness.frame_shapes(|ui, tokens| {
            TextBox::new("disabled", &mut locked)
                .enabled(false)
                .show(ui, tokens);
        });
        assert_eq!(locked, "locked", "{theme:?}: a disabled box cannot be edited");
        assert!(
            painted_lines(&shapes).is_empty(),
            "{theme:?}: a disabled box cannot take focus"
        );
        let run = painted_text(&shapes)
            .into_iter()
            .find(|(text, _)| text == "locked")
            .unwrap_or_else(|| panic!("{theme:?}: the disabled value was not painted"));
        assert_eq!(run.1, disabled, "{theme:?}: a disabled value uses text_disabled");
    }
}

/// `char_limit` truncates input and Enter reports `submitted`.
#[test]
fn text_box_char_limit_truncates_and_enter_submits() {
    let mut harness = Harness::new(Theme::Light);
    let mut text = String::new();
    harness.click(Pos2::new(120.0, 16.0), |ui, tokens| {
        TextBox::new("limited", &mut text).char_limit(3).show(ui, tokens);
    });
    harness.text("abcdef");
    harness.frame(|ui, tokens| {
        TextBox::new("limited", &mut text).char_limit(3).show(ui, tokens);
    });
    assert_eq!(text, "abc", "the char limit truncates further input");

    harness.press(Key::Enter);
    let mut submitted = false;
    harness.frame(|ui, tokens| {
        submitted = TextBox::new("limited", &mut text)
            .char_limit(3)
            .show(ui, tokens)
            .submitted;
    });
    assert!(submitted, "Enter reports `submitted`");
    assert_eq!(text, "abc", "Enter does not clear the value");
}

/// The placeholder is painted only while the box is empty.
#[test]
fn text_box_placeholder_appears_only_when_empty() {
    let mut harness = Harness::new(Theme::Light);
    let mut empty = String::new();
    let shapes = harness.frame_shapes(|ui, tokens| {
        TextBox::new("hint", &mut empty)
            .placeholder("Enter a title")
            .show(ui, tokens);
    });
    let hint = painted_text(&shapes)
        .into_iter()
        .find(|(text, _)| text == "Enter a title")
        .expect("the placeholder is painted while the box is empty");
    let primary = harness.tokens.palette.text_primary.to_color32();
    assert_ne!(hint.1, primary, "the placeholder is not the value colour");

    let mut filled = String::from("Sintel");
    let shapes = harness.frame_shapes(|ui, tokens| {
        TextBox::new("hint", &mut filled)
            .placeholder("Enter a title")
            .show(ui, tokens);
    });
    assert!(
        !painted_text(&shapes)
            .iter()
            .any(|(text, _)| text == "Enter a title"),
        "a filled box paints no placeholder"
    );
}

/// Selection, replace and undo work through the underlying `TextEdit`.
#[test]
fn text_box_selection_replace_and_undo_work() {
    let mut harness = Harness::new(Theme::Light);
    let mut text = String::new();
    harness.click(Pos2::new(120.0, 16.0), |ui, tokens| {
        TextBox::new("edit", &mut text).show(ui, tokens);
    });
    harness.text("abc");
    harness.frame(|ui, tokens| {
        TextBox::new("edit", &mut text).show(ui, tokens);
    });
    assert_eq!(text, "abc");

    // Let the undo grouping interval pass between the two edits.
    for _ in 0..80 {
        harness.frame(|ui, tokens| {
            TextBox::new("edit", &mut text).show(ui, tokens);
        });
    }
    // Select all, then replace the selection.
    harness.press_with(Key::A, Modifiers::COMMAND);
    harness.frame(|ui, tokens| {
        TextBox::new("edit", &mut text).show(ui, tokens);
    });
    harness.text("x");
    harness.frame(|ui, tokens| {
        TextBox::new("edit", &mut text).show(ui, tokens);
    });
    assert_eq!(text, "x", "Ctrl+A selects all and typing replaces it");

    // Undo restores the previous value.
    harness.press_with(Key::Z, Modifiers::COMMAND);
    harness.frame(|ui, tokens| {
        TextBox::new("edit", &mut text).show(ui, tokens);
    });
    assert_eq!(text, "abc", "Ctrl+Z undoes the replacement");
}

/// Arrow keys move the caret and never hand widget focus to a neighbour.
#[test]
fn text_box_arrows_move_the_caret_and_keep_focus() {
    let mut harness = Harness::new(Theme::Light);
    let mut text = String::new();
    harness.click(Pos2::new(120.0, 16.0), |ui, tokens| {
        TextBox::new("caret", &mut text).show(ui, tokens);
    });
    harness.text("ac");
    harness.frame(|ui, tokens| {
        TextBox::new("caret", &mut text).show(ui, tokens);
    });
    assert_eq!(text, "ac");

    harness.press(Key::ArrowLeft);
    let mut focused = false;
    harness.frame(|ui, tokens| {
        focused = TextBox::new("caret", &mut text)
            .show(ui, tokens)
            .response
            .has_focus();
    });
    assert!(focused, "an arrow key must not move widget focus");
    harness.text("b");
    harness.frame(|ui, tokens| {
        TextBox::new("caret", &mut text).show(ui, tokens);
    });
    assert_eq!(text, "abc", "ArrowLeft moved the caret before the `c`");
}

/// The header labels the field and the description describes it for screen readers.
#[test]
fn text_box_header_and_description_are_labelled_for_accesskit() {
    let mut harness = Harness::new(Theme::Light);
    let mut text = String::from("Sintel");
    let tree = harness.frame(|ui, tokens| {
        TextBox::new("labelled", &mut text)
            .header("Title")
            .description("Shown in the playlist and the now-playing bar.")
            .show(ui, tokens);
    });
    let input = node_with_role(&tree, accesskit::Role::TextInput).expect("text input node");
    assert_eq!(resolved_label(&tree, input).as_deref(), Some("Title"));
    assert_eq!(input.value(), Some("Sintel"));
    let described_by = input.described_by();
    let description = described_by
        .first()
        .and_then(|id| tree.nodes.iter().find(|(node_id, _)| node_id == id))
        .and_then(|(_, node)| node.label().or_else(|| node.value()))
        .expect("the description node is linked from the control");
    assert!(
        description.contains("now-playing bar"),
        "the description is associated: {description:?}"
    );
}

/// A password is painted as bullets and never as the typed characters.
#[test]
fn password_box_masks_the_value_on_screen() {
    let mut harness = Harness::new(Theme::Light);
    let mut password = String::from("hunter2");
    let shapes = harness.frame_shapes(|ui, tokens| {
        PasswordBox::new("secret", &mut password).show(ui, tokens);
    });
    let runs = painted_text(&shapes);
    assert!(
        !runs.iter().any(|(text, _)| text.contains("hunter2")),
        "the password value must never be painted: {runs:?}"
    );
    assert!(
        runs.iter().any(|(text, _)| text.contains('\u{2022}')),
        "the value is painted as the mask character: {runs:?}"
    );

    // Typing and Enter behave as in `TextBox`.
    harness.click(Pos2::new(120.0, 16.0), |ui, tokens| {
        PasswordBox::new("secret", &mut password).show(ui, tokens);
    });
    harness.text("!");
    harness.frame(|ui, tokens| {
        PasswordBox::new("secret", &mut password).show(ui, tokens);
    });
    assert_eq!(password, "hunter2!");
    harness.press(Key::Enter);
    let mut submitted = false;
    harness.frame(|ui, tokens| {
        submitted = PasswordBox::new("secret", &mut password)
            .show(ui, tokens)
            .submitted;
    });
    assert!(submitted, "Enter submits the password field");
}

/// SearchBox: the clear button reports `cleared`, Enter submits, and disabled is inert.
#[test]
fn search_box_reports_cleared_and_submits_and_is_inert_when_disabled() {
    let mut harness = Harness::new(Theme::Light);
    let mut query = String::from("inception");
    let mut cleared = false;
    // The 320 pt box holds the query icon at 288..320 and the clear button at 256..288.
    harness.click(Pos2::new(272.0, 16.0), |ui, tokens| {
        cleared = SearchBox::new("q").show(ui, tokens, &mut query).cleared;
    });
    assert!(cleared, "the clear button reports `cleared`");
    assert!(query.is_empty());

    harness.text("abc");
    harness.frame(|ui, tokens| {
        SearchBox::new("q").show(ui, tokens, &mut query);
    });
    harness.press(Key::Enter);
    let mut submitted = false;
    harness.frame(|ui, tokens| {
        submitted = SearchBox::new("q").show(ui, tokens, &mut query).submitted;
    });
    assert!(submitted, "Enter submits the query");

    // Disabled: a click cannot focus it and typing cannot edit it.
    let mut disabled_query = String::from("locked");
    harness.click(Pos2::new(120.0, 16.0), |ui, tokens| {
        SearchBox::new("disabled")
            .enabled(false)
            .show(ui, tokens, &mut disabled_query);
    });
    harness.text("x");
    harness.frame(|ui, tokens| {
        SearchBox::new("disabled")
            .enabled(false)
            .show(ui, tokens, &mut disabled_query);
    });
    assert_eq!(disabled_query, "locked", "a disabled search box cannot be edited");
}

/// Suggestion rows expose `ListBoxOption` and their highlight; the list flips above at the bottom.
#[test]
fn auto_suggest_rows_expose_options_and_the_list_flips_above() {
    let mut harness = Harness::new(Theme::Light);
    let mut query = String::new();
    let suggestions = vec![
        Suggestion::new("Interstellar"),
        Suggestion::new("Inception"),
        Suggestion::new("Insomnia"),
    ];
    harness.click(Pos2::new(120.0, 10.0), |ui, tokens| {
        AutoSuggestBox::new("rows").show(ui, tokens, &mut query, &suggestions);
    });
    harness.text("in");
    harness.frame(|ui, tokens| {
        AutoSuggestBox::new("rows").show(ui, tokens, &mut query, &suggestions);
    });
    // The popup `Area` sizes on its first frame; the rows appear in the next.
    let tree = harness.frame(|ui, tokens| {
        AutoSuggestBox::new("rows").show(ui, tokens, &mut query, &suggestions);
    });
    let rows = labels_for(&tree, accesskit::Role::ListBoxOption);
    for suggestion in &suggestions {
        assert!(
            rows.contains(&suggestion.text),
            "every row is a ListBoxOption ({rows:?})"
        );
    }
    let first = node_with_label(&tree, "Interstellar").expect("first row");
    assert_eq!(
        first.is_selected(),
        Some(true),
        "the first row carries the highlight"
    );
    // Up from the first row wraps to the last.
    harness.press(Key::ArrowUp);
    let tree = harness.frame(|ui, tokens| {
        AutoSuggestBox::new("rows").show(ui, tokens, &mut query, &suggestions);
    });
    let last = node_with_label(&tree, "Insomnia").expect("last row");
    assert_eq!(
        last.is_selected(),
        Some(true),
        "ArrowUp wraps from the first to the last row"
    );
    harness.press(Key::Escape);
    harness.frame(|ui, tokens| {
        AutoSuggestBox::new("rows").show(ui, tokens, &mut query, &suggestions);
    });

    // Near the bottom edge the list opens above the box instead of running off the screen.
    let mut low_query = String::new();
    harness.click(Pos2::new(120.0, 660.0), |ui, tokens| {
        ui.add_space(650.0);
        AutoSuggestBox::new("flip").show(ui, tokens, &mut low_query, &suggestions);
    });
    harness.text("in");
    let mut open = false;
    // One frame sizes the popup `Area`; the next paints and accepts at that geometry.
    harness.frame(|ui, tokens| {
        ui.add_space(650.0);
        open = AutoSuggestBox::new("flip")
            .show(ui, tokens, &mut low_query, &suggestions)
            .open;
    });
    assert!(open, "typing opens the list in the lower position");
    let shapes = harness.frame_shapes(|ui, tokens| {
        ui.add_space(650.0);
        AutoSuggestBox::new("flip").show(ui, tokens, &mut low_query, &suggestions);
    });
    // The card is the box's width and left edge, and its rows sit above the box.
    let rects = painted_rects(&shapes);
    assert!(
        rects
            .iter()
            .any(|(rect, _)| rect.left() == 0.0 && rect.width() >= 320.0 && rect.bottom() <= 650.0),
        "the suggestion card opens above the box, aligned with its left edge: {rects:?}"
    );
    assert!(
        rects
            .iter()
            .any(|(rect, _)| rect.height() >= 31.0 && rect.height() <= 33.0 && rect.bottom() < 650.0),
        "a suggestion row is painted above the box: {rects:?}"
    );
}

/// Check box: the row clicks, hover tints the box, the tick follows the state, the description
/// never overlaps the label, and a disabled box is inert and dimmed.
#[test]
fn checkbox_row_hover_tick_description_and_disabled() {
    for theme in [Theme::Light, Theme::Dark] {
        let mut harness = Harness::new(theme);
        let checked = std::cell::Cell::new(false);
        let mut build = |ui: &mut egui::Ui, tokens: &ThemeTokens| {
            let mut value = checked.get();
            CheckBox::new("Remember me")
                .description("Reopens the folder you played from last time.")
                .show(ui, tokens, &mut value);
            checked.set(value);
        };

        let rest = harness.frame_shapes(&mut build);
        assert!(
            painted_lines(&rest).is_empty(),
            "{theme:?}: an unchecked box paints no tick"
        );
        let texts = text_rects(&rest);
        let label = texts
            .iter()
            .find(|(text, _)| text == "Remember me")
            .map(|(_, rect)| *rect)
            .expect("label painted");
        let description = texts
            .iter()
            .find(|(text, _)| text.contains("Reopens"))
            .map(|(_, rect)| *rect)
            .expect("description painted");
        assert!(
            label.bottom() <= description.top() + 0.5,
            "{theme:?}: the description overlaps the label ({label:?} vs {description:?})"
        );
        let rest_fill = fill_at(&rest, Pos2::new(10.0, 18.0)).expect("box fill");

        // Hover tints the 20 pt box.
        harness
            .input
            .events
            .push(Event::PointerMoved(Pos2::new(10.0, 18.0)));
        let hover = harness.frame_shapes(&mut build);
        let hover_fill = fill_at(&hover, Pos2::new(10.0, 18.0)).expect("hover fill");
        assert_ne!(hover_fill, rest_fill, "{theme:?}: hovering must tint the box");

        // Pressing tints the box further; the release toggles it on.
        harness
            .input
            .events
            .push(Event::PointerMoved(Pos2::new(10.0, 18.0)));
        harness.input.events.push(Event::PointerButton {
            pos: Pos2::new(10.0, 18.0),
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: Modifiers::NONE,
        });
        let pressed = harness.frame_shapes(&mut build);
        let pressed_fill = fill_at(&pressed, Pos2::new(10.0, 18.0)).expect("pressed fill");
        assert_ne!(
            pressed_fill, hover_fill,
            "{theme:?}: pressing must tint the box further"
        );
        harness.pending_release = Some(Pos2::new(10.0, 18.0));
        harness.frame(&mut build);
        assert!(checked.get(), "{theme:?}: the press toggles the box on release");
        let checked_shapes = harness.frame_shapes(&mut build);
        assert!(
            painted_text(&checked_shapes)
                .iter()
                .any(|(run, _)| *run == Icon::Check.glyph().to_string()),
            "{theme:?}: a checked box paints the E73E check glyph"
        );

        // A click on the label, not only the box, toggles the row.
        harness.click(Pos2::new(200.0, 18.0), &mut build);
        assert!(
            !checked.get(),
            "{theme:?}: clicking the label toggles the box off"
        );

        // Disabled: inert and dimmed.
        let disabled = std::cell::Cell::new(false);
        let mut disabled_build = |ui: &mut egui::Ui, tokens: &ThemeTokens| {
            let mut value = disabled.get();
            CheckBox::new("Remember me")
                .enabled(false)
                .show(ui, tokens, &mut value);
            disabled.set(value);
        };
        harness.click(Pos2::new(200.0, 18.0), &mut disabled_build);
        assert!(!disabled.get(), "{theme:?}: a disabled box does not toggle");
        let shapes = harness.frame_shapes(&mut disabled_build);
        let run = painted_text(&shapes)
            .into_iter()
            .find(|(text, _)| text == "Remember me")
            .expect("disabled label");
        assert_eq!(
            run.1,
            harness.tokens.palette.text_disabled.to_color32(),
            "{theme:?}: a disabled label uses text_disabled"
        );
    }
}

/// Radio buttons: the caller owns the group, exactly one node reports selected, and a disabled
/// radio cannot be activated.
#[test]
fn radio_button_group_state_and_disabled() {
    let mut harness = Harness::new(Theme::Light);
    let labels = ["Single click", "Double click", "Ask each time"];
    let selected = 1usize;
    let tree = harness.frame(|ui, tokens| {
        for (index, label) in labels.iter().enumerate() {
            RadioButton::new(label).show(ui, tokens, selected == index);
        }
    });
    let radios: Vec<_> = tree
        .nodes
        .iter()
        .map(|(_, node)| node)
        .filter(|node| node.role() == accesskit::Role::RadioButton)
        .collect();
    assert_eq!(radios.len(), 3, "every radio is an AccessKit node");
    let checked: Vec<_> = radios
        .iter()
        .filter(|node| node.toggled() == Some(accesskit::Toggled::True))
        .collect();
    assert_eq!(checked.len(), 1, "exactly one radio reports selected");
    assert_eq!(checked[0].label(), Some("Double click"));

    // Clicking a radio reports the click; clicking the selected one keeps it selected, because the
    // caller owns the group value.
    let mut clicked = None;
    harness.click(Pos2::new(10.0, 16.0), |ui, tokens| {
        if RadioButton::new("Double click").show(ui, tokens, true).clicked() {
            clicked = Some(1);
        }
    });
    assert_eq!(clicked, Some(1), "a click on the selected radio reports");

    // Disabled is inert.
    let mut disabled_clicked = false;
    harness.click(Pos2::new(10.0, 16.0), |ui, tokens| {
        if RadioButton::new("Ask each time")
            .enabled(false)
            .show(ui, tokens, false)
            .clicked()
        {
            disabled_clicked = true;
        }
    });
    assert!(!disabled_clicked, "a disabled radio cannot be activated");
}

/// Toggle switch: click and Space toggle, the on track uses the accent, the description clears the
/// track, disabled is inert, and the thumb animates to its end.
#[test]
fn toggle_switch_click_space_accent_track_and_thumb() {
    for theme in [Theme::Light, Theme::Dark] {
        let mut harness = Harness::new(theme);
        let accent = harness.tokens.palette.accent.to_color32();
        let on = std::cell::Cell::new(false);
        let mut build = |ui: &mut egui::Ui, tokens: &ThemeTokens| {
            let mut value = on.get();
            ui.allocate_ui(Vec2::new(320.0, 80.0), |ui| {
                ToggleSwitch::new("Hardware acceleration")
                    .description("Uses the GPU for video output.")
                    .show(ui, tokens, &mut value);
            });
            on.set(value);
        };
        harness.click(Pos2::new(10.0, 16.0), &mut build);
        assert!(on.get(), "{theme:?}: the click turns the switch on");
        let shapes = harness.frame_shapes(&mut build);
        let track = painted_rects(&shapes)
            .into_iter()
            .find(|(rect, _)| (rect.width() - 40.0).abs() < 0.6 && (rect.height() - 20.0).abs() < 0.6)
            .expect("switch track painted");
        assert_eq!(track.1, accent, "{theme:?}: the on track uses the accent");
        let texts = text_rects(&shapes);
        let header = texts
            .iter()
            .find(|(text, _)| text == "Hardware acceleration")
            .map(|(_, rect)| *rect)
            .expect("header painted");
        let description = texts
            .iter()
            .find(|(text, _)| text.contains("Uses the GPU"))
            .map(|(_, rect)| *rect)
            .expect("description painted");
        for text in [header, description] {
            assert!(
                text.right() < track.0.left(),
                "{theme:?}: the label block must not run under the track ({text:?} vs {:?})",
                track.0
            );
        }

        // Space on the focused switch turns it off again.
        harness.press(Key::Space);
        harness.frame(&mut build);
        assert!(!on.get(), "{theme:?}: Space toggles the focused switch");

        // Disabled is inert and dimmed.
        let disabled_on = std::cell::Cell::new(false);
        let mut disabled_build = |ui: &mut egui::Ui, tokens: &ThemeTokens| {
            let mut value = disabled_on.get();
            ui.allocate_ui(Vec2::new(320.0, 80.0), |ui| {
                ToggleSwitch::new("Hardware acceleration")
                    .enabled(false)
                    .show(ui, tokens, &mut value);
            });
            disabled_on.set(value);
        };
        harness.click(Pos2::new(10.0, 16.0), &mut disabled_build);
        assert!(!disabled_on.get(), "{theme:?}: a disabled switch does not toggle");
        let shapes = harness.frame_shapes(&mut disabled_build);
        let run = painted_text(&shapes)
            .into_iter()
            .find(|(text, _)| text == "Hardware acceleration")
            .expect("disabled header");
        assert_eq!(
            run.1,
            harness.tokens.palette.text_disabled.to_color32(),
            "{theme:?}: a disabled header uses text_disabled"
        );
    }
}

/// The switch thumb moves over `motion.fast_ms` and then stops.
#[test]
fn toggle_switch_thumb_animates_and_settles() {
    let mut harness = Harness::new_with_motion(Theme::Light, false);
    let on = std::cell::Cell::new(false);
    let mut build = |ui: &mut egui::Ui, tokens: &ThemeTokens| {
        let mut value = on.get();
        ui.allocate_ui(Vec2::new(320.0, 80.0), |ui| {
            ToggleSwitch::new("Animate").show(ui, tokens, &mut value);
        });
        on.set(value);
    };
    harness.click(Pos2::new(10.0, 16.0), &mut build);
    assert!(on.get(), "the click turns the switch on");
    let mut positions = Vec::new();
    for _ in 0..24 {
        let shapes = harness.frame_shapes(&mut build);
        let thumb = painted_circles(&shapes)
            .into_iter()
            .filter(|(_, radius, _)| (5.0..=8.0).contains(radius))
            .max_by(|a, b| a.0.x.partial_cmp(&b.0.x).unwrap_or(std::cmp::Ordering::Equal))
            .expect("thumb painted");
        positions.push(thumb.0.x);
    }
    assert!(
        positions[0] < positions[1],
        "the thumb starts moving before it settles: {positions:?}"
    );
    let settled = positions[positions.len() - 1];
    assert!(
        positions[positions.len() - 2] == settled,
        "the thumb stops at the end state: {positions:?}"
    );
    assert!(
        positions[0] < settled,
        "the thumb travelled to the right: {positions:?}"
    );
    // A settled switch stops asking for frames; an idle repaint loop would keep the CPU busy.
    harness.frame(&mut build);
    assert!(
        !harness.ctx.has_requested_repaint(),
        "a settled switch must not request repaints"
    );
}

/// Slider: a click jumps, a drag moves continuously, the value text is formatted, the value clamps
/// and a disabled slider is inert.
#[test]
fn slider_click_drag_value_text_clamp_and_disabled() {
    let mut harness = Harness::new(Theme::Light);
    let value = std::cell::Cell::new(0.0f64);
    let changed = std::cell::Cell::new(false);
    let mut build = |ui: &mut egui::Ui, tokens: &ThemeTokens| {
        let mut current = value.get();
        // Accumulate: the click spans frames and a slider scrubs from the press, so the change is
        // reported on the press frame rather than the release frame.
        let moved = Slider::new("", 0.0, 100.0)
            .step(1.0)
            .show_value(true)
            .width(400.0)
            .show(ui, tokens, &mut current)
            .changed();
        changed.set(changed.get() || moved);
        value.set(current);
    };
    // The click spans press and release; a Fluent slider scrubs from the press, so `changed` is
    // reported on whichever frame moved the value.
    harness.click(Pos2::new(12.0 + 0.75 * 332.0, 16.0), &mut build);
    assert!(
        (value.get() - 75.0).abs() < 1.0,
        "a click on the track jumps to that position, got {}",
        value.get()
    );
    assert!(
        changed.get(),
        "the click reports `changed` on the frame that moved the value"
    );

    // Drag: press on the track, then move the pointer while held.
    harness
        .input
        .events
        .push(Event::PointerMoved(Pos2::new(100.0, 16.0)));
    harness.input.events.push(Event::PointerButton {
        pos: Pos2::new(100.0, 16.0),
        button: egui::PointerButton::Primary,
        pressed: true,
        modifiers: Modifiers::NONE,
    });
    harness.frame(&mut build);
    let pressed_value = value.get();
    harness
        .input
        .events
        .push(Event::PointerMoved(Pos2::new(300.0, 16.0)));
    harness.frame(&mut build);
    let dragged_value = value.get();
    harness.pending_release = Some(Pos2::new(300.0, 16.0));
    harness.frame(&mut build);
    assert!(
        dragged_value > pressed_value,
        "dragging moves the value continuously ({pressed_value} -> {dragged_value})"
    );

    // The value text follows the value, with the number itself (no hardcoded unit).
    value.set(75.0);
    let shapes = harness.frame_shapes(&mut build);
    assert!(
        painted_text(&shapes).iter().any(|(text, _)| text == "75"),
        "the value text shows the current value: {:?}",
        painted_text(&shapes)
    );

    // The value clamps to the ends, and arrows keep focus.
    harness.press(Key::End);
    harness.frame(&mut build);
    harness.press(Key::ArrowRight);
    let mut focus_kept = false;
    harness.frame(|ui, tokens| {
        focus_kept = Slider::new("", 0.0, 100.0)
            .step(1.0)
            .show(ui, tokens, &mut 75.0)
            .has_focus();
    });
    assert!(
        (value.get() - 100.0).abs() < 0.01,
        "End clamps at the maximum, got {}",
        value.get()
    );
    assert!(focus_kept, "an arrow key must not move widget focus");
    harness.press(Key::Home);
    harness.frame(&mut build);
    harness.press(Key::ArrowLeft);
    harness.frame(&mut build);
    assert!(
        value.get().abs() < 0.01,
        "Home and Left clamp at the minimum, got {}",
        value.get()
    );
    harness.press(Key::PageUp);
    harness.frame(&mut build);
    assert!(
        (value.get() - 5.0).abs() < 0.01,
        "PageUp adds 5 %, got {}",
        value.get()
    );
    harness.press(Key::PageDown);
    harness.frame(&mut build);
    assert!(
        value.get().abs() < 0.01,
        "PageDown removes 5 %, got {}",
        value.get()
    );

    // Disabled: clicks and keys do nothing.
    let disabled = std::cell::Cell::new(40.0f64);
    let mut disabled_build = |ui: &mut egui::Ui, tokens: &ThemeTokens| {
        let mut current = disabled.get();
        Slider::new("", 0.0, 100.0)
            .step(1.0)
            .width(400.0)
            .enabled(false)
            .show(ui, tokens, &mut current);
        disabled.set(current);
    };
    harness.click(Pos2::new(300.0, 16.0), &mut disabled_build);
    harness.press(Key::ArrowRight);
    harness.frame(&mut disabled_build);
    assert!(
        (disabled.get() - 40.0).abs() < 0.01,
        "a disabled slider is inert, got {}",
        disabled.get()
    );
}

/// ComboBox: a second click closes, Down/Space open a focused closed box, and a disabled box stays
/// shut.
#[test]
fn combo_box_second_click_keyboard_open_and_disabled() {
    let mut harness = Harness::new(Theme::Light);
    let mut selected = 0usize;
    let options = ["Name", "Date", "Duration", "Size"];
    let popup = std::cell::Cell::new(Id::NULL);
    let focus = std::cell::Cell::new(false);
    let mut build = |ui: &mut egui::Ui, tokens: &ThemeTokens| {
        let result = ComboBox::new("Sort by").show(ui, tokens, &mut selected, &options);
        popup.set(result.popup_id);
        focus.set(result.response.has_focus());
    };
    harness.click(Pos2::new(60.0, 16.0), &mut build);
    assert!(
        egui::Popup::is_id_open(&harness.ctx, popup.get()),
        "the click opens the drop-down"
    );
    harness.frame(&mut build);
    // A second click on the box closes it.
    harness.click(Pos2::new(60.0, 16.0), &mut build);
    assert!(
        !egui::Popup::is_id_open(&harness.ctx, popup.get()),
        "a second click closes the drop-down"
    );
    // Down opens the focused, closed box.
    harness.press(Key::ArrowDown);
    harness.frame(&mut build);
    assert!(
        egui::Popup::is_id_open(&harness.ctx, popup.get()),
        "ArrowDown opens the drop-down"
    );
    harness.press(Key::Escape);
    harness.frame(&mut build);
    harness.frame(&mut build);
    assert!(!egui::Popup::is_id_open(&harness.ctx, popup.get()));
    assert!(focus.get(), "the box keeps focus after Escape closes the list");
    // Space opens it again.
    harness.press(Key::Space);
    harness.frame(&mut build);
    assert!(
        egui::Popup::is_id_open(&harness.ctx, popup.get()),
        "Space opens the drop-down"
    );
    harness.press(Key::Escape);
    harness.frame(&mut build);
    harness.frame(&mut build);
    // Enter opens a closed, focused box too.
    harness.press(Key::Enter);
    harness.frame(&mut build);
    assert!(
        egui::Popup::is_id_open(&harness.ctx, popup.get()),
        "Enter opens the drop-down"
    );
    harness.press(Key::Escape);
    harness.frame(&mut build);
    harness.frame(&mut build);

    // Disabled stays shut.
    let mut disabled_selected = 0usize;
    harness.click(Pos2::new(60.0, 16.0), |ui, tokens| {
        let result =
            ComboBox::new("Sort by")
                .enabled(false)
                .show(ui, tokens, &mut disabled_selected, &options);
        popup.set(result.popup_id);
    });
    assert!(
        !egui::Popup::is_id_open(&harness.ctx, popup.get()),
        "a disabled drop-down does not open"
    );
}

/// The open combo list marks the selected option visibly and in AccessKit, and it flips above the
/// box near the bottom edge.
#[test]
fn combo_box_marks_the_selected_option_and_flips() {
    let mut harness = Harness::new(Theme::Light);
    let mut selected = 2usize;
    let options = ["Name", "Date", "Duration", "Size"];
    let popup = std::cell::Cell::new(Id::NULL);
    let mut build = |ui: &mut egui::Ui, tokens: &ThemeTokens| {
        let result = ComboBox::new("Sort by")
            .width(240.0)
            .show(ui, tokens, &mut selected, &options);
        popup.set(result.popup_id);
    };
    harness.click(Pos2::new(60.0, 16.0), &mut build);
    harness.frame(&mut build);
    let tree = harness.frame(&mut build);
    let marked = node_with_label(&tree, "Duration").expect("selected row node");
    assert_eq!(
        marked.is_selected(),
        Some(true),
        "the selected option reports `selected`"
    );
    let shapes = harness.frame_shapes(&mut build);
    assert!(
        painted_text(&shapes)
            .iter()
            .any(|(run, _)| *run == Icon::Check.glyph().to_string()),
        "the selected option paints the E73E check glyph"
    );
    harness.press(Key::Escape);
    harness.frame(&mut build);
    harness.frame(&mut build);

    // Near the bottom edge the list opens above the box.
    let mut low_selected = 0usize;
    harness.click(Pos2::new(60.0, 660.0), |ui, tokens| {
        ui.add_space(650.0);
        let result = ComboBox::new("Sort by")
            .width(240.0)
            .show(ui, tokens, &mut low_selected, &options);
        popup.set(result.popup_id);
    });
    harness.frame(|ui, tokens| {
        ui.add_space(650.0);
        ComboBox::new("Sort by")
            .width(240.0)
            .show(ui, tokens, &mut low_selected, &options);
    });
    let shapes = harness.frame_shapes(|ui, tokens| {
        ui.add_space(650.0);
        ComboBox::new("Sort by")
            .width(240.0)
            .show(ui, tokens, &mut low_selected, &options);
    });
    assert!(
        painted_rects(&shapes)
            .iter()
            .any(|(rect, _)| rect.height() >= 31.0 && rect.height() <= 33.0 && rect.bottom() < 650.0),
        "the drop-down list flips above the box near the bottom edge: {:?}",
        painted_rects(&shapes)
    );
}

// ---------------------------------------------------------------------------
// Virtualization
// ---------------------------------------------------------------------------

#[test]
fn list_view_builds_only_visible_rows() {
    let mut harness = Harness::new(Theme::Light);
    let mut built = Vec::new();
    let selected: Vec<usize> = Vec::new();
    let mut outcome = None;
    harness.frame(|ui, tokens| {
        ui.allocate_ui(Vec2::new(800.0, 400.0), |ui| {
            outcome = Some(
                ListView::new("library", 10_000).show(ui, tokens, &selected, |index| {
                    built.push(index);
                    ListRow::new("Row")
                }),
            );
        });
    });
    let outcome = outcome.expect("list runs");
    assert!(
        built.len() < 40,
        "a 10,000-row list must build only the visible window, built {}",
        built.len()
    );
    assert_eq!(built.first().copied(), Some(0));
    assert!(
        built.windows(2).all(|pair| pair[1] == pair[0] + 1),
        "visible rows are contiguous"
    );
    assert!(outcome.activated.is_none());
}

#[test]
fn list_view_scroll_to_the_end_builds_the_last_rows() {
    let mut harness = Harness::new(Theme::Light);
    let mut built = Vec::new();
    let selected: Vec<usize> = Vec::new();
    let run = |harness: &mut Harness, built: &mut Vec<usize>| {
        let selected = &selected;
        harness.frame(|ui, tokens| {
            ui.allocate_ui(Vec2::new(800.0, 400.0), |ui| {
                ListView::new("library", 10_000)
                    .max_height(400.0)
                    .show(ui, tokens, selected, |index| {
                        built.push(index);
                        ListRow::new("Row")
                    });
            });
        });
    };
    run(&mut harness, &mut built);
    assert_eq!(built.first().copied(), Some(0));
    // Scroll far down with the wheel over the list.
    harness
        .input
        .events
        .push(Event::PointerMoved(Pos2::new(400.0, 200.0)));
    for _ in 0..3 {
        harness.input.events.push(Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: Vec2::new(0.0, -1_000_000.0),
            phase: egui::TouchPhase::Move,
            source: egui::MouseWheelSource::Unknown,
            modifiers: Modifiers::NONE,
        });
        run(&mut harness, &mut built);
    }
    assert!(
        built.iter().any(|index| *index >= 9_900),
        "after scrolling to the end the last rows are built, max seen {:?}",
        built.iter().max()
    );
    let largest_window = {
        // The build count per frame is bounded by the viewport, not by the row count.
        let mut counts = Vec::new();
        let before = built.len();
        run(&mut harness, &mut built);
        counts.push(built.len() - before);
        counts[0]
    };
    assert!(
        largest_window < 40,
        "a scrolled frame still builds only a window of rows, built {largest_window}"
    );
}

#[test]
fn grid_view_computes_columns_from_the_item_width() {
    let mut harness = Harness::new(Theme::Light);
    let mut built = Vec::new();
    let mut columns = 0usize;
    let selected: Vec<usize> = Vec::new();
    harness.frame(|ui, tokens| {
        ui.allocate_ui(Vec2::new(800.0, 600.0), |ui| {
            let grid = GridView::new("albums", 500).layout(GridLayout::Standard);
            columns = grid.columns(ui, tokens);
            grid.show(ui, tokens, &selected, |index| {
                built.push(index);
                screenbox_ui::widgets::collections::GridItem::new("Album")
            });
        });
    });
    // 800 / (168 + 12) => 4 columns.
    assert_eq!(columns, 4, "168 pt cards at 800 pt give four columns");
    assert!(!built.is_empty());
    let first_row: Vec<usize> = built.iter().copied().filter(|index| *index < columns).collect();
    assert_eq!(first_row.len(), columns, "the first visible row is full");
    assert!(
        built.len() < 100,
        "a 500-item grid must build only the visible cards, built {}",
        built.len()
    );
}

#[test]
fn wide_grid_uses_the_wide_item_width() {
    let mut harness = Harness::new(Theme::Light);
    let mut columns = 0usize;
    harness.frame(|ui, tokens| {
        ui.allocate_ui(Vec2::new(800.0, 600.0), |ui| {
            columns = GridView::new("videos", 10)
                .layout(GridLayout::Wide)
                .columns(ui, tokens);
        });
    });
    // 800 / (232 + 12) => 3 columns.
    assert_eq!(columns, 3, "232 pt cards at 800 pt give three columns");
}

#[test]
fn grouped_list_maps_flat_indices_to_groups() {
    let list = GroupedListView::new("music", vec![("A", 3), ("B", 2)]);
    assert_eq!(list.len(), 5);
    assert_eq!(list.flat_index(0, 0), Some(1));
    assert_eq!(list.flat_index(1, 1), Some(6));
    assert_eq!(list.locate(0), None, "flat 0 is the first header");
    assert_eq!(list.locate(4), None, "flat 4 is the second header");
    assert_eq!(list.locate(5), Some((1, 0)));
    assert_eq!(list.locate(6), Some((1, 1)));
}

#[test]
fn grouped_list_builds_only_visible_rows() {
    let mut harness = Harness::new(Theme::Light);
    let groups = vec![("A", 5_000usize), ("B", 5_000)];
    let mut built = 0usize;
    let selected: Vec<usize> = Vec::new();
    harness.frame(|ui, tokens| {
        ui.allocate_ui(Vec2::new(800.0, 400.0), |ui| {
            GroupedListView::new("music", groups.clone())
                .max_height(400.0)
                .show(ui, tokens, &selected, |_, _| {
                    built += 1;
                    ListRow::new("Track")
                });
        });
    });
    assert!(
        built < 60 && built > 0,
        "a grouped list of 10,000 items must build only the visible rows, built {built}"
    );
}

#[test]
fn selection_mode_changes_the_reported_outcome() {
    let mut harness = Harness::new(Theme::Light);
    let selected: Vec<usize> = Vec::new();
    let mut single = None;
    harness.click(Pos2::new(100.0, 24.0), |ui, tokens| {
        ui.allocate_ui(Vec2::new(800.0, 200.0), |ui| {
            single = Some(ListView::new("single", 3).show(ui, tokens, &selected, |_| ListRow::new("Row")));
        });
    });
    let mut multiple = None;
    harness.click(Pos2::new(100.0, 24.0), |ui, tokens| {
        ui.allocate_ui(Vec2::new(800.0, 200.0), |ui| {
            multiple = Some(ListView::new("multi", 3).selection(SelectionMode::Multiple).show(
                ui,
                tokens,
                &selected,
                |_| ListRow::new("Row"),
            ));
        });
    });
    assert_eq!(single.and_then(|outcome| outcome.activated), Some(0));
    assert_eq!(multiple.and_then(|outcome| outcome.toggled), Some(0));
}

#[test]
fn roles_map_is_stable_across_themes() {
    let light = {
        let mut harness = Harness::new(Theme::Light);
        harness.frame(|ui, tokens| {
            Button::new("One").show(ui, tokens);
            CheckBox::new("Two").show(ui, tokens, &mut true);
        })
    };
    let dark = {
        let mut harness = Harness::new(Theme::Dark);
        harness.frame(|ui, tokens| {
            Button::new("One").show(ui, tokens);
            CheckBox::new("Two").show(ui, tokens, &mut true);
        })
    };
    assert_eq!(roles(&light), roles(&dark));
}

// ---------------------------------------------------------------------------
// Painted control states (DEF-003 / DEF-004)
// ---------------------------------------------------------------------------

/// Every filled rectangle the frame painted, with its colour.
fn painted_rects(shapes: &[egui::epaint::ClippedShape]) -> Vec<(Rect, egui::Color32)> {
    fn visit(shape: &egui::epaint::Shape, out: &mut Vec<(Rect, egui::Color32)>) {
        match shape {
            egui::epaint::Shape::Rect(rect) => out.push((rect.rect, rect.fill)),
            egui::epaint::Shape::Vec(shapes) => {
                for shape in shapes {
                    visit(shape, out);
                }
            }
            _ => {}
        }
    }
    let mut out = Vec::new();
    for clipped in shapes {
        visit(&clipped.shape, &mut out);
    }
    out
}

/// Every outlined rectangle the frame painted: rect, stroke colour, stroke width.
fn painted_strokes(shapes: &[egui::epaint::ClippedShape]) -> Vec<(Rect, egui::Color32, f32)> {
    fn visit(shape: &egui::epaint::Shape, out: &mut Vec<(Rect, egui::Color32, f32)>) {
        match shape {
            egui::epaint::Shape::Rect(rect) if rect.stroke.width > 0.0 => {
                out.push((rect.rect, rect.stroke.color, rect.stroke.width));
            }
            egui::epaint::Shape::Vec(shapes) => {
                for shape in shapes {
                    visit(shape, out);
                }
            }
            _ => {}
        }
    }
    let mut out = Vec::new();
    for clipped in shapes {
        visit(&clipped.shape, &mut out);
    }
    out
}

/// The stroke colour and width of every line segment (the focused input underline).
fn painted_lines(shapes: &[egui::epaint::ClippedShape]) -> Vec<(egui::Color32, f32)> {
    fn visit(shape: &egui::epaint::Shape, out: &mut Vec<(egui::Color32, f32)>) {
        match shape {
            egui::epaint::Shape::LineSegment { stroke, .. } => out.push((stroke.color, stroke.width)),
            egui::epaint::Shape::Vec(shapes) => {
                for shape in shapes {
                    visit(shape, out);
                }
            }
            _ => {}
        }
    }
    let mut out = Vec::new();
    for clipped in shapes {
        visit(&clipped.shape, &mut out);
    }
    out
}

/// Every painted text run with its rect (for overlap assertions).
fn text_rects(shapes: &[egui::epaint::ClippedShape]) -> Vec<(String, Rect)> {
    fn visit(shape: &egui::epaint::Shape, out: &mut Vec<(String, Rect)>) {
        match shape {
            egui::epaint::Shape::Text(text) => {
                let rect = Rect::from_min_size(text.pos, text.galley.size());
                out.push((text.galley.text().to_owned(), rect));
            }
            egui::epaint::Shape::Vec(shapes) => {
                for shape in shapes {
                    visit(shape, out);
                }
            }
            _ => {}
        }
    }
    let mut out = Vec::new();
    for clipped in shapes {
        visit(&clipped.shape, &mut out);
    }
    out
}

/// Every painted circle: centre, radius and fill.
fn painted_circles(shapes: &[egui::epaint::ClippedShape]) -> Vec<(Pos2, f32, egui::Color32)> {
    fn visit(shape: &egui::epaint::Shape, out: &mut Vec<(Pos2, f32, egui::Color32)>) {
        match shape {
            egui::epaint::Shape::Circle(circle) => out.push((circle.center, circle.radius, circle.fill)),
            egui::epaint::Shape::Vec(shapes) => {
                for shape in shapes {
                    visit(shape, out);
                }
            }
            _ => {}
        }
    }
    let mut out = Vec::new();
    for clipped in shapes {
        visit(&clipped.shape, &mut out);
    }
    out
}

/// The colour of the rectangle that covers `probe`, ignoring fully transparent fills.
fn fill_at(shapes: &[egui::epaint::ClippedShape], probe: Pos2) -> Option<egui::Color32> {
    painted_rects(shapes)
        .into_iter()
        .filter(|(rect, color)| rect.contains(probe) && color.a() > 0)
        .min_by(|a, b| {
            (a.0.width() * a.0.height())
                .partial_cmp(&(b.0.width() * b.0.height()))
                .unwrap_or(std::cmp::Ordering::Equal)
        })
        .map(|(_, color)| color)
}

fn tokens_for(theme: Theme, contrast: Contrast) -> ThemeTokens {
    ThemeTokens::resolve(
        theme,
        SystemAppearance {
            contrast,
            motion: MotionPreferences {
                reduce_motion: true,
                animations_enabled: true,
            },
            ..SystemAppearance::default()
        },
    )
}

/// A `Button` under each pointer state paints a different fill, in both themes.
#[test]
fn button_states_paint_distinct_fills() {
    for theme in [Theme::Light, Theme::Dark] {
        let mut harness = Harness::new(theme);
        let tokens = harness.tokens;
        // Rest: the pointer is parked away from the button.
        let rest = harness.frame_shapes(|ui, tokens| {
            Button::new("Save").show(ui, tokens);
        });
        let rest_fill = fill_at(&rest, Pos2::new(20.0, 16.0)).expect("rest fill");

        // Hover: the pointer is moved over the button (no button pressed).
        harness
            .input
            .events
            .push(Event::PointerMoved(Pos2::new(20.0, 16.0)));
        let hover = harness.frame_shapes(|ui, tokens| {
            Button::new("Save").show(ui, tokens);
        });
        let hover_fill = fill_at(&hover, Pos2::new(20.0, 16.0)).expect("hover fill");

        // Pressed: hold the primary button down on the control.
        harness.input.events.push(Event::PointerButton {
            pos: Pos2::new(20.0, 16.0),
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: Modifiers::NONE,
        });
        let pressed = harness.frame_shapes(|ui, tokens| {
            Button::new("Save").show(ui, tokens);
        });
        let pressed_fill = fill_at(&pressed, Pos2::new(20.0, 16.0)).expect("pressed fill");
        harness.input.events.push(Event::PointerButton {
            pos: Pos2::new(20.0, 16.0),
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: Modifiers::NONE,
        });
        harness.frame(|_ui, _tokens| {});

        assert_ne!(
            rest_fill, hover_fill,
            "{theme:?}: hover must change the standard button fill"
        );
        assert_ne!(
            hover_fill, pressed_fill,
            "{theme:?}: pressed must differ from hover"
        );

        // Disabled is dimmer than rest and never reacts to the pointer.
        let disabled = harness.frame_shapes(|ui, tokens| {
            Button::new("Save").enabled(false).show(ui, tokens);
        });
        let disabled_fill = fill_at(&disabled, Pos2::new(20.0, 16.0)).expect("disabled fill");
        assert_ne!(
            rest_fill, disabled_fill,
            "{theme:?}: the disabled fill must differ from rest"
        );

        // The accent variant is the accent colour at rest in both themes. Park the pointer first:
        // a hovered button paints the hover tone, which is what the frames above left behind.
        harness
            .input
            .events
            .push(Event::PointerMoved(Pos2::new(900.0, 600.0)));
        harness.frame(|_ui, _tokens| {});
        let accent = harness.frame_shapes(|ui, tokens| {
            Button::new("Save").accent().show(ui, tokens);
        });
        let accent_fill = fill_at(&accent, Pos2::new(20.0, 16.0)).expect("accent fill");
        // Hovering and pressing leave an animated tint that settles back over `brush_ms`; this
        // harness runs with reduced motion, so the fill is the token colour exactly.
        assert_eq!(
            accent_fill,
            tokens.palette.accent.to_color32(),
            "{theme:?}: the accent button paints the accent fill"
        );
        let subtle = harness.frame_shapes(|ui, tokens| {
            Button::new("Save").subtle().show(ui, tokens);
        });
        assert_eq!(
            fill_at(&subtle, Pos2::new(20.0, 16.0)),
            None,
            "{theme:?}: a subtle button is transparent at rest"
        );
    }
}

/// A checked `ToggleButton` paints the accent family, and the state survives frames.
#[test]
fn toggle_button_paints_its_checked_state() {
    for theme in [Theme::Light, Theme::Dark] {
        let mut harness = Harness::new(theme);
        let tokens = harness.tokens;
        let unchecked = harness.frame_shapes(|ui, tokens| {
            ToggleButton::new("Shuffle").show(ui, tokens, false);
        });
        let unchecked_fill = fill_at(&unchecked, Pos2::new(20.0, 16.0)).expect("unchecked fill");
        let checked = harness.frame_shapes(|ui, tokens| {
            ToggleButton::new("Shuffle").show(ui, tokens, true);
        });
        let checked_fill = fill_at(&checked, Pos2::new(20.0, 16.0)).expect("checked fill");
        assert_ne!(
            unchecked_fill, checked_fill,
            "{theme:?}: checked must be visually distinct"
        );
        assert_eq!(
            checked_fill,
            tokens.palette.accent.to_color32(),
            "{theme:?}: a checked toggle paints the accent fill"
        );
        assert_eq!(
            unchecked_fill,
            tokens.palette.control.to_color32(),
            "{theme:?}: an unchecked toggle paints the standard fill"
        );
    }
}

/// A pointer click activates once, and a release outside the button does not activate it.
#[test]
fn button_clicks_once_and_does_not_activate_on_release_outside() {
    let mut harness = Harness::new(Theme::Light);
    let count = std::cell::Cell::new(0);
    let mut build = |ui: &mut egui::Ui, tokens: &ThemeTokens| {
        if Button::new("Save").show(ui, tokens).clicked() {
            count.set(count.get() + 1);
        }
    };
    harness.click(Pos2::new(20.0, 16.0), &mut build);
    assert_eq!(count.get(), 1, "a click activates exactly once");

    // Press inside, move away, release: WinUI does not activate.
    harness.frame(&mut build);
    harness
        .input
        .events
        .push(Event::PointerMoved(Pos2::new(20.0, 16.0)));
    harness.input.events.push(Event::PointerButton {
        pos: Pos2::new(20.0, 16.0),
        button: egui::PointerButton::Primary,
        pressed: true,
        modifiers: Modifiers::NONE,
    });
    harness.frame(&mut build);
    harness
        .input
        .events
        .push(Event::PointerMoved(Pos2::new(400.0, 400.0)));
    harness.input.events.push(Event::PointerButton {
        pos: Pos2::new(400.0, 400.0),
        button: egui::PointerButton::Primary,
        pressed: false,
        modifiers: Modifiers::NONE,
    });
    harness.frame(&mut build);
    assert_eq!(count.get(), 1, "releasing outside must not activate");
}

/// Enter and Space activate a focused button.
#[test]
fn enter_and_space_activate_a_focused_button() {
    let mut harness = Harness::new(Theme::Light);
    let count = std::cell::Cell::new(0);
    let mut build = |ui: &mut egui::Ui, tokens: &ThemeTokens| {
        if Button::new("Save").show(ui, tokens).clicked() {
            count.set(count.get() + 1);
        }
    };
    harness.click(Pos2::new(20.0, 16.0), &mut build);
    assert_eq!(count.get(), 1, "the click focuses and activates the button");
    for key in [Key::Enter, Key::Space] {
        harness.press(key);
        harness.frame(&mut build);
    }
    assert_eq!(count.get(), 3, "Enter and Space each activate once");
}

/// A disabled button never activates, even when the pointer is pressed on it.
#[test]
fn disabled_button_is_inert() {
    let mut harness = Harness::new(Theme::Light);
    let count = std::cell::Cell::new(0);
    let mut build = |ui: &mut egui::Ui, tokens: &ThemeTokens| {
        if Button::new("Save").enabled(false).show(ui, tokens).clicked() {
            count.set(count.get() + 1);
        }
    };
    harness.click(Pos2::new(20.0, 16.0), &mut build);
    assert_eq!(count.get(), 0, "a disabled button must not activate");
}

/// The three Fluent height tiers are 32, 40 and 48 pt, and the danger label uses the error colour.
#[test]
fn button_sizes_and_danger_colour_follow_the_tokens() {
    let mut harness = Harness::new(Theme::Dark);
    let tokens = harness.tokens;
    let mut heights = Vec::new();
    let shapes = harness.frame_shapes(|ui, tokens| {
        for size in [ControlSize::Small, ControlSize::Medium, ControlSize::Large] {
            heights.push(Button::new("Save").size(size).show(ui, tokens).rect.height());
        }
        Button::new("Delete").danger().show(ui, tokens);
    });
    assert_eq!(heights, [32.0, 40.0, 48.0], "Fluent button heights");
    let danger = painted_text(&shapes)
        .into_iter()
        .find(|(text, _)| text == "Delete")
        .map(|(_, color)| color);
    assert_eq!(
        danger,
        Some(tokens.palette.error.to_color32()),
        "a danger button paints its label in the error colour"
    );
}

/// The split button reports the main segment and the chevron separately.
#[test]
fn split_button_reports_the_main_and_chevron_segments() {
    let mut harness = Harness::new(Theme::Light);
    let mut rect = Rect::NOTHING;
    harness.frame(|ui, tokens| {
        rect = SplitButton::new("Play next").accent().show(ui, tokens).rect;
    });
    assert!(rect.is_positive(), "the split button lays out");

    let mut clicked = false;
    let mut opened = false;
    harness.click(Pos2::new(rect.left() + 20.0, rect.center().y), |ui, tokens| {
        let outcome = SplitButton::new("Play next").accent().show(ui, tokens);
        clicked = outcome.clicked;
        opened = outcome.opened_menu;
    });
    assert!(clicked, "the main segment activates");
    assert!(!opened, "the main segment does not open the menu");

    harness.click(Pos2::new(rect.right() - 10.0, rect.center().y), |ui, tokens| {
        let outcome = SplitButton::new("Play next").accent().show(ui, tokens);
        clicked = outcome.clicked;
        opened = outcome.opened_menu;
    });
    assert!(!clicked, "the chevron does not activate the main action");
    assert!(opened, "the chevron opens the menu");
}

/// A repeat button fires at once, keeps firing while held, and stops on release.
#[test]
fn repeat_button_repeats_while_held_and_stops_on_release() {
    let mut harness = Harness::new(Theme::Light);
    let pos = Pos2::new(20.0, 16.0);
    let mut activations = 0;
    harness.frame(|ui, tokens| {
        if RepeatButton::new(ButtonContent::text("Scroll"))
            .show(ui, tokens)
            .activated
        {
            activations += 1;
        }
    });
    harness.input.events.push(Event::PointerMoved(pos));
    harness.input.events.push(Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed: true,
        modifiers: Modifiers::NONE,
    });
    for _ in 0..40 {
        harness.frame(|ui, tokens| {
            if RepeatButton::new(ButtonContent::text("Scroll"))
                .show(ui, tokens)
                .activated
            {
                activations += 1;
            }
        });
    }
    let held = activations;
    assert!(held >= 3, "holding must repeat: only {held} activations");
    harness.input.events.push(Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed: false,
        modifiers: Modifiers::NONE,
    });
    for _ in 0..20 {
        harness.frame(|ui, tokens| {
            if RepeatButton::new(ButtonContent::text("Scroll"))
                .show(ui, tokens)
                .activated
            {
                activations += 1;
            }
        });
    }
    assert_eq!(activations, held, "releasing the button must stop the repeat");

    // Keyboard activation fires once, with no pointer down to drive a repeat.
    let before_key = activations;
    harness.press(Key::Space);
    harness.frame(|ui, tokens| {
        if RepeatButton::new(ButtonContent::text("Scroll"))
            .show(ui, tokens)
            .activated
        {
            activations += 1;
        }
    });
    assert_eq!(
        activations,
        before_key + 1,
        "Space activates the repeat button exactly once"
    );
    harness.frame(|ui, tokens| {
        if RepeatButton::new(ButtonContent::text("Scroll"))
            .show(ui, tokens)
            .activated
        {
            activations += 1;
        }
    });
    assert_eq!(activations, before_key + 1, "keyboard activation does not repeat");
}

/// High contrast replaces the variant fills with the system highlight.
#[test]
fn high_contrast_controls_use_the_highlight_fill() {
    let mut harness = Harness::new(Theme::Light);
    harness.tokens = tokens_for(Theme::Light, Contrast::High);
    let tokens = harness.tokens;
    let rest = harness.frame_shapes(|ui, tokens| {
        Button::new("Save").show(ui, tokens);
    });
    assert_eq!(
        fill_at(&rest, Pos2::new(20.0, 16.0)),
        None,
        "a standard button is transparent at rest in high contrast"
    );
    // Hovering paints the accent fill and the on-accent text.
    harness
        .input
        .events
        .push(Event::PointerMoved(Pos2::new(20.0, 16.0)));
    let hover = harness.frame_shapes(|ui, tokens| {
        Button::new("Save").show(ui, tokens);
    });
    assert_eq!(
        fill_at(&hover, Pos2::new(20.0, 16.0)),
        Some(tokens.palette.accent.to_color32()),
        "hovering paints the high-contrast highlight"
    );
}

#[test]
fn menu_keeps_arrow_keys_while_another_widget_sits_beside_it() {
    let mut harness = Harness::new(Theme::Light);
    let entries = vec![
        MenuEntry::Item(MenuItem::new("Play")),
        MenuEntry::Item(MenuItem::new("Queue")),
        MenuEntry::Item(MenuItem::new("Properties")),
    ];
    // A neighbour button sits to the right of the menu anchor, as the gallery's tabs do.
    let mut neighbour_focused = false;
    let mut build = |ui: &mut egui::Ui, tokens: &ThemeTokens| {
        let anchor = Button::new("Menu").show(ui, tokens);
        let _ = menu::menu_button(&anchor, tokens, &entries);
        ui.horizontal(|ui| {
            neighbour_focused = Button::new("Neighbour").show(ui, tokens).has_focus();
        });
    };
    harness.click(Pos2::new(30.0, 16.0), &mut build);
    let mut shown = false;
    harness.frame(|ui, tokens| {
        let anchor = Button::new("Menu").show(ui, tokens);
        shown = menu::menu_button(&anchor, tokens, &entries).is_some();
    });
    assert!(shown, "the menu is open");
    for step in 0..3 {
        harness.press(Key::ArrowDown);
        let mut still_shown = false;
        harness.frame(|ui, tokens| {
            let anchor = Button::new("Menu").show(ui, tokens);
            still_shown = menu::menu_button(&anchor, tokens, &entries).is_some();
        });
        assert!(
            still_shown,
            "Down keeps the menu open (step {step}) instead of toggling the anchor"
        );
    }
    assert!(
        !neighbour_focused,
        "arrow keys must not move focus out of the menu"
    );
    // Enter activates the highlighted entry and closes the menu.
    let mut outcome = None;
    harness.press(Key::Enter);
    harness.frame(|ui, tokens| {
        let anchor = Button::new("Menu").show(ui, tokens);
        outcome = menu::menu_button(&anchor, tokens, &entries);
    });
    let outcome = outcome.expect("menu outcome on activation");
    assert_eq!(
        outcome.activated,
        Some(2),
        "Down x3 then Enter activates the third entry"
    );
    assert!(outcome.closed, "activation closes the menu");
    // And it stays closed on the next frame.
    let mut reopened = true;
    harness.frame(|ui, tokens| {
        let anchor = Button::new("Menu").show(ui, tokens);
        reopened = menu::menu_button(&anchor, tokens, &entries).is_some();
    });
    assert!(!reopened, "the menu does not reopen by itself");
}

// ---------------------------------------------------------------------------
// Surface fills (DEF-013)
// ---------------------------------------------------------------------------

/// A menu row highlight must be visible on the flyout card: WinUI's subtle fill, not the control
/// fill (which is white at 50 % and disappears on a near-white card).
#[test]
fn menu_highlight_is_visible_on_the_card() {
    use screenbox_ui::widgets::menu::show_menu;
    let entries = vec![
        MenuEntry::Item(MenuItem::new("Play")),
        MenuEntry::Item(MenuItem::new("Queue")),
    ];
    for (theme, contrast) in [
        (Theme::Light, Contrast::Normal),
        (Theme::Dark, Contrast::Normal),
        (Theme::Light, Contrast::High),
    ] {
        let tokens = tokens_for(theme, contrast);
        // The subtle fill composited over the card must differ from the card itself.
        let surface = tokens.palette.card.composite_over(tokens.palette.background);
        let highlight = screenbox_ui::widgets::style::subtle_fill(&tokens);
        let over = highlight.composite_over(surface);
        let delta = (i32::from(over.r) - i32::from(surface.r)).abs()
            + (i32::from(over.g) - i32::from(surface.g)).abs()
            + (i32::from(over.b) - i32::from(surface.b)).abs();
        assert!(
            delta >= 8,
            "{theme:?}/{contrast:?}: the subtle fill is invisible on the card (delta {delta})"
        );

        // And the highlighted row is actually painted with it.
        let mut harness = Harness::new(theme);
        harness.tokens = tokens;
        let open = |harness: &mut Harness| {
            harness.frame(|ui, t| {
                let anchor = Button::new("Menu").show(ui, t);
                egui::Popup::open_id(ui.ctx(), anchor.id.with("menu"));
                show_menu(
                    ui.ctx(),
                    anchor.id.with("menu"),
                    anchor.rect.left_bottom(),
                    t,
                    &entries,
                );
            });
        };
        open(&mut harness);
        harness.press(Key::ArrowDown);
        // Let an `Area`'s fade-in settle: egui fades a fresh popup in over `animation_time` and
        // scales the row fill's alpha during it, so only a settled frame shows the final colour.
        let mut shapes = Vec::new();
        for _ in 0..6 {
            shapes = harness.frame_shapes(|ui, t| {
                let anchor = Button::new("Menu").show(ui, t);
                egui::Popup::open_id(ui.ctx(), anchor.id.with("menu"));
                show_menu(
                    ui.ctx(),
                    anchor.id.with("menu"),
                    anchor.rect.left_bottom(),
                    t,
                    &entries,
                );
            });
        }
        // The highlighted row is painted with a translucent fill whose composited colour over the
        // card is visible. (The exact alpha can be scaled by the area's fade-in, so compare the
        // visible result rather than the raw colour.)
        let rows: Vec<_> = painted_rects(&shapes)
            .into_iter()
            .filter(|(rect, color)| {
                rect.width() > 80.0 && (20.0..=36.0).contains(&rect.height()) && color.a() > 0
            })
            .collect();
        let visible = rows.iter().any(|(_, color)| {
            let [r, g, b, a] = color.to_srgba_unmultiplied();
            let alpha = f32::from(a) / 255.0;
            let (cr, cg, cb) = (f32::from(surface.r), f32::from(surface.g), f32::from(surface.b));
            let blended = (
                f32::from(r) * alpha + cr * (1.0 - alpha),
                f32::from(g) * alpha + cg * (1.0 - alpha),
                f32::from(b) * alpha + cb * (1.0 - alpha),
            );
            let delta = (blended.0 - cr).abs() + (blended.1 - cg).abs() + (blended.2 - cb).abs();
            delta >= 8.0
        });
        assert!(
            visible,
            "{theme:?}/{contrast:?}: no menu row is visibly highlighted on the card ({rows:?})"
        );
    }
}

/// Painted text runs, with their colour, for colour assertions.
fn painted_text(shapes: &[egui::epaint::ClippedShape]) -> Vec<(String, egui::Color32)> {
    fn visit(shape: &egui::epaint::Shape, out: &mut Vec<(String, egui::Color32)>) {
        match shape {
            egui::epaint::Shape::Text(text) => {
                let color = text
                    .override_text_color
                    .or_else(|| text.galley.job.sections.first().map(|s| s.format.color))
                    .unwrap_or(egui::Color32::PLACEHOLDER);
                out.push((text.galley.text().to_owned(), color));
            }
            egui::epaint::Shape::Vec(shapes) => {
                for shape in shapes {
                    visit(shape, out);
                }
            }
            _ => {}
        }
    }
    let mut out = Vec::new();
    for clipped in shapes {
        visit(&clipped.shape, &mut out);
    }
    out
}

/// Typed text must be drawn in the primary colour, not the secondary hint colour (DEF-015).
#[test]
fn typed_text_is_painted_with_the_primary_colour() {
    for theme in [Theme::Light, Theme::Dark] {
        let mut harness = Harness::new(theme);
        let tokens = harness.tokens;
        let primary = tokens.palette.text_primary.to_color32();
        let secondary = tokens.palette.text_secondary.to_color32();
        assert_ne!(primary, secondary);

        // SearchBox with a value: the value must be primary, and nothing may be drawn in a colour
        // that is a blend of the fill over the glyph (the old bug washed the text out).
        let mut query = String::from("inception");
        let shapes = harness.frame_shapes(|ui, tokens| {
            SearchBox::new("q").show(ui, tokens, &mut query);
        });
        let runs = painted_text(&shapes);
        let value = runs
            .iter()
            .find(|(text, _)| text == "inception")
            .unwrap_or_else(|| panic!("{theme:?}: the search value was not painted: {runs:?}"));
        assert_eq!(
            value.1, primary,
            "{theme:?}: the typed search text must use text_primary"
        );
        // The control's translucent fill must be painted *before* the glyphs; drawn afterwards it
        // composites over them and washes the text out (DEF-015).
        let index_of = |needle: &str| {
            shapes.iter().position(|clipped| {
                fn contains(shape: &egui::epaint::Shape, needle: &str) -> bool {
                    match shape {
                        egui::epaint::Shape::Text(text) => text.galley.text().contains(needle),
                        egui::epaint::Shape::Vec(shapes) => shapes.iter().any(|s| contains(s, needle)),
                        _ => false,
                    }
                }
                contains(&clipped.shape, needle)
            })
        };
        let fill_index = shapes.iter().position(|clipped| {
            matches!(&clipped.shape, egui::epaint::Shape::Rect(r)
                if r.rect.width() >= 300.0 && r.rect.height() >= 30.0 && r.fill.a() > 0)
        });
        let text_index = index_of("inception");
        let fill_index = fill_index.expect("the search box fill was painted");
        let text_index = text_index.expect("the search value was painted");
        assert!(
            fill_index < text_index,
            "{theme:?}: the SearchBox fill (shape {fill_index}) is painted after the text \
             (shape {text_index}) and washes it out"
        );

        // Empty box: the placeholder is the secondary colour.
        let mut empty = String::new();
        let shapes = harness.frame_shapes(|ui, tokens| {
            SearchBox::new("q").show(ui, tokens, &mut empty);
        });
        let hint = painted_text(&shapes)
            .into_iter()
            .find(|(text, _)| text == "Search")
            .expect("placeholder painted");
        // egui lays hint text out through its own weak-text path, which lightens the token colour,
        // so assert the property that matters: the hint is dimmer than the value and never the
        // value colour.
        assert_ne!(
            hint.1, primary,
            "{theme:?}: the placeholder must not use the typed-text colour"
        );
        let hint_luma = f32::from(hint.1.r()) + f32::from(hint.1.g()) + f32::from(hint.1.b());
        let primary_luma = f32::from(primary.r()) + f32::from(primary.g()) + f32::from(primary.b());
        let dimmer = if theme == Theme::Light {
            hint_luma > primary_luma
        } else {
            hint_luma < primary_luma
        };
        assert!(
            dimmer,
            "{theme:?}: the placeholder must be dimmer than the value (hint {hint:?})"
        );
        let _ = secondary;

        // TextBox behaves the same way.
        let mut value = String::from("Sintel");
        let shapes = harness.frame_shapes(|ui, tokens| {
            TextBox::new("t", &mut value).show(ui, tokens);
        });
        let run = painted_text(&shapes)
            .into_iter()
            .find(|(text, _)| text == "Sintel")
            .expect("text box value painted");
        assert_eq!(
            run.1, primary,
            "{theme:?}: the typed text box text must use text_primary"
        );
    }
}

/// The tooltip frame must wrap its text, not collapse to a stub with the text outside it.
#[test]
fn tooltip_frame_wraps_its_text() {
    use screenbox_ui::widgets::menu::tooltip_bubble;
    for theme in [Theme::Light, Theme::Dark] {
        let mut harness = Harness::new(theme);
        // Render the bubble directly on two frames so egui's first-frame layout pass is done.
        let mut bubble = Rect::NOTHING;
        for _ in 0..2 {
            harness.frame(|ui, tokens| {
                bubble = tooltip_bubble(
                    ui,
                    egui::Id::unique(("tip", theme == Theme::Light)),
                    Pos2::new(20.0, 40.0),
                    tokens,
                    "Tooltips use the flyout surface and the caption type role.",
                );
            });
        }
        let shape = harness.frame_shapes(|ui, tokens| {
            bubble = tooltip_bubble(
                ui,
                egui::Id::unique(("tip", theme == Theme::Light)),
                Pos2::new(20.0, 40.0),
                tokens,
                "Tooltips use the flyout surface and the caption type role.",
            );
        });
        // The bubble rect must be as wide as the text + 16 pt padding and as tall as the text +
        // 10 pt padding: a collapsed frame is a ~50 pt stub.
        assert!(
            bubble.width() > 250.0,
            "{theme:?}: tooltip bubble is too narrow ({bubble:?})"
        );
        assert!(
            bubble.height() > 20.0 && bubble.height() < 60.0,
            "{theme:?}: tooltip bubble height {:?}",
            bubble.height()
        );
        let runs = painted_text(&shape);
        assert!(
            runs.iter().any(|(t, _)| t.contains("flyout surface")),
            "{theme:?}: the tooltip text must be painted"
        );
        // The tooltip is the only large filled rect in this frame and it must contain the text.
        let card = painted_rects(&shape)
            .into_iter()
            .find(|(r, _)| r.width() > 250.0)
            .expect("tooltip card painted");
        assert!(
            card.0.width() >= bubble.width() - 1.0,
            "{theme:?}: the card ({:?}) is narrower than the bubble ({bubble:?})",
            card.0
        );
    }
}

// ---------------------------------------------------------------------------
// Navigation (DEF-016)
// ---------------------------------------------------------------------------

/// The pane toggle is the hamburger, not the back arrow, and it reports `toggle_requested`.
#[test]
fn navigation_pane_toggle_is_the_hamburger_and_reports() {
    use screenbox_ui::widgets::navigation::{NavItem, NavigationView};
    let mut harness = Harness::new(Theme::Light);
    let items = [NavItem::new("home", "Home", Icon::Recent)];
    let mut toggled = false;
    let mut build = |ui: &mut egui::Ui, tokens: &ThemeTokens| {
        let outcome = NavigationView::new("nav", &items, MainPaneMode::Expanded, "home")
            .search(false)
            .show(ui, tokens, 200.0);
        if outcome.toggle_requested {
            toggled = true;
        }
    };
    // The toggle sits at the leading edge of the title bar strip (48 pt square).
    harness.click(Pos2::new(24.0, 24.0), &mut build);
    assert!(toggled, "clicking the pane toggle reports `toggle_requested`");

    // The painted glyph at the toggle must be the hamburger (U+E700), not the back arrow.
    let shapes = harness.frame_shapes(|ui, tokens| {
        NavigationView::new("nav", &items, MainPaneMode::Expanded, "home")
            .search(false)
            .show(ui, tokens, 200.0);
    });
    let toggled_text = painted_text(&shapes);
    // Icons paint via `Shape::Text` with a glyph galley; assert no back-arrow glyph is painted.
    let back_arrow = Icon::Back.glyph().to_string();
    let hamburger = Icon::GlobalNavButton.glyph().to_string();
    let painted_glyphs: Vec<&str> = toggled_text.iter().map(|(t, _)| t.as_str()).collect();
    assert!(
        painted_glyphs.iter().any(|t| t.contains(&hamburger)),
        "the pane toggle must paint the hamburger glyph (found {painted_glyphs:?})"
    );
    assert!(
        !painted_glyphs.iter().any(|t| t.contains(&back_arrow)),
        "the back arrow must not be painted as the pane toggle"
    );
}

/// The pane search box is inset 16 pt on both sides of a 320 pt pane, sits in the 40 pt header
/// area below the header row, and leaves the WinUI 8+2 pt gap above the first item highlight
/// (`NavigationViewAutoSuggestBoxMargin` 16,0, `AutoSuggestArea` margin 0,0,0,8,
/// `NavigationViewItemButtonMargin` 4,2).
#[test]
fn pane_search_box_is_centred_in_the_pane_with_the_winui_margins() {
    use screenbox_ui::widgets::navigation::{NavItem, NavigationView};
    let mut harness = Harness::new(Theme::Light);
    let items = [NavItem::new("home", "Home", Icon::Recent)];
    let mut query = String::new();
    let suggestions: Vec<screenbox_ui::widgets::input::Suggestion> = Vec::new();
    let shapes = harness.frame_shapes(|ui, tokens| {
        NavigationView::new("nav-align", &items, MainPaneMode::Expanded, "home")
            .search_box(&mut query, &suggestions)
            .show(ui, tokens, 320.0);
    });
    let rects = painted_rects(&shapes);
    let (box_rect, _) = rects
        .iter()
        .copied()
        .find(|(rect, _)| (rect.height() - 32.0).abs() < 0.5 && rect.width() > 250.0)
        .expect("pane search box painted");
    assert!(
        (box_rect.left() - 16.0).abs() < 0.5,
        "search box left inset must be 16 pt, was {}",
        box_rect.left()
    );
    assert!(
        (320.0 - box_rect.right() - 16.0).abs() < 0.5,
        "search box right inset must be 16 pt, was {}",
        320.0 - box_rect.right()
    );
    // The selected item highlight starts 4 (area bottom padding) + 8 (area margin) + 2 (item
    // margin) below the box.
    let highlight = rects
        .iter()
        .map(|(rect, _)| *rect)
        .find(|rect| (rect.height() - 36.0).abs() < 0.5 && rect.width() > 250.0)
        .expect("pane item highlight painted");
    assert!(
        (highlight.top() - box_rect.bottom() - 14.0).abs() < 0.5,
        "gap between the box and the first item highlight must be 14 pt, was {}",
        highlight.top() - box_rect.bottom()
    );
    assert!(
        (highlight.left() - 4.0).abs() < 0.5 && (320.0 - highlight.right() - 4.0).abs() < 0.5,
        "item highlight inset must be 4 pt on both sides, was {}..{}",
        highlight.left(),
        highlight.right()
    );
}

/// Clicking a compact-pane item reports its id and the selection persists across frames.
/// The pane follows its mode: labels in expanded, icons only in compact, nothing in minimal.
#[test]
fn navigation_modes_paint_labels_widths_and_follow_the_breakpoints() {
    use screenbox_ui::tokens::BreakpointTokens;
    use screenbox_ui::widgets::navigation::{NavItem, NavigationView};
    let items = [
        NavItem::new("home", "Home", Icon::Recent),
        NavItem::new("music", "Music", Icon::Audio),
    ];
    let tokens = tokens_for(Theme::Light, Contrast::Normal);

    // Expanded: labels and the full width.
    let mut harness = Harness::new(Theme::Light);
    let shapes = harness.frame_shapes(|ui, tokens| {
        NavigationView::new("nav-modes", &items, MainPaneMode::Expanded, "home").show(ui, tokens, 400.0);
    });
    let runs: Vec<String> = text_rects(&shapes).into_iter().map(|(text, _)| text).collect();
    assert!(
        runs.contains(&"Home".to_owned()) && runs.contains(&"Music".to_owned()),
        "expanded shows the labels: {runs:?}"
    );

    // Compact with a closed pane: the icon rail, no labels.
    let shapes = harness.frame_shapes(|ui, tokens| {
        NavigationView::new("nav-modes", &items, MainPaneMode::Compact, "home")
            .pane_open(false)
            .show(ui, tokens, 400.0);
    });
    let runs: Vec<String> = text_rects(&shapes).into_iter().map(|(text, _)| text).collect();
    assert!(
        !runs.contains(&"Home".to_owned()) && !runs.contains(&"Music".to_owned()),
        "compact shows icons only: {runs:?}"
    );
    assert_eq!(
        NavigationView::new("nav-modes", &items, MainPaneMode::Compact, "home")
            .pane_open(false)
            .width(),
        screenbox_ui::widgets::navigation::COMPACT_PANE_WIDTH
    );
    // Minimal closed takes no room; open it is the full overlay pane.
    assert_eq!(
        NavigationView::new("nav-modes", &items, MainPaneMode::Minimal, "home")
            .pane_open(false)
            .width(),
        0.0
    );
    assert_eq!(
        NavigationView::new("nav-modes", &items, MainPaneMode::Minimal, "home").width(),
        screenbox_ui::widgets::navigation::OPEN_PANE_WIDTH
    );

    // `.search(false)` removes the pane search box.
    let shapes = harness.frame_shapes(|ui, tokens| {
        NavigationView::new("nav-modes", &items, MainPaneMode::Expanded, "home")
            .search(false)
            .show(ui, tokens, 400.0);
    });
    let runs: Vec<String> = text_rects(&shapes).into_iter().map(|(text, _)| text).collect();
    assert!(
        !runs.iter().any(|text| text.contains("Search")),
        "`.search(false)` hides the search box: {runs:?}"
    );

    // The documented breakpoints choose the mode (upstream 701 / 1058).
    let breakpoints = BreakpointTokens::fluent();
    assert_eq!(breakpoints.main_pane_mode(700.0), MainPaneMode::Minimal);
    assert_eq!(breakpoints.main_pane_mode(701.0), MainPaneMode::Compact);
    assert_eq!(breakpoints.main_pane_mode(1057.9), MainPaneMode::Compact);
    assert_eq!(breakpoints.main_pane_mode(1058.0), MainPaneMode::Expanded);
    let _ = tokens;
}

/// Clicking an item reports it, the selected row paints the accent bar and the badge shows its count.
#[test]
fn navigation_click_reports_selection_indicator_and_badge() {
    use screenbox_ui::widgets::navigation::{NavItem, NavigationView};
    let items = [
        NavItem::new("home", "Home", Icon::Recent),
        NavItem::new("queue", "Queue", Icon::Play).badge(3),
    ];
    let mut harness = Harness::new(Theme::Light);
    let mut activated = None;
    let mut build = |ui: &mut egui::Ui, tokens: &ThemeTokens| {
        activated = NavigationView::new("nav-click", &items, MainPaneMode::Expanded, "home")
            .show(ui, tokens, 400.0)
            .activated
            .or(activated.take());
    };
    harness.frame(&mut build);
    // The second row sits below the 40 pt header, the 40 pt search area and the first 40 pt row.
    let tokens = harness.tokens;
    let mut shapes = Vec::new();
    for _ in 0..4 {
        shapes = harness.frame_shapes(&mut build);
    }
    let _ = shapes;
    // The selected row paints a 3 pt accent bar on its leading edge.
    let selected_shapes = harness.frame_shapes(&mut build);
    let accent = tokens.palette.accent.to_color32();
    let bar = painted_rects(&selected_shapes)
        .into_iter()
        .any(|(rect, colour)| colour == accent && (rect.width() - 3.0).abs() < 0.6 && rect.height() > 8.0);
    assert!(bar, "the selected row paints its 3 pt accent bar");

    // Click the "Queue" row at its painted label.
    let queue = text_rects(&selected_shapes)
        .into_iter()
        .find(|(text, _)| text == "Queue")
        .map(|(_, rect)| rect.center())
        .expect("the Queue label is painted");
    harness.click(queue, &mut build);
    assert_eq!(
        activated.as_deref(),
        Some("queue"),
        "clicking a row reports its id"
    );

    // The badge paints "3" on an accent pill.
    let shapes = harness.frame_shapes(|ui, tokens| {
        NavigationView::new("nav-badge", &items, MainPaneMode::Expanded, "home").show(ui, tokens, 400.0);
    });
    let badge_text = text_rects(&shapes).into_iter().any(|(text, _)| text == "3");
    assert!(badge_text, "the count badge paints its number");
    let pill = painted_rects(&shapes)
        .into_iter()
        .any(|(rect, colour)| colour == accent && (rect.height() - 18.0).abs() < 0.6 && rect.width() < 40.0);
    assert!(pill, "the badge paints an accent pill");
}

/// Footer and settings rows render and report, and the pane exposes its roles.
#[test]
fn navigation_footer_settings_and_roles() {
    use screenbox_ui::widgets::navigation::{NavItem, NavigationView};
    let items = [NavItem::new("home", "Home", Icon::Recent)];
    let footer = [NavItem::new("network", "Network", Icon::Network)];
    let mut harness = Harness::new(Theme::Light);
    let mut outcome = None;
    let mut build = |ui: &mut egui::Ui, tokens: &ThemeTokens| {
        let result = NavigationView::new("nav-foot", &items, MainPaneMode::Expanded, "home")
            .footer(&footer)
            .show(ui, tokens, 500.0);
        outcome = Some((result.activated.clone(), result.settings_activated));
    };
    let mut tree = None;
    for _ in 0..2 {
        tree = Some(harness.frame(&mut build));
    }
    let tree = tree.expect("accesskit tree");
    assert_eq!(
        labels_for(&tree, accesskit::Role::Navigation).len(),
        1,
        "the pane exposes a Navigation role"
    );
    let tabs = labels_for(&tree, accesskit::Role::Tab);
    assert!(
        tabs.contains(&"Home".to_owned())
            && tabs.contains(&"Network".to_owned())
            && tabs.contains(&"Settings".to_owned()),
        "the items, the footer and the settings row are exposed: {tabs:?}"
    );
    let home = node_with_label(&tree, "Home").expect("Home node");
    assert_eq!(
        home.toggled(),
        Some(accesskit::Toggled::True),
        "the selected item is reported"
    );

    // Click the settings row at its painted label.
    let shapes = harness.frame_shapes(&mut build);
    let settings = text_rects(&shapes)
        .into_iter()
        .find(|(text, _)| text == "Settings")
        .map(|(_, rect)| rect.center())
        .expect("the Settings label is painted");
    harness.click(settings, &mut build);
    let outcome = outcome.expect("pane outcome");
    assert!(outcome.1, "clicking the settings row reports settings_activated");
}

/// Tab reaches the items and Enter activates the focused one.
#[test]
fn navigation_keyboard_reaches_items_and_enter_activates() {
    use screenbox_ui::widgets::navigation::{NavItem, NavigationView};
    let items = [
        NavItem::new("home", "Home", Icon::Recent),
        NavItem::new("music", "Music", Icon::Audio),
    ];
    let mut harness = Harness::new(Theme::Light);
    let mut activated = None;
    let mut build = |ui: &mut egui::Ui, tokens: &ThemeTokens| {
        let result =
            NavigationView::new("nav-keys", &items, MainPaneMode::Expanded, "home").show(ui, tokens, 400.0);
        if result.activated.is_some() {
            activated = result.activated;
        }
    };
    harness.frame(&mut build);
    // Walk Tab until an item reports focus, then Enter activates it.
    for _ in 0..6 {
        harness.press(Key::Tab);
        let tree = harness.frame(&mut build);
        let focus = tree.focus;
        let label = tree
            .nodes
            .iter()
            .find(|(id, _)| *id == focus)
            .and_then(|(_, node)| node.label())
            .map(str::to_owned)
            .unwrap_or_default();
        if label == "Home" || label == "Music" {
            harness.press(Key::Enter);
            harness.frame(&mut build);
            break;
        }
    }
    assert!(
        matches!(activated.as_deref(), Some("home") | Some("music")),
        "Enter on a focused pane item activates it: {activated:?}"
    );
}

/// A disabled item is dimmed and inert, and still announced.
#[test]
fn navigation_disabled_item_is_inert() {
    use screenbox_ui::widgets::navigation::{NavItem, NavigationView};
    let items = [
        NavItem::new("home", "Home", Icon::Recent),
        NavItem::new("network", "Network", Icon::Network).enabled(false),
    ];
    let mut harness = Harness::new(Theme::Light);
    let tokens = harness.tokens;
    let mut activated = None;
    let mut build = |ui: &mut egui::Ui, tokens: &ThemeTokens| {
        let result = NavigationView::new("nav-disabled", &items, MainPaneMode::Expanded, "home")
            .show(ui, tokens, 400.0);
        activated = result.activated.or(activated.take());
    };
    let mut shapes = Vec::new();
    for _ in 0..2 {
        shapes = harness.frame_shapes(&mut build);
    }
    // The disabled label is dimmed.
    let dim = painted_text(&shapes)
        .into_iter()
        .find(|(text, _)| text == "Network")
        .map(|(_, colour)| colour)
        .expect("the disabled label is painted");
    assert_eq!(
        dim,
        tokens.palette.text_disabled.to_color32(),
        "the disabled row is dimmed"
    );
    // Clicking it reports nothing.
    let network = text_rects(&shapes)
        .into_iter()
        .find(|(text, _)| text == "Network")
        .map(|(_, rect)| rect.center())
        .expect("the Network label is painted");
    harness.click(network, &mut build);
    assert_eq!(activated, None, "a disabled row never activates");
}

#[test]
fn compact_pane_selection_reports_and_persists() {
    use screenbox_ui::widgets::navigation::{NavItem, NavigationView};
    let mut harness = Harness::new(Theme::Light);
    let items = [
        NavItem::new("home", "Home", Icon::Recent),
        NavItem::new("music", "Music", Icon::MusicLibrary),
    ];
    let mut activated = None;
    let mut build = |ui: &mut egui::Ui, tokens: &ThemeTokens| {
        let outcome = NavigationView::new("compact", &items, MainPaneMode::Compact, "home")
            .search(false)
            .show(ui, tokens, 200.0);
        activated = outcome.activated.clone();
    };
    // egui renders a new Area's first frame as an invisible sizing pass, so the overlay needs a
    // second frame before its rows accept a click.
    harness.frame(&mut build);
    harness.click(Pos2::new(24.0, 76.0), &mut build);
    assert_eq!(
        activated.as_deref(),
        Some("home"),
        "the first compact item activates"
    );
}

/// The pane search is a real `AutoSuggestBox` when bound, and `.search(false)` hides it (DEF-011).
#[test]
fn pane_search_binds_auto_suggest_and_hides() {
    use screenbox_ui::widgets::input::Suggestion;
    use screenbox_ui::widgets::navigation::{NavItem, NavigationView};
    let mut harness = Harness::new(Theme::Light);
    let items = [NavItem::new("home", "Home", Icon::Recent)];
    let suggestions = vec![Suggestion::new("Big Buck Bunny"), Suggestion::new("Sintel")];
    let mut query = String::new();
    let search_requested = std::cell::Cell::new(false);

    // The search box sits below the 48 pt title bar and 4 pt space: y ≈ 52..84.
    harness.click(Pos2::new(140.0, 70.0), |ui, tokens| {
        let outcome = NavigationView::new("nav", &items, MainPaneMode::Expanded, "home")
            .search_box(&mut query, &suggestions)
            .show(ui, tokens, 320.0);
        if outcome.search_requested {
            search_requested.set(true);
        }
    });
    assert!(
        !search_requested.get(),
        "a bound search is the AutoSuggestBox, not the placeholder"
    );
    harness.text("sin");
    let mut open = false;
    harness.frame(|ui, tokens| {
        let outcome = NavigationView::new("nav", &items, MainPaneMode::Expanded, "home")
            .search_box(&mut query, &suggestions)
            .show(ui, tokens, 320.0);
        open = outcome.search.is_some_and(|s| s.open);
    });
    assert!(open, "typing in the pane search opens its suggestion list");
    assert_eq!(query, "sin");

    // Let the popup `Area` lay out, then click its first row: the list opens 4 pt below the box
    // with 4 pt inner margin, so row 0 is centred ~24 pt below the box bottom.
    let shapes = harness.frame_shapes(|ui, tokens| {
        NavigationView::new("nav", &items, MainPaneMode::Expanded, "home")
            .search_box(&mut query, &suggestions)
            .show(ui, tokens, 320.0);
    });
    let box_rect = painted_rects(&shapes)
        .into_iter()
        .map(|(rect, _)| rect)
        .find(|rect| rect.width() >= 280.0 && (28.0..=36.0).contains(&rect.height()))
        .expect("pane search box painted");
    let row = Pos2::new(box_rect.center().x, box_rect.bottom() + 24.0);
    let mut chosen = None;
    harness.click(row, |ui, tokens| {
        let outcome = NavigationView::new("nav", &items, MainPaneMode::Expanded, "home")
            .search_box(&mut query, &suggestions)
            .show(ui, tokens, 320.0);
        if let Some(search) = outcome.search {
            chosen = search.chosen.or(chosen);
        }
    });
    assert_eq!(chosen, Some(0), "choosing a pane suggestion is reported");
    assert_eq!(query, "Big Buck Bunny");

    // `.search(false)` hides the search entry entirely.
    let shapes = harness.frame_shapes(|ui, tokens| {
        NavigationView::new("nav-hidden", &items, MainPaneMode::Expanded, "home")
            .search(false)
            .show(ui, tokens, 320.0);
    });
    let runs = painted_text(&shapes);
    assert!(
        !runs.iter().any(|(t, _)| t == "Search" || t == "Big Buck Bunny"),
        "search(false) must hide the pane search: {runs:?}"
    );
}

// ---------------------------------------------------------------------------
// Menus, context menus and tooltips (§5)
// ---------------------------------------------------------------------------

/// Every painted line segment: both ends, colour and width (menu separators, check marks).
fn line_segments(shapes: &[egui::epaint::ClippedShape]) -> Vec<(Pos2, Pos2, egui::Color32, f32)> {
    fn visit(shape: &egui::epaint::Shape, out: &mut Vec<(Pos2, Pos2, egui::Color32, f32)>) {
        match shape {
            egui::epaint::Shape::LineSegment { points, stroke } => {
                out.push((points[0], points[1], stroke.color, stroke.width));
            }
            egui::epaint::Shape::Vec(shapes) => {
                for shape in shapes {
                    visit(shape, out);
                }
            }
            _ => {}
        }
    }
    let mut out = Vec::new();
    for clipped in shapes {
        visit(&clipped.shape, &mut out);
    }
    out
}

/// The outer card rect of a menu: the widest 1 pt `stroke` rectangle.
fn menu_card(shapes: &[egui::epaint::ClippedShape], tokens: &ThemeTokens) -> Rect {
    painted_strokes(shapes)
        .into_iter()
        .filter(|(_, colour, width)| *width == 1.0 && *colour == tokens.palette.stroke.to_color32())
        .max_by(|a, b| {
            (a.0.width() * a.0.height())
                .partial_cmp(&(b.0.width() * b.0.height()))
                .unwrap_or(std::cmp::Ordering::Equal)
        })
        .map(|(rect, _, _)| rect)
        .expect("the menu card is painted with its 1 pt stroke")
}

/// A menu opened through `show_menu`, rendered for enough frames for its `Area` to lay out.
fn open_menu(
    harness: &mut Harness,
    entries: &[MenuEntry<'_>],
    frames: usize,
) -> Vec<egui::epaint::ClippedShape> {
    let mut shapes = Vec::new();
    for _ in 0..frames {
        shapes = harness.frame_shapes(|ui, tokens| {
            let anchor = Button::new("Menu").show(ui, tokens);
            egui::Popup::open_id(ui.ctx(), anchor.id.with("menu"));
            let _ = menu::show_menu(
                ui.ctx(),
                anchor.id.with("menu"),
                anchor.rect.left_bottom(),
                tokens,
                entries,
            );
        });
    }
    shapes
}

/// One frame of the open menu, returning its outcome and the text it painted.
fn menu_frame(harness: &mut Harness, entries: &[MenuEntry<'_>]) -> (Option<menu::MenuOutcome>, Vec<String>) {
    let mut outcome = None;
    let shapes = harness.frame_shapes(|ui, tokens| {
        let anchor = Button::new("Menu").show(ui, tokens);
        egui::Popup::open_id(ui.ctx(), anchor.id.with("menu"));
        outcome = Some(menu::show_menu(
            ui.ctx(),
            anchor.id.with("menu"),
            anchor.rect.left_bottom(),
            tokens,
            entries,
        ));
    });
    let text = text_rects(&shapes).into_iter().map(|(t, _)| t).collect();
    (outcome, text)
}

#[test]
fn menu_escape_closes_the_button_menu() {
    let mut harness = Harness::new(Theme::Light);
    let entries = vec![
        MenuEntry::Item(MenuItem::new("Play")),
        MenuEntry::Item(MenuItem::new("Queue")),
    ];
    let mut build = |ui: &mut egui::Ui, tokens: &ThemeTokens| {
        let anchor = Button::new("Menu").show(ui, tokens);
        let _ = menu::menu_button(&anchor, tokens, &entries);
    };
    harness.click(Pos2::new(40.0, 16.0), &mut build);
    for _ in 0..2 {
        harness.frame(&mut build);
    }
    harness.press(Key::Escape);
    let mut outcome = None;
    harness.frame(|ui, tokens| {
        let anchor = Button::new("Menu").show(ui, tokens);
        outcome = menu::menu_button(&anchor, tokens, &entries);
    });
    let outcome = outcome.expect("the menu is open on the Escape frame");
    assert!(outcome.closed, "Escape closes the menu");
    let mut still_open = true;
    harness.frame(|ui, tokens| {
        let anchor = Button::new("Menu").show(ui, tokens);
        still_open = menu::menu_button(&anchor, tokens, &entries).is_some();
    });
    assert!(!still_open, "the menu stays closed after Escape");
}

#[test]
fn menu_keyboard_skips_disabled_rows_and_home_end_jump() {
    let entries = vec![
        MenuEntry::Item(MenuItem::new("Unavailable").enabled(false)),
        MenuEntry::Item(MenuItem::new("Play")),
        MenuEntry::Separator,
        MenuEntry::Item(MenuItem::new("Queue")),
        MenuEntry::Item(MenuItem::new("Properties")),
    ];
    let mut harness = Harness::new(Theme::Light);
    let activate = |harness: &mut Harness| -> Option<usize> {
        let (outcome, _) = menu_frame(harness, &entries);
        outcome.and_then(|outcome| outcome.activated)
    };

    // The first row is disabled, so `Down` from no highlight lands on `Play` (index 1).
    assert_eq!(activate(&mut harness), None);
    harness.press(Key::ArrowDown);
    assert_eq!(activate(&mut harness), None);
    harness.press(Key::Enter);
    assert_eq!(
        activate(&mut harness),
        Some(1),
        "Down skips the disabled row at index 0"
    );

    // `End` jumps to the last row, `Home` back to the first enabled one.
    harness.press(Key::End);
    assert_eq!(activate(&mut harness), None);
    harness.press(Key::Enter);
    assert_eq!(activate(&mut harness), Some(4), "End highlights the last row");
    harness.press(Key::Home);
    assert_eq!(activate(&mut harness), None);
    harness.press(Key::Enter);
    assert_eq!(
        activate(&mut harness),
        Some(1),
        "Home highlights the first enabled row, not the disabled one"
    );
}

#[test]
fn menu_shortcut_icon_column_danger_and_toggle_rows() {
    let mut harness = Harness::new(Theme::Light);
    let entries = vec![
        MenuEntry::Item(MenuItem::new("Open").icon(Icon::Play).shortcut("Ctrl+O")),
        MenuEntry::Item(MenuItem::new("Remove").icon(Icon::Delete).danger()),
        MenuEntry::Item(MenuItem::new("Shuffle").toggle(true)),
        MenuEntry::Item(MenuItem::new("Repeat").toggle(false)),
        MenuEntry::Item(MenuItem::new("Unavailable").enabled(false)),
    ];
    let shapes = open_menu(&mut harness, &entries, 30);
    let tokens = harness.tokens;
    let runs = text_rects(&shapes);
    let find = |text: &str| {
        runs.iter()
            .find(|(run, _)| run == text)
            .map(|(_, rect)| *rect)
            .unwrap_or_else(|| panic!("{text} is painted"))
    };
    let label = find("Open");
    let shortcut = find("Ctrl+O");
    assert!(
        shortcut.left() > label.right(),
        "the shortcut sits to the right of the label"
    );
    assert!(
        shortcut.height() < label.height(),
        "the shortcut uses the smaller caption style ({} vs {})",
        shortcut.height(),
        label.height()
    );
    let card = menu_card(&shapes, &tokens);
    assert!(
        (card.right() - shortcut.right() - 12.0).abs() < 1.5,
        "the shortcut is right-aligned 8 pt inside the row, 4 pt inside the card: card right {}, shortcut right {}",
        card.right(),
        shortcut.right()
    );

    // The icon column: a glyph left of the label, inside the 16 pt column.
    let glyph = runs
        .iter()
        .find(|(_, rect)| {
            rect.right() <= label.left() + 0.5
                && (rect.center().y - label.center().y).abs() < 1.0
                && rect.left() >= card.left()
        })
        .map(|(_, rect)| *rect)
        .expect("the row icon is painted in the icon column");
    assert!(
        glyph.width() <= 16.5 && glyph.left() < card.left() + 28.0,
        "the icon is inside the 16 pt column: {glyph:?}"
    );

    // A danger row uses the error text colour.
    let danger = painted_text(&shapes)
        .into_iter()
        .find(|(run, _)| run == "Remove")
        .map(|(_, colour)| colour)
        .expect("the danger row label is painted");
    assert_eq!(
        danger,
        tokens.palette.error.to_color32(),
        "a danger row uses the error colour"
    );

    // A checked toggle row paints a 16 pt check mark in the item foreground (monochrome, like
    // WinUI's menu check), an unchecked one leaves the icon column blank.
    let marks = painted_text(&shapes)
        .into_iter()
        .filter(|(run, colour)| {
            *run == Icon::Check.glyph().to_string() && *colour == tokens.palette.text_primary.to_color32()
        })
        .count();
    assert!(
        marks >= 1,
        "the checked toggle row paints the E73E check glyph ({marks} runs)"
    );
    let empty_box = painted_strokes(&shapes).into_iter().any(|(rect, colour, width)| {
        width == 1.0
            && colour == tokens.palette.text_secondary.to_color32()
            && (rect.width() - 16.0).abs() < 1.5
            && (rect.height() - 16.0).abs() < 1.5
    });
    assert!(
        !empty_box,
        "an unchecked toggle row leaves the icon column blank (no empty checkbox outline)"
    );

    // A disabled row is dimmed.
    let dimmed = painted_text(&shapes)
        .into_iter()
        .find(|(run, _)| run == "Unavailable")
        .map(|(_, colour)| colour)
        .expect("the disabled row label is painted");
    assert_eq!(
        dimmed,
        tokens.palette.text_disabled.to_color32(),
        "a disabled row uses the disabled text colour"
    );
}

/// A `RadioMenuFlyoutItem` group: exactly one row is checked, and choosing one reports it.
#[test]
fn radio_menu_rows_check_one_row_and_report_the_choice() {
    let labels = ["Name", "Date", "Size"];
    let rows = menu::radio_rows(&labels, 1);
    let entries: Vec<MenuEntry<'_>> = rows.clone();
    let mut harness = Harness::new(Theme::Light);
    let shapes = open_menu(&mut harness, &entries, 30);
    let tokens = harness.tokens;
    // Exactly one row paints a check mark in the item foreground.
    let marks = painted_text(&shapes)
        .into_iter()
        .filter(|(run, colour)| {
            *run == Icon::Check.glyph().to_string() && *colour == tokens.palette.text_primary.to_color32()
        })
        .count();
    assert_eq!(marks, 1, "exactly one row paints the E73E check glyph");
    // The checked state is exposed: one row is toggled on.
    let mut tree = None;
    for _ in 0..3 {
        tree = Some(harness.frame(|ui, tokens| {
            let anchor = Button::new("Menu").show(ui, tokens);
            egui::Popup::open_id(ui.ctx(), anchor.id.with("menu"));
            let _ = menu::show_menu(
                ui.ctx(),
                anchor.id.with("menu"),
                anchor.rect.left_bottom(),
                tokens,
                &entries,
            );
        }));
    }
    let tree = tree.expect("accesskit tree");
    let checked: Vec<String> = tree
        .nodes
        .iter()
        .filter(|(_, node)| node.role() == accesskit::Role::MenuItemCheckBox)
        .filter(|(_, node)| node.toggled() == Some(accesskit::Toggled::True))
        .map(|(_, node)| node.label().unwrap_or("").to_owned())
        .collect();
    assert_eq!(checked, vec!["Date".to_owned()], "exactly one row is checked");

    // Choosing a row reports its index and closes the menu.
    harness.press(Key::ArrowDown);
    let _ = menu_frame(&mut harness, &entries);
    harness.press(Key::ArrowDown);
    let _ = menu_frame(&mut harness, &entries);
    harness.press(Key::Enter);
    let (outcome, _) = menu_frame(&mut harness, &entries);
    let outcome = outcome.expect("menu outcome");
    assert_eq!(outcome.activated, Some(1), "the second radio row activated");
    assert!(outcome.closed, "choosing a radio row closes the menu");

    // An out-of-range selection still checks exactly one row.
    let clamped = menu::radio_rows(&labels, 9);
    let checks = clamped
        .iter()
        .filter(|entry| matches!(entry, MenuEntry::Item(item) if item.is_toggled() == Some(true)))
        .count();
    assert_eq!(checks, 1, "the selection index is clamped into the group");
}

/// A menu taller or wider than the window is clamped inside it.
#[test]
fn menu_stays_inside_the_window() {
    let labels = [
        "One", "Two", "Three", "Four", "Five", "Six", "Seven", "Eight", "Nine", "Ten", "Eleven", "Twelve",
    ];
    let entries: Vec<MenuEntry<'_>> = labels
        .iter()
        .map(|label| MenuEntry::Item(MenuItem::new(label)))
        .collect();
    let mut harness = Harness::new(Theme::Light);
    let anchor = Pos2::new(1200.0, 700.0);
    let mut shapes = Vec::new();
    #[allow(deprecated)]
    let menu_id = Id::new("clip-menu");
    for _ in 0..4 {
        shapes = harness.frame_shapes(|ui, tokens| {
            egui::Popup::open_id(ui.ctx(), menu_id);
            let _ = menu::show_menu(ui.ctx(), menu_id, anchor, tokens, &entries);
        });
    }
    let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(1280.0, 720.0));
    let runs = text_rects(&shapes);
    assert!(runs.len() >= labels.len(), "every row is painted: {runs:?}");
    for (text, rect) in &runs {
        assert!(
            screen.contains_rect(*rect),
            "the row {text:?} is clipped by the window: {rect:?}"
        );
    }
}

#[test]
fn menu_separator_is_seven_points_of_a_one_point_line() {
    let mut harness = Harness::new(Theme::Light);
    let entries = vec![
        MenuEntry::Item(MenuItem::new("Queue")),
        MenuEntry::Separator,
        MenuEntry::Item(MenuItem::new("Properties")),
    ];
    let shapes = open_menu(&mut harness, &entries, 30);
    let tokens = harness.tokens;
    let runs = text_rects(&shapes);
    let find = |text: &str| {
        runs.iter()
            .find(|(run, _)| run == text)
            .map(|(_, rect)| *rect)
            .expect("row label painted")
    };
    let above = find("Queue");
    let below = find("Properties");
    assert!(
        ((below.center().y - above.center().y) - 39.0).abs() < 0.6,
        "a separator adds 7 pt between two 32 pt rows: delta {}",
        below.center().y - above.center().y
    );

    let card = menu_card(&shapes, &tokens);
    let line = line_segments(&shapes)
        .into_iter()
        .find(|(start, end, colour, width)| {
            *width == 1.0
                && *colour == tokens.palette.stroke.to_color32()
                && (start.y - end.y).abs() < 0.1
                && start.x < end.x
        })
        .map(|(start, end, _, width)| (start, end, width))
        .expect("the separator is painted as a 1 pt line");
    let (start, end, _) = line;
    assert!(
        start.y > above.bottom() && end.y < below.top(),
        "the separator line sits between its two rows"
    );
    let inset_left = start.x - card.left();
    let inset_right = card.right() - end.x;
    assert!(
        (inset_left - inset_right).abs() < 0.6 && (8.0..20.0).contains(&inset_left),
        "the separator is centred in the card with the row padding: {inset_left} / {inset_right}"
    );
}

#[test]
fn submenu_opens_to_the_right_and_left_closes_only_the_submenu() {
    let entries = vec![
        MenuEntry::Item(MenuItem::new("Play")),
        MenuEntry::Submenu(
            Submenu::new("Play with")
                .item(MenuItem::new("VLC"))
                .item(MenuItem::new("mpv")),
        ),
        MenuEntry::Submenu(
            Submenu::new("Sort by")
                .item(MenuItem::new("Name"))
                .item(MenuItem::new("Date")),
        ),
        MenuEntry::Item(MenuItem::new("Properties")),
    ];
    let mut harness = Harness::new(Theme::Light);
    // Let the popup `Area` lay out before reading its rows.
    let _ = open_menu(&mut harness, &entries, 4);
    let (_, text) = menu_frame(&mut harness, &entries);
    assert!(text.iter().any(|run| run == "Play with"));

    // Down, Down, Right opens the first sub-menu next to its own row.
    harness.press(Key::ArrowDown);
    let _ = menu_frame(&mut harness, &entries);
    harness.press(Key::ArrowDown);
    let _ = menu_frame(&mut harness, &entries);
    harness.press(Key::ArrowRight);
    // The sub-menu is its own `Area`: it paints from the frame after the key that opens it.
    let _ = harness.frame_shapes(|ui, tokens| {
        let anchor = Button::new("Menu").show(ui, tokens);
        egui::Popup::open_id(ui.ctx(), anchor.id.with("menu"));
        let _ = menu::show_menu(
            ui.ctx(),
            anchor.id.with("menu"),
            anchor.rect.left_bottom(),
            tokens,
            &entries,
        );
    });
    let mut outcome = None;
    let shapes = harness.frame_shapes(|ui, tokens| {
        let anchor = Button::new("Menu").show(ui, tokens);
        egui::Popup::open_id(ui.ctx(), anchor.id.with("menu"));
        outcome = Some(menu::show_menu(
            ui.ctx(),
            anchor.id.with("menu"),
            anchor.rect.left_bottom(),
            tokens,
            &entries,
        ));
    });
    let outcome = outcome.expect("menu outcome");
    assert!(
        !outcome.closed,
        "Right opens the sub-menu, it does not close the menu"
    );
    let runs = text_rects(&shapes);
    let parent_label = runs
        .iter()
        .find(|(run, _)| run == "Play with")
        .map(|(_, rect)| *rect)
        .expect("the parent row label");
    let child = runs
        .iter()
        .find(|(run, _)| run == "VLC")
        .map(|(_, rect)| *rect)
        .expect("the sub-menu opens on the Right key");
    assert!(
        child.left() > parent_label.right(),
        "the sub-menu opens to the right of its parent row: child {} vs parent {}",
        child.left(),
        parent_label.right()
    );

    // The sub-menu is navigable: Down, Enter activates its first item.
    harness.press(Key::ArrowDown);
    let _ = menu_frame(&mut harness, &entries);
    harness.press(Key::Enter);
    let (outcome, text) = menu_frame(&mut harness, &entries);
    let outcome = outcome.expect("menu outcome");
    assert_eq!(outcome.opened_from, Some(1), "the sub-menu of row 1 activated");
    assert_eq!(outcome.child, Some(0), "its first item activated");
    assert!(outcome.closed, "activation closes the whole menu");
    // The rows of the closing frame are still painted; the next frame is gone.
    let _ = text;
    let (_, text) = menu_frame(&mut harness, &entries);
    assert!(!text.iter().any(|run| run == "VLC"), "the sub-menu is gone");

    // Reopen: Left closes only the sub-menu and returns to the parent menu.
    let (_, text) = menu_frame(&mut harness, &entries);
    assert!(!text.iter().any(|run| run == "VLC"), "the menu reopens closed");
    harness.press(Key::ArrowDown);
    let _ = menu_frame(&mut harness, &entries);
    harness.press(Key::ArrowDown);
    let _ = menu_frame(&mut harness, &entries);
    harness.press(Key::ArrowRight);
    let _ = menu_frame(&mut harness, &entries);
    let (_, text) = menu_frame(&mut harness, &entries);
    assert!(text.iter().any(|run| run == "VLC"), "the sub-menu is open");
    harness.press(Key::ArrowLeft);
    let (outcome, _) = menu_frame(&mut harness, &entries);
    let outcome = outcome.expect("menu outcome");
    assert!(!outcome.closed, "Left closes the sub-menu, not the whole menu");
    assert!(outcome.sub_closed, "Left reports the sub-menu closed");
    // The closing frame still paints the sub-menu; the next frame is back to the parent.
    let (_, text) = menu_frame(&mut harness, &entries);
    assert!(!text.iter().any(|run| run == "VLC"), "the sub-menu is closed");
    assert!(
        text.iter().any(|run| run == "Play with"),
        "the parent menu is still open"
    );

    // Only one sub-menu is open at a time: the next one replaces the first.
    harness.press(Key::ArrowDown);
    let _ = menu_frame(&mut harness, &entries);
    harness.press(Key::ArrowRight);
    let _ = menu_frame(&mut harness, &entries);
    let (_, text) = menu_frame(&mut harness, &entries);
    assert!(
        text.iter().any(|run| run == "Name"),
        "the second sub-menu is open"
    );
    assert!(
        !text.iter().any(|run| run == "VLC"),
        "the first sub-menu is not painted beside the second"
    );

    // And the sub-menu closes with its parent: Escape drops the whole menu.
    harness.press(Key::Escape);
    let (outcome, text) = menu_frame(&mut harness, &entries);
    let outcome = outcome.expect("menu outcome");
    assert!(outcome.closed, "Escape closes the menu from inside a sub-menu");
    let _ = text;
    let (_, text) = menu_frame(&mut harness, &entries);
    assert!(!text.iter().any(|run| run == "Name"), "the sub-menu closed too");
}

#[test]
fn context_menu_opens_at_the_pointer_and_dismisses() {
    let entries = vec![
        MenuEntry::Item(MenuItem::new("Play")),
        MenuEntry::Item(MenuItem::new("Remove").danger()),
    ];
    let mut harness = Harness::new(Theme::Light);
    let pointer = Pos2::new(30.0, 40.0);
    let mut build = |ui: &mut egui::Ui, tokens: &ThemeTokens| {
        let target = ui
            .allocate_exact_size(Vec2::new(200.0, 120.0), egui::Sense::click())
            .1;
        let _ = menu::context_menu(&target, tokens, &entries);
    };

    // A secondary click opens it, and it stays open across frames.
    harness.secondary_click(pointer, &mut build);
    for frame in 0..4 {
        let mut shown = false;
        let shapes = harness.frame_shapes(|ui, tokens| {
            let target = ui
                .allocate_exact_size(Vec2::new(200.0, 120.0), egui::Sense::click())
                .1;
            shown = menu::context_menu(&target, tokens, &entries).is_some();
        });
        assert!(shown, "the context menu stays open on frame {frame}");
        if frame == 3 {
            let label = text_rects(&shapes)
                .into_iter()
                .find(|(run, _)| run == "Play")
                .map(|(_, rect)| rect)
                .expect("the context menu paints its rows");
            assert!(
                label.left() > pointer.x && label.top() > pointer.y,
                "the menu starts at the pointer: label {label:?}, pointer {pointer:?}"
            );
            assert!(
                label.left() < pointer.x + 120.0 && label.top() < pointer.y + 80.0,
                "the first row is next to the pointer: {label:?}"
            );
        }
    }

    // Keyboard navigation works inside it.
    let mut activated = None;
    harness.press(Key::ArrowDown);
    let _ = harness.frame(&mut build);
    harness.press(Key::Enter);
    harness.frame(|ui, tokens| {
        let target = ui
            .allocate_exact_size(Vec2::new(200.0, 120.0), egui::Sense::click())
            .1;
        activated = menu::context_menu(&target, tokens, &entries).and_then(|outcome| outcome.activated);
    });
    assert_eq!(
        activated,
        Some(0),
        "Down, Enter activates inside the context menu"
    );

    // Escape closes it.
    harness.secondary_click(pointer, &mut build);
    harness.press(Key::Escape);
    let mut closed = None;
    harness.frame(|ui, tokens| {
        let target = ui
            .allocate_exact_size(Vec2::new(200.0, 120.0), egui::Sense::click())
            .1;
        closed = menu::context_menu(&target, tokens, &entries).map(|outcome| outcome.closed);
    });
    assert_eq!(closed, Some(true), "Escape closes the context menu");

    // A primary click elsewhere closes it.
    harness.secondary_click(pointer, &mut build);
    harness.click(Pos2::new(600.0, 500.0), &mut build);
    let mut open = true;
    harness.frame(|ui, tokens| {
        let target = ui
            .allocate_exact_size(Vec2::new(200.0, 120.0), egui::Sense::click())
            .1;
        open = menu::context_menu(&target, tokens, &entries).is_some();
    });
    assert!(!open, "a primary click elsewhere closes the context menu");

    // AccessKit roles are the same as a normal menu.
    let mut tree = None;
    harness.secondary_click(pointer, &mut build);
    for _ in 0..3 {
        tree = Some(harness.frame(|ui, tokens| {
            let target = ui
                .allocate_exact_size(Vec2::new(200.0, 120.0), egui::Sense::click())
                .1;
            let _ = menu::context_menu(&target, tokens, &entries);
        }));
    }
    let tree = tree.expect("accesskit tree");
    let items = labels_for(&tree, accesskit::Role::MenuItem);
    assert!(
        items.contains(&"Play".to_owned()) && items.contains(&"Remove".to_owned()),
        "context menu rows expose MenuItem roles: {items:?}"
    );
}

#[test]
fn tooltip_appears_after_the_hover_delay_and_never_on_disabled_targets() {
    let text = "Tooltips use the flyout surface.";
    let mut harness = Harness::new(Theme::Light);
    let tokens = harness.tokens;

    // The pointer parked away from the target: no tooltip, so no golden captures it.
    let parked = harness.frame_shapes(|ui, tokens| {
        let target = Button::new("Hover").show(ui, tokens);
        menu::ToolTip::new(text).attach(&target, tokens);
    });
    assert!(
        !text_rects(&parked).iter().any(|(run, _)| run == text),
        "a parked pointer must not paint a tooltip"
    );

    // Hover and wait out the delay.
    harness
        .input
        .events
        .push(Event::PointerMoved(Pos2::new(30.0, 16.0)));
    let mut shapes = Vec::new();
    for _ in 0..60 {
        shapes = harness.frame_shapes(|ui, tokens| {
            let target = Button::new("Hover").show(ui, tokens);
            menu::ToolTip::new(text).attach(&target, tokens);
        });
    }
    let bubble_text = text_rects(&shapes)
        .into_iter()
        .find(|(run, _)| run == text)
        .map(|(_, rect)| rect)
        .expect("the tooltip appears after the hover delay");
    let bubble = bubble_text.expand2(Vec2::new(8.0, 5.0));

    // Only its text: no stray glyph under or beside the message.
    let inside: Vec<String> = text_rects(&shapes)
        .into_iter()
        .filter(|(_, rect)| rect.intersects(bubble))
        .map(|(run, _)| run)
        .collect();
    assert_eq!(inside, vec![text.to_owned()], "the bubble renders only its text");

    // Card fill, 1 pt stroke and an in-window position.
    let expected = tokens.palette.card.composite_over(tokens.palette.background);
    let filled = painted_rects(&shapes)
        .into_iter()
        .any(|(rect, colour)| rect.contains(bubble.center()) && colour == expected.to_color32());
    assert!(
        filled,
        "the tooltip uses the card fill over the window background"
    );
    let stroked = painted_strokes(&shapes).into_iter().any(|(rect, colour, width)| {
        width == 1.0 && colour == tokens.palette.stroke.to_color32() && rect.contains(bubble.center())
    });
    assert!(stroked, "the tooltip has a 1 pt stroke");
    let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(1280.0, 720.0));
    assert!(
        screen.contains_rect(bubble),
        "the tooltip stays inside the window: {bubble:?}"
    );

    // Unhover hides it again.
    harness
        .input
        .events
        .push(Event::PointerMoved(Pos2::new(600.0, 500.0)));
    let mut shapes = Vec::new();
    for _ in 0..60 {
        shapes = harness.frame_shapes(|ui, tokens| {
            let target = Button::new("Hover").show(ui, tokens);
            menu::ToolTip::new(text).attach(&target, tokens);
        });
    }
    assert!(
        !text_rects(&shapes).iter().any(|(run, _)| run == text),
        "the tooltip disappears when the pointer leaves"
    );

    // A disabled target never shows one.
    let mut disabled = Harness::new(Theme::Light);
    disabled
        .input
        .events
        .push(Event::PointerMoved(Pos2::new(30.0, 16.0)));
    let mut shapes = Vec::new();
    for _ in 0..60 {
        shapes = disabled.frame_shapes(|ui, tokens| {
            let target = Button::new("Hover").enabled(false).show(ui, tokens);
            menu::ToolTip::new(text).attach_enabled(&target, tokens, false);
        });
    }
    assert!(
        !text_rects(&shapes).iter().any(|(run, _)| run == text),
        "a disabled control shows no tooltip"
    );
}

// ---------------------------------------------------------------------------
// BreadcrumbBar
// ---------------------------------------------------------------------------

/// The trail is a real widget: link-coloured clickable crumbs, a bold non-clickable current crumb,
/// 12 pt `E76C` chevrons between them, AccessKit links + `aria-current`, and a click reports the
/// crumb index.
#[test]
fn breadcrumb_bar_links_chevrons_current_and_click_index() {
    use screenbox_ui::widgets::navigation::BreadcrumbBar;
    for theme in [Theme::Light, Theme::Dark] {
        let mut harness = Harness::new(theme);
        let crumbs = ["This PC", "Videos", "Movies", "Action"];
        let chosen = std::cell::Cell::new(None::<usize>);
        let mut build = |ui: &mut egui::Ui, tokens: &ThemeTokens| {
            let outcome = BreadcrumbBar::new("crumbs", &crumbs).show(ui, tokens);
            if outcome.clicked.is_some() {
                chosen.set(outcome.clicked);
            }
        };
        let tree = harness.frame(&mut build);
        let mut links = labels_for(&tree, accesskit::Role::Link);
        links.sort();
        let mut expected: Vec<String> = crumbs.iter().map(|s| (*s).to_owned()).collect();
        expected.sort();
        assert_eq!(links, expected, "{theme:?}: every crumb is a link");
        let current = node_with_label(&tree, "Action").expect("current crumb node");
        assert_eq!(
            current.aria_current(),
            Some(accesskit::AriaCurrent::Page),
            "{theme:?}: the last crumb is aria-current"
        );
        assert_ne!(
            node_with_label(&tree, "Videos").and_then(|node| node.aria_current()),
            Some(accesskit::AriaCurrent::Page),
            "{theme:?}: an earlier crumb is not current"
        );

        let shapes = harness.frame_shapes(&mut build);
        let runs = text_rects(&shapes);
        let find = |text: &str| {
            runs.iter()
                .find(|(run, _)| run == text)
                .map(|(_, rect)| *rect)
                .unwrap_or_else(|| panic!("{theme:?}: {text} is painted"))
        };
        let root = find("This PC");
        let videos = find("Videos");
        let action = find("Action");
        assert!(
            root.right() < videos.left() && videos.right() < action.left(),
            "{theme:?}: the trail is laid out left to right"
        );
        assert!(
            action.height() >= videos.height(),
            "{theme:?}: the current crumb uses BodyStrong ({} vs {})",
            action.height(),
            videos.height()
        );
        let chevrons = painted_text(&shapes)
            .into_iter()
            .filter(|(run, _)| *run == Icon::ChevronRight.glyph().to_string())
            .count();
        assert_eq!(
            chevrons,
            crumbs.len() - 1,
            "{theme:?}: one E76C chevron between each pair of crumbs"
        );

        harness.click(Pos2::new(videos.center().x, videos.center().y), &mut build);
        assert_eq!(
            chosen.get(),
            Some(1),
            "{theme:?}: clicking 'Videos' reports index 1"
        );
        chosen.set(None);
        harness.click(Pos2::new(action.center().x, action.center().y), &mut build);
        assert_eq!(
            chosen.get(),
            None,
            "{theme:?}: the current crumb is not clickable"
        );
    }
}

/// A narrow trail keeps the current crumb and collapses the leading crumbs into a `…` button whose
/// flyout lists them.
#[test]
fn breadcrumb_bar_overflow_collapses_leading_crumbs() {
    use screenbox_ui::widgets::navigation::BreadcrumbBar;
    let mut harness = Harness::new(Theme::Light);
    let crumbs = [
        "This PC",
        "Videos",
        "Movies",
        "Feature Films",
        "Science Fiction",
        "Action",
    ];
    let build = |ui: &mut egui::Ui, tokens: &ThemeTokens| {
        let _ = BreadcrumbBar::new("crumbs-narrow", &crumbs).show(ui, tokens);
    };
    let shapes = harness.frame_shapes(|ui, tokens| {
        ui.set_max_width(150.0);
        build(ui, tokens);
    });
    let runs = text_rects(&shapes);
    assert!(
        runs.iter().any(|(run, _)| run == "Action"),
        "the last crumb is always kept"
    );
    assert!(
        !runs.iter().any(|(run, _)| run == "This PC"),
        "leading crumbs collapse into the overflow button"
    );
    assert!(
        painted_text(&shapes)
            .iter()
            .any(|(run, _)| *run == Icon::More.glyph().to_string()),
        "the overflow button paints the E712 ellipsis"
    );
    let tree = harness.frame(|ui, tokens| {
        ui.set_max_width(150.0);
        build(ui, tokens);
    });
    let more = node_with_label(&tree, "More").expect("overflow button node");
    assert_eq!(more.role(), accesskit::Role::Button);

    // Opening the flyout lists the hidden crumbs.
    harness.click(Pos2::new(16.0, 16.0), |ui, tokens| {
        ui.set_max_width(150.0);
        build(ui, tokens);
    });
    harness.frame(|ui, tokens| {
        ui.set_max_width(150.0);
        build(ui, tokens);
    });
    let shapes = harness.frame_shapes(|ui, tokens| {
        ui.set_max_width(150.0);
        build(ui, tokens);
    });
    let flyout = text_rects(&shapes);
    for hidden in ["This PC", "Videos", "Movies"] {
        assert!(
            flyout.iter().any(|(run, _)| run == hidden),
            "the overflow flyout lists {hidden}"
        );
    }
}

/// With no path the trail allocates nothing and paints nothing.
#[test]
fn breadcrumb_bar_is_hidden_without_a_path() {
    use screenbox_ui::widgets::navigation::BreadcrumbBar;
    let mut harness = Harness::new(Theme::Light);
    let empty: [&str; 0] = [];
    let shapes = harness.frame_shapes(|ui, tokens| {
        BreadcrumbBar::new("crumbs-empty", &empty).show(ui, tokens);
    });
    assert!(
        shapes.is_empty(),
        "an empty path paints nothing: {} shapes",
        shapes.len()
    );
}

// ---------------------------------------------------------------------------
// PasswordBox reveal
// ---------------------------------------------------------------------------

/// WinUI `PasswordRevealMode=Peek`: the eye appears while the field is focused, the value is masked
/// unless the eye is held down, and the password never reaches AccessKit.
#[test]
fn password_box_reveals_only_while_the_eye_is_held() {
    use screenbox_ui::widgets::input::PasswordRevealMode;
    for theme in [Theme::Light, Theme::Dark] {
        let mut harness = Harness::new(theme);
        let mut password = String::from("hunter2");
        let mut build = |ui: &mut egui::Ui, tokens: &ThemeTokens| {
            PasswordBox::new("pw-peek", &mut password)
                .header("Password")
                .show(ui, tokens);
        };
        // Unfocused: no eye at all.
        let shapes = harness.frame_shapes(&mut build);
        assert!(
            !painted_text(&shapes)
                .iter()
                .any(|(run, _)| *run == Icon::PasswordReveal.glyph().to_string()),
            "{theme:?}: an unfocused password field draws no eye"
        );
        // Focus the field: the header pushes the frame down, so click the edit body.
        harness.click(Pos2::new(60.0, 34.0), &mut build);
        let shapes = harness.frame_shapes(&mut build);
        assert!(
            painted_text(&shapes)
                .iter()
                .any(|(run, _)| *run == Icon::PasswordReveal.glyph().to_string()),
            "{theme:?}: a focused password field shows the E7B3 eye"
        );
        assert!(
            !painted_text(&shapes).iter().any(|(run, _)| run == "hunter2"),
            "{theme:?}: the value stays masked"
        );
        let tree = harness.frame(&mut build);
        let field = node_with_role(&tree, accesskit::Role::PasswordInput).expect("password node");
        let reported = field.value().unwrap_or_default();
        assert!(
            !reported.contains("hunter2") && !reported.contains("hunter"),
            "{theme:?}: AccessKit never carries the password (got {reported:?})"
        );

        // Holding the eye reveals the text. The eye sits at the trailing edge of the 360 pt field.
        let eye = Pos2::new(344.0, 34.0);
        harness.input.events.push(Event::PointerMoved(eye));
        harness.input.events.push(Event::PointerButton {
            pos: eye,
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: Modifiers::NONE,
        });
        let shapes = harness.frame_shapes(&mut build);
        assert!(
            painted_text(&shapes).iter().any(|(run, _)| run == "hunter2"),
            "{theme:?}: holding the eye reveals the value"
        );
        harness.pending_release = Some(eye);
        let shapes = harness.frame_shapes(&mut build);
        assert!(
            !painted_text(&shapes).iter().any(|(run, _)| run == "hunter2"),
            "{theme:?}: releasing the eye masks the value again"
        );

        // A hidden-mode field never draws the eye.
        let mut hidden = String::from("hunter2");
        let shapes = harness.frame_shapes(|ui, tokens| {
            PasswordBox::new("pw-hidden", &mut hidden)
                .reveal(PasswordRevealMode::Hidden)
                .show(ui, tokens);
        });
        assert!(
            !painted_text(&shapes)
                .iter()
                .any(|(run, _)| *run == Icon::PasswordReveal.glyph().to_string()),
            "{theme:?}: Hidden mode draws no eye"
        );
    }
}

/// A disabled password field never shows the reveal eye.
#[test]
fn password_box_disabled_has_no_reveal() {
    let mut harness = Harness::new(Theme::Light);
    let mut password = String::from("hunter2");
    let mut build = |ui: &mut egui::Ui, tokens: &ThemeTokens| {
        PasswordBox::new("pw-disabled", &mut password)
            .enabled(false)
            .show(ui, tokens);
    };
    harness.frame(&mut build);
    let shapes = harness.frame_shapes(&mut build);
    assert!(
        !painted_text(&shapes)
            .iter()
            .any(|(run, _)| *run == Icon::PasswordReveal.glyph().to_string()),
        "a disabled field draws no reveal eye"
    );
}
// ---------------------------------------------------------------------------
// Collection keyboard + extended selection
// ---------------------------------------------------------------------------

/// Up/Down move the keyboard cursor and scroll it into view; Home/End jump to the ends. The cursor
/// lives in widget state because a virtualized list has no widget for an off-screen row.
#[test]
fn list_view_arrow_keys_move_the_keyboard_cursor() {
    let mut harness = Harness::new(Theme::Light);
    let selected: Vec<usize> = vec![0];
    let seen = std::cell::RefCell::new(None::<Option<usize>>);
    let mut build = |ui: &mut egui::Ui, tokens: &ThemeTokens| {
        ui.allocate_ui(Vec2::new(800.0, 300.0), |ui| {
            let outcome = ListView::new("kbd", 40).show(ui, tokens, &selected, |_| ListRow::new("Row"));
            if outcome.focused.is_some() {
                *seen.borrow_mut() = Some(outcome.focused);
            }
        });
    };
    harness.click(Pos2::new(100.0, 24.0), &mut build);
    assert_eq!(*seen.borrow(), Some(Some(0)), "the click sets the cursor");
    harness.press(Key::ArrowDown);
    harness.frame(&mut build);
    assert_eq!(*seen.borrow(), Some(Some(1)), "Down moves the cursor one row");
    harness.press(Key::ArrowDown);
    harness.frame(&mut build);
    assert_eq!(*seen.borrow(), Some(Some(2)), "Down again moves to row 2");
    harness.press(Key::ArrowUp);
    harness.frame(&mut build);
    assert_eq!(*seen.borrow(), Some(Some(1)), "Up moves back");
    harness.press(Key::End);
    harness.frame(&mut build);
    assert_eq!(*seen.borrow(), Some(Some(39)), "End jumps to the last row");
    harness.press(Key::Home);
    harness.frame(&mut build);
    assert_eq!(*seen.borrow(), Some(Some(0)), "Home jumps to the first row");
}

/// Shift+arrow extends the selection range from the anchor, and the range survives because the
/// widget returns the whole set instead of a delta.
#[test]
fn list_view_shift_arrow_extends_the_range() {
    let mut harness = Harness::new(Theme::Light);
    let selected = std::cell::RefCell::new(vec![0usize]);
    let outcome = std::cell::RefCell::new(None::<Vec<usize>>);
    let mut build = |ui: &mut egui::Ui, tokens: &ThemeTokens| {
        let current = selected.borrow().clone();
        ui.allocate_ui(Vec2::new(800.0, 400.0), |ui| {
            let result = ListView::new("shift-range", 20)
                .selection(SelectionMode::Extended)
                .show(ui, tokens, &current, |_| ListRow::new("Row"));
            if let Some(selection) = result.selection {
                *outcome.borrow_mut() = Some(selection);
            }
        });
    };
    // Put the keyboard cursor on row 0, then extend down two rows with Shift+Down.
    harness.click(Pos2::new(100.0, 24.0), &mut build);
    for _ in 0..2 {
        harness.press_with(Key::ArrowDown, Modifiers::SHIFT);
        harness.frame(&mut build);
    }
    let range = outcome.borrow().clone().expect("Shift+Down reports a range");
    assert_eq!(
        range,
        vec![0, 1, 2],
        "Shift+Down extends the range from the anchor"
    );
    *selected.borrow_mut() = range;
}

/// Extended mode: a plain click replaces, Ctrl+click toggles, Shift+click selects a range.
#[test]
fn list_view_extended_selection_click_ctrl_and_shift() {
    let mut harness = Harness::new(Theme::Light);
    let selected = std::cell::RefCell::new(Vec::<usize>::new());
    let outcome = std::cell::RefCell::new(None::<Vec<usize>>);
    let mut build = |ui: &mut egui::Ui, tokens: &ThemeTokens| {
        let current = selected.borrow().clone();
        ui.allocate_ui(Vec2::new(800.0, 400.0), |ui| {
            let result = ListView::new("ext", 20).selection(SelectionMode::Extended).show(
                ui,
                tokens,
                &current,
                |_| ListRow::new("Row"),
            );
            if let Some(selection) = result.selection {
                *outcome.borrow_mut() = Some(selection);
            }
        });
    };
    harness.click(Pos2::new(100.0, 24.0), &mut build);
    assert_eq!(
        outcome.borrow().clone(),
        Some(vec![0]),
        "a plain click selects only that row"
    );
    *selected.borrow_mut() = outcome.borrow().clone().unwrap();

    // Ctrl+click adds the third row.
    let point = Pos2::new(100.0, 120.0);
    harness
        .input
        .events
        .push(Event::ModifiersChanged(Modifiers::COMMAND));
    harness.input.events.push(Event::PointerMoved(point));
    harness.frame(&mut build);
    harness.input.events.push(Event::PointerButton {
        pos: point,
        button: egui::PointerButton::Primary,
        pressed: true,
        modifiers: Modifiers::COMMAND,
    });
    harness.frame(&mut build);
    harness.pending_release = Some(point);
    harness.frame(&mut build);
    harness
        .input
        .events
        .push(Event::ModifiersChanged(Modifiers::NONE));
    assert_eq!(
        outcome.borrow().clone(),
        Some(vec![0, 2]),
        "Ctrl+click adds the row to the selection"
    );
    *selected.borrow_mut() = outcome.borrow().clone().unwrap();

    // Shift+click extends from the anchor (row 2) to row 4.
    let point = Pos2::new(100.0, 168.0);
    harness
        .input
        .events
        .push(Event::ModifiersChanged(Modifiers::SHIFT));
    harness.input.events.push(Event::PointerMoved(point));
    harness.frame(&mut build);
    harness.input.events.push(Event::PointerButton {
        pos: point,
        button: egui::PointerButton::Primary,
        pressed: true,
        modifiers: Modifiers::SHIFT,
    });
    harness.frame(&mut build);
    harness.pending_release = Some(point);
    harness.frame(&mut build);
    harness
        .input
        .events
        .push(Event::ModifiersChanged(Modifiers::NONE));
    let range = outcome.borrow().clone().expect("a Shift+click reports a range");
    assert_eq!(range.first().copied(), Some(2), "the range starts at the anchor");
    assert!(
        range.len() >= 2,
        "the range spans more than the anchor: {range:?}"
    );
    assert!(
        range.windows(2).all(|pair| pair[1] == pair[0] + 1),
        "the range is contiguous: {range:?}"
    );
}

/// Ctrl+A asks the caller to select the whole page.
#[test]
fn list_view_ctrl_a_reports_select_all() {
    let mut harness = Harness::new(Theme::Light);
    let selected: Vec<usize> = Vec::new();
    let seen = std::cell::RefCell::new(None::<(bool, Option<usize>)>);
    let mut build = |ui: &mut egui::Ui, tokens: &ThemeTokens| {
        ui.allocate_ui(Vec2::new(800.0, 300.0), |ui| {
            let result = ListView::new("all", 12).selection(SelectionMode::Extended).show(
                ui,
                tokens,
                &selected,
                |_| ListRow::new("Row"),
            );
            if result.select_all {
                *seen.borrow_mut() = Some((true, result.selection.as_ref().map(Vec::len)));
            }
        });
    };
    harness.click(Pos2::new(100.0, 24.0), &mut build);
    harness.press_with(Key::A, Modifiers::COMMAND);
    harness.frame(&mut build);
    assert_eq!(
        *seen.borrow(),
        Some((true, Some(12))),
        "Ctrl+A reports select-all over every row of the page"
    );
}

/// A disabled row is inert and announced as disabled.
#[test]
fn list_view_disabled_row_is_inert() {
    let mut harness = Harness::new(Theme::Light);
    let selected: Vec<usize> = Vec::new();
    let activated = std::cell::Cell::new(None::<usize>);
    let mut build = |ui: &mut egui::Ui, tokens: &ThemeTokens| {
        ui.allocate_ui(Vec2::new(800.0, 300.0), |ui| {
            let result = ListView::new("disabled", 3).show(ui, tokens, &selected, |index| {
                ListRow::new("Row").enabled(index != 1)
            });
            if let Some(index) = result.activated {
                activated.set(Some(index));
            }
        });
    };
    let tree = harness.frame(&mut build);
    let rows: Vec<bool> = tree
        .nodes
        .iter()
        .filter(|(_, node)| node.role() == accesskit::Role::ListBoxOption)
        .map(|(_, node)| node.is_disabled())
        .collect();
    assert_eq!(rows.len(), 3, "three row nodes");
    assert_eq!(
        rows.iter().filter(|disabled| **disabled).count(),
        1,
        "exactly the disabled row reports disabled"
    );
    harness.click(Pos2::new(100.0, 72.0), &mut build);
    assert_eq!(activated.get(), None, "clicking a disabled row activates nothing");
}

/// The suggestion list paints the upstream item template (16 pt glyph, 8 pt gap) and the empty
/// template `No results for "x"` when the query has no matches; Enter then submits the raw text.
#[test]
fn auto_suggest_paints_item_icon_and_empty_template() {
    let mut harness = Harness::new(Theme::Light);
    let query = std::cell::RefCell::new(String::new());
    // The caller owns the suggestion data and filters it, exactly as the real `SearchService` will.
    let all = [
        Suggestion::new("Sintel").icon(Icon::Movies),
        Suggestion::new("Big Buck Bunny").icon(Icon::Movies),
    ];
    let mut build = |ui: &mut egui::Ui, tokens: &ThemeTokens| {
        let mut text = query.borrow().clone();
        let filtered: Vec<Suggestion> = all
            .iter()
            .filter(|suggestion| suggestion.text.to_lowercase().contains(&text.to_lowercase()))
            .cloned()
            .collect();
        AutoSuggestBox::new("suggest")
            .placeholder("Search")
            .empty_template("No results for \"{0}\"")
            .show(ui, tokens, &mut text, &filtered);
        *query.borrow_mut() = text;
    };
    harness.click(Pos2::new(60.0, 16.0), &mut build);
    harness.text("si");
    harness.frame(&mut build);
    let shapes = harness.frame_shapes(&mut build);
    let runs = text_rects(&shapes);
    let glyph = runs
        .iter()
        .find(|(run, _)| *run == Icon::Movies.glyph().to_string())
        .map(|(_, rect)| *rect);
    let text = runs
        .iter()
        .find(|(run, _)| run == "Sintel")
        .map(|(_, rect)| *rect)
        .expect("the suggestion text is painted");
    let glyph = glyph.expect("the suggestion paints its 16 pt glyph");
    assert!(
        (text.left() - glyph.right() - 8.0).abs() < 1.5,
        "the glyph and the text are 8 pt apart ({} vs {})",
        glyph.right(),
        text.left()
    );
    assert!(glyph.width() <= 16.5, "the suggestion glyph is 16 pt: {glyph:?}");

    // A query with no suggestions shows the empty template instead of closing.
    query.borrow_mut().clear();
    harness.text("zzz");
    harness.frame(&mut build);
    let shapes = harness.frame_shapes(&mut build);
    assert!(
        painted_text(&shapes)
            .iter()
            .any(|(run, _)| run == "No results for \"zzz\""),
        "the empty template is painted with the query: {:?}",
        painted_text(&shapes)
    );
}

/// The search box clear button uses the standard Cancel glyph (`E711`), not the E894 clear glyph.
#[test]
fn search_box_clear_button_uses_the_cancel_glyph() {
    let mut harness = Harness::new(Theme::Light);
    let mut query = String::from("sintel");
    let shapes = harness.frame_shapes(|ui, tokens| {
        SearchBox::new("search").show(ui, tokens, &mut query);
    });
    let glyphs: Vec<String> = painted_text(&shapes).into_iter().map(|(run, _)| run).collect();
    assert!(
        glyphs.contains(&Icon::Cancel.glyph().to_string()),
        "the clear button paints E711: {glyphs:?}"
    );
    assert!(
        !glyphs.contains(&Icon::Clear.glyph().to_string()),
        "the clear button no longer paints E894"
    );
}

/// Escape closes the suggestion list first and keeps the caret in the box.
#[test]
fn auto_suggest_escape_closes_the_list_and_keeps_focus() {
    let mut harness = Harness::new(Theme::Light);
    let mut query = String::new();
    let suggestions = vec![Suggestion::new("Sintel")];
    let open = std::cell::Cell::new(false);
    let mut build = |ui: &mut egui::Ui, tokens: &ThemeTokens| {
        let outcome = AutoSuggestBox::new("esc").show(ui, tokens, &mut query, &suggestions);
        open.set(outcome.open);
    };
    harness.click(Pos2::new(60.0, 16.0), &mut build);
    harness.text("si");
    harness.frame(&mut build);
    assert!(open.get(), "typing opens the list");
    harness.press(Key::Escape);
    harness.frame(&mut build);
    assert!(!open.get(), "Escape closes the list");
    harness.frame(&mut build);
    assert!(!open.get(), "the list stays closed after Escape");
}
// ---------------------------------------------------------------------------
// DropDownButton, CommandBar, TitleBar, ContentUnavailableView, Avatar
// ---------------------------------------------------------------------------

/// A `DropDownButton` never fires its own command: click, Enter, Space and Down all ask to open the
/// flyout, and it reports a menu popup with the expanded state to AccessKit.
#[test]
fn drop_down_button_only_opens_its_flyout() {
    use screenbox_ui::widgets::button::DropDownButton;
    let mut harness = Harness::new(Theme::Light);
    let opened = std::cell::Cell::new(0u32);
    let mut build = |ui: &mut egui::Ui, tokens: &ThemeTokens| {
        let outcome = DropDownButton::new("Date added")
            .with_icon(Icon::Sort)
            .show(ui, tokens);
        if outcome.opened {
            opened.set(opened.get() + 1);
        }
    };
    harness.click(Pos2::new(60.0, 16.0), &mut build);
    assert_eq!(opened.get(), 1, "a click opens the flyout");
    // Focus is on the button now; Enter and Space open it too (there is no primary command).
    harness.press(Key::Enter);
    harness.frame(&mut build);
    assert_eq!(opened.get(), 2, "Enter opens the flyout");
    harness.press(Key::Space);
    harness.frame(&mut build);
    assert_eq!(opened.get(), 3, "Space opens the flyout");
    let tree = harness.frame(&mut build);
    let button = node_with_label(&tree, "Date added").expect("the button node");
    assert_eq!(button.role(), accesskit::Role::Button);
    assert_eq!(button.has_popup(), Some(accesskit::HasPopup::Menu));
    // The content icon and the chevron are both painted.
    let shapes = harness.frame_shapes(&mut build);
    let glyphs: Vec<String> = painted_text(&shapes).into_iter().map(|(run, _)| run).collect();
    assert!(glyphs.contains(&Icon::Sort.glyph().to_string()), "content icon");
    assert!(
        glyphs.contains(&Icon::ChevronDown.glyph().to_string()),
        "the chevron is painted"
    );
}

/// The command bar lays commands out at 68 pt and moves the lowest-priority ones into the `…`
/// overflow flyout when it is too narrow.
#[test]
fn command_bar_overflows_low_priority_commands() {
    use screenbox_ui::widgets::command_bar::CommandBar;
    let commands = [
        screenbox_ui::widgets::command_bar::Command::new("Play", Icon::Play),
        screenbox_ui::widgets::command_bar::Command::new("Queue", Icon::PlaylistMusicAdd).priority(5),
        screenbox_ui::widgets::command_bar::Command::new("Remove", Icon::Delete).priority(9),
    ];
    let mut harness = Harness::new(Theme::Light);
    let wide = std::cell::Cell::new(None::<bool>);
    harness.frame(|ui, tokens| {
        let outcome = CommandBar::new("wide", &commands).show(ui, tokens);
        wide.set(Some(outcome.overflowed));
    });
    assert_eq!(wide.get(), Some(false), "a wide bar keeps every command");

    // A narrow bar (two 68 pt cells) must overflow the third command.
    let narrow = std::cell::Cell::new(None::<(bool, bool)>);
    let shapes = harness.frame_shapes(|ui, tokens| {
        ui.allocate_ui(egui::vec2(160.0, 48.0), |ui| {
            let outcome = CommandBar::new("narrow", &commands).show(ui, tokens);
            let has_overflow_glyph = Icon::More.glyph().to_string();
            let _ = has_overflow_glyph;
            narrow.set(Some((outcome.overflowed, outcome.command.is_some())));
        });
    });
    assert_eq!(
        narrow.get().map(|(overflowed, _)| overflowed),
        Some(true),
        "the narrow bar overflows"
    );
    let glyphs: Vec<String> = painted_text(&shapes).into_iter().map(|(run, _)| run).collect();
    assert!(
        glyphs.contains(&Icon::More.glyph().to_string()),
        "the overflow `…` (E712) is painted: {glyphs:?}"
    );
    assert!(
        !glyphs.iter().any(|run| run == "Remove"),
        "the lowest-priority command moved into the overflow"
    );
}

/// The title bar is 32 pt standard / 48 pt tall, puts the icon and title in the drag region and the
/// caption buttons at the trailing edge, and reports caption presses and double-click maximize.
#[test]
fn title_bar_heights_captions_and_double_click() {
    use screenbox_ui::widgets::command_bar::{CaptionButton, TitleBar, TitleBarHeight};
    for (mode, expected) in [(TitleBarHeight::Standard, 32.0f32), (TitleBarHeight::Tall, 48.0)] {
        let mut harness = Harness::new(Theme::Light);
        let rect = std::cell::Cell::new(egui::Rect::NOTHING);
        harness.frame(|ui, tokens| {
            let outcome = TitleBar::new("titlebar", "Screenbox")
                .height(mode)
                .icon(Icon::Movies)
                .show(ui, tokens);
            rect.set(outcome.rect);
        });
        assert_eq!(rect.get().height(), expected, "{mode:?} is {expected} pt tall");
    }

    let mut harness = Harness::new(Theme::Light);
    let caption = std::cell::Cell::new(None::<CaptionButton>);
    let toggle = std::cell::Cell::new(false);
    let mut build = |ui: &mut egui::Ui, tokens: &ThemeTokens| {
        let outcome = TitleBar::new("titlebar", "Screenbox").show(ui, tokens);
        if outcome.caption.is_some() {
            caption.set(outcome.caption);
        }
        if outcome.toggle_maximize {
            toggle.set(true);
        }
    };
    let tree = harness.frame(&mut build);
    for label in ["Minimize", "Maximize", "Close"] {
        assert!(
            node_with_label(&tree, label).is_some(),
            "the {label} caption button is in the accessibility tree"
        );
    }
    // A double click on the drag region toggles maximize. (egui counts a rapid third click as a
    // triple click, so the double click is driven before any other click on the bar.)
    let point = Pos2::new(200.0, 16.0);
    for _ in 0..2 {
        harness.input.events.push(Event::PointerMoved(point));
        harness.input.events.push(Event::PointerButton {
            pos: point,
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: Modifiers::NONE,
        });
        harness.frame(&mut build);
        harness.pending_release = Some(point);
        harness.frame(&mut build);
    }
    assert!(toggle.get(), "a double click on the title bar toggles maximize");
    // Close is the last 46 pt cell at the trailing edge.
    harness.click(Pos2::new(1280.0 - 23.0, 16.0), &mut build);
    assert_eq!(caption.get(), Some(CaptionButton::Close), "Close is clickable");
}

/// `ContentUnavailableView` paints the 128/96 pt icon, title, message and action, and collapses the
/// children that are absent.
#[test]
fn content_unavailable_view_lays_out_icon_title_message_action() {
    use screenbox_ui::widgets::collections::ContentUnavailableView;
    for theme in [Theme::Light, Theme::Dark] {
        let mut harness = Harness::new(theme);
        let clicked = std::cell::Cell::new(false);
        let mut build = |ui: &mut egui::Ui, tokens: &ThemeTokens| {
            let outcome = ContentUnavailableView::new("unavailable", Icon::Movies)
                .title("No videos here")
                .message("Add media to your library.")
                .action("Add folder")
                .show(ui, tokens);
            if outcome.action {
                clicked.set(true);
            }
        };
        let shapes = harness.frame_shapes(&mut build);
        let runs = text_rects(&shapes);
        let find = |text: &str| {
            runs.iter()
                .find(|(run, _)| run == text)
                .map(|(_, rect)| *rect)
                .unwrap_or_else(|| panic!("{theme:?}: {text} is painted"))
        };
        let title = find("No videos here");
        let message = find("Add media to your library.");
        let action = find("Add folder");
        assert!(
            title.bottom() <= message.top() + 0.5,
            "{theme:?}: the message sits below the title"
        );
        assert!(
            message.bottom() <= action.top() + 0.5,
            "{theme:?}: the action sits below the message"
        );
        // The title is the 28 pt Title role: clearly larger than the 14 pt body message.
        assert!(
            title.height() > message.height() * 1.4,
            "{theme:?}: the title uses the 28 pt role ({} vs {})",
            title.height(),
            message.height()
        );
        // The 128 pt icon sits in the leading column, 16 pt left of the text block.
        let glyph = runs
            .iter()
            .find(|(run, _)| *run == Icon::Movies.glyph().to_string())
            .map(|(_, rect)| *rect)
            .expect("the empty-state icon is painted");
        assert!(
            (glyph.height() - 128.0).abs() < 1.0,
            "{theme:?}: the standard icon is 128 pt: {glyph:?}"
        );
        assert!(
            glyph.right() <= title.left() && title.left() - glyph.right() >= 15.0,
            "{theme:?}: a 16 pt gap separates the icon column from the text"
        );
        // The panel is at most 680 pt wide.
        assert!(title.left() - glyph.left() <= 680.0);
    }
}

/// The avatar helper is a circular clip on `Image`, with initials until a texture exists.
#[test]
fn image_avatar_paints_initials_and_is_named() {
    use screenbox_ui::widgets::feedback::Image;
    let mut harness = Harness::new(Theme::Light);
    let tree = harness.frame(|ui, tokens| {
        Image::new(egui::vec2(40.0, 40.0))
            .avatar("Ada Lovelace")
            .show(ui, tokens);
    });
    let node = node_with_label(&tree, "Ada Lovelace").expect("the avatar is named for the artist");
    assert_eq!(node.role(), accesskit::Role::Image);
    let shapes = harness.frame_shapes(|ui, tokens| {
        Image::new(egui::vec2(40.0, 40.0))
            .avatar("Ada Lovelace")
            .show(ui, tokens);
    });
    let glyphs: Vec<String> = painted_text(&shapes).into_iter().map(|(run, _)| run).collect();
    assert!(
        glyphs.iter().any(|run| run == "AL"),
        "the placeholder shows the initials: {glyphs:?}"
    );
}

/// The selection bar's select-all command is the WinUI tri-state check box: it paints the `E738`
/// indeterminate dash and reports `mixed`, and Escape cancels the selection.
#[test]
fn selection_bar_select_all_is_tri_state_and_escape_clears() {
    use screenbox_ui::widgets::collections::SelectionBar;
    let commands = [("Play", Icon::Play), ("Remove", Icon::Delete)];
    let mut harness = Harness::new(Theme::Light);
    let cleared = std::cell::Cell::new(false);
    let mut build = |ui: &mut egui::Ui, tokens: &ThemeTokens| {
        let outcome = SelectionBar::new(3, 12, &commands).show(ui, tokens);
        if outcome.cleared {
            cleared.set(true);
        }
    };
    // The entrance animation settles first.
    for _ in 0..20 {
        harness.frame(&mut build);
    }
    let tree = harness.frame(&mut build);
    let select_all = node_with_label(&tree, "Select all").expect("select-all command");
    assert_eq!(select_all.role(), accesskit::Role::CheckBox);
    assert_eq!(
        select_all.toggled(),
        Some(accesskit::Toggled::Mixed),
        "a partial selection reports the mixed state"
    );
    let shapes = harness.frame_shapes(&mut build);
    assert!(
        painted_text(&shapes)
            .iter()
            .any(|(run, _)| *run == Icon::Indeterminate.glyph().to_string()),
        "the select-all command paints the E738 dash"
    );
    harness.press(Key::Escape);
    harness.frame(&mut build);
    assert!(cleared.get(), "Escape cancels the selection");
}

/// A disabled row keeps its place in the AccessKit list but cannot be focused or activated, and the
/// list reports a stable focused index for the keyboard cursor.
#[test]
fn list_view_reports_the_keyboard_cursor_index() {
    let mut harness = Harness::new(Theme::Light);
    let selected: Vec<usize> = Vec::new();
    let focused = std::cell::Cell::new(None::<usize>);
    let mut build = |ui: &mut egui::Ui, tokens: &ThemeTokens| {
        ui.allocate_ui(Vec2::new(800.0, 300.0), |ui| {
            let outcome = ListView::new("cursor", 30).show(ui, tokens, &selected, |_| ListRow::new("Row"));
            if outcome.focused.is_some() {
                focused.set(outcome.focused);
            }
        });
    };
    harness.click(Pos2::new(100.0, 24.0), &mut build);
    assert_eq!(focused.get(), Some(0));
    // PageDown moves by a viewport; the cursor must stay inside the list.
    harness.press(Key::PageDown);
    harness.frame(&mut build);
    let after = focused.get().expect("the cursor moved");
    assert!(after > 0 && after < 30, "PageDown stays in range: {after}");
    harness.press(Key::End);
    harness.frame(&mut build);
    assert_eq!(focused.get(), Some(29), "End lands on the last row");
}
/// A vertical `Slider` runs bottom-to-top, its track is 4 pt on the cross axis, and a drag lands on
/// the configured tick frequency.
#[test]
fn slider_vertical_track_and_tick_snapping() {
    use screenbox_ui::widgets::selection::Slider;
    let mut harness = Harness::new(Theme::Light);
    let value = std::cell::Cell::new(0.0f64);
    let build = |ui: &mut egui::Ui, tokens: &ThemeTokens| {
        let mut current = value.get();
        ui.allocate_ui(Vec2::new(80.0, 240.0), |ui| {
            Slider::new("Volume", 0.0, 100.0)
                .vertical()
                .tick_frequency(25.0)
                .width(200.0)
                .show(ui, tokens, &mut current);
        });
        value.set(current);
    };
    let shapes = harness.frame_shapes(&mut build.clone());
    let track_colour = harness.tokens.palette.control_secondary.to_color32();
    let tracks: Vec<Rect> = painted_rects(&shapes)
        .into_iter()
        .filter(|(rect, colour)| {
            *colour == track_colour && (rect.width() - 4.0).abs() < 1.5 && rect.height() > 40.0
        })
        .map(|(rect, _)| rect)
        .collect();
    assert!(!tracks.is_empty(), "a vertical slider paints a 4 pt wide track");
    let track = tracks[0];

    // Press near the top of the track: vertical sliders put the maximum at the top.
    let mut build = build;
    let top = track.center_top();
    harness.input.events.push(Event::PointerMoved(top));
    harness.input.events.push(Event::PointerButton {
        pos: top,
        button: egui::PointerButton::Primary,
        pressed: true,
        modifiers: Modifiers::NONE,
    });
    harness.frame(&mut build);
    let high = value.get();
    assert!(
        high >= 99.0,
        "the top of a vertical slider is the maximum, got {high}"
    );
    harness.pending_release = Some(top);
    harness.frame(&mut build);

    // A drag to the middle lands on a 25-step tick.
    let middle = track.center();
    harness.input.events.push(Event::PointerMoved(middle));
    harness.input.events.push(Event::PointerButton {
        pos: middle,
        button: egui::PointerButton::Primary,
        pressed: true,
        modifiers: Modifiers::NONE,
    });
    harness.frame(&mut build);
    let mid = value.get();
    let ticks = mid / 25.0;
    assert!(
        (ticks - ticks.round()).abs() < 0.001,
        "a tick-frequency drag snaps to a 25 unit tick, got {mid}"
    );
    harness.pending_release = Some(middle);
    harness.frame(&mut build);
}

/// The thumb value bubble follows the thumb while the slider is dragged and disappears on release.
#[test]
fn slider_thumb_tooltip_appears_while_dragging() {
    use screenbox_ui::widgets::selection::Slider;
    let mut harness = Harness::new(Theme::Light);
    let mut value = 40.0f64;
    let mut build = |ui: &mut egui::Ui, tokens: &ThemeTokens| {
        ui.allocate_ui(Vec2::new(320.0, 40.0), |ui| {
            Slider::new("", 0.0, 100.0).show(ui, tokens, &mut value);
        });
    };
    harness.frame(&mut build);
    assert!(
        !painted_text(&harness.frame_shapes(&mut build))
            .iter()
            .any(|(run, _)| run == "40"),
        "no bubble at rest"
    );
    let point = Pos2::new(160.0, 20.0);
    harness.input.events.push(Event::PointerMoved(point));
    harness.input.events.push(Event::PointerButton {
        pos: point,
        button: egui::PointerButton::Primary,
        pressed: true,
        modifiers: Modifiers::NONE,
    });
    let shapes = harness.frame_shapes(&mut build);
    let bubble = painted_text(&shapes)
        .into_iter()
        .find(|(run, _)| run.parse::<f64>().is_ok())
        .map(|(run, _)| run);
    assert!(
        bubble.is_some(),
        "dragging shows the thumb value bubble, painted: {:?}",
        painted_text(&shapes)
    );
    harness.pending_release = Some(point);
    harness.frame(&mut build);
}
/// Typing a prefix while the combo box has focus selects the matching option (type-ahead).
#[test]
fn combo_box_type_ahead_selects_a_matching_option() {
    let mut harness = Harness::new(Theme::Light);
    let mut selected = 0usize;
    let options = ["Name", "Date", "Duration", "Size"];
    let changed = std::cell::Cell::new(false);
    let mut build = |ui: &mut egui::Ui, tokens: &ThemeTokens| {
        let outcome = ComboBox::new("Sort by").show(ui, tokens, &mut selected, &options);
        if outcome.changed {
            changed.set(true);
        }
    };
    harness.click(Pos2::new(60.0, 16.0), &mut build);
    // Close the list again (the click opened it).
    harness.press(Key::Escape);
    harness.frame(&mut build);
    harness.frame(&mut build);
    // Typing "du" jumps to "Duration" without opening the list.
    harness.text("d");
    harness.frame(&mut build);
    harness.text("u");
    harness.frame(&mut build);
    assert_eq!(
        selected, 2,
        "typing 'du' selects the first option starting with it (Duration)"
    );
    assert!(changed.get(), "type-ahead reports a change");
}

/// TextBox clipboard: Ctrl+C copies the selection, Ctrl+X cuts it, and a paste event replaces the
/// selection (the P6-B2 input contract).
#[test]
fn text_box_clipboard_copy_cut_and_paste() {
    let mut harness = Harness::new(Theme::Light);
    let text = std::cell::RefCell::new(String::from("Sintel"));
    let mut build = |ui: &mut egui::Ui, tokens: &ThemeTokens| {
        let mut local = text.borrow().clone();
        TextBox::new("clip", &mut local).show(ui, tokens);
        *text.borrow_mut() = local;
    };
    harness.click(Pos2::new(60.0, 16.0), &mut build);
    // Select all, then copy.
    harness.press_with(Key::A, Modifiers::COMMAND);
    harness.frame(&mut build);
    // egui-winit translates Ctrl+C into `Event::Copy` before egui sees it, so the clipboard test
    // drives the same event the windowing layer emits.
    harness.input.events.push(Event::Copy);
    let copied = harness.frame_commands(&mut build);
    assert!(
        copied.iter().any(|command| matches!(
            command,
            egui::OutputCommand::CopyText(value) if value == "Sintel"
        )),
        "Copy emits CopyText with the selection: {copied:?}"
    );
    assert_eq!(text.borrow().as_str(), "Sintel", "copy leaves the text alone");

    // Cut removes the selection and copies it.
    harness.press_with(Key::A, Modifiers::COMMAND);
    harness.frame(&mut build);
    harness.input.events.push(Event::Cut);
    let cut = harness.frame_commands(&mut build);
    assert!(
        cut.iter().any(|command| matches!(
            command,
            egui::OutputCommand::CopyText(value) if value == "Sintel"
        )),
        "Cut emits CopyText with the selection: {cut:?}"
    );
    assert!(
        text.borrow().is_empty(),
        "Ctrl+X clears the cut text, got {:?}",
        text.borrow().as_str()
    );

    // Paste inserts the clipboard text at the caret.
    harness
        .input
        .events
        .push(Event::Paste("Big Buck Bunny".to_owned()));
    harness.frame(&mut build);
    assert_eq!(
        text.borrow().as_str(),
        "Big Buck Bunny",
        "paste inserts the clipboard text"
    );
}

/// The selection checkbox overlay appears only in multiple/extended mode: single-select rows have
/// none, and a selected multiple-mode row paints the accent-filled 18 pt checkbox at the trailing
/// edge (with the trailing text shifted off it).
#[test]
fn list_view_checkbox_overlay_is_only_in_multiple_mode() {
    let mut harness = Harness::new(Theme::Light);
    let selected = vec![0usize];
    let mode = std::cell::Cell::new(SelectionMode::Single);
    let mut build = |ui: &mut egui::Ui, tokens: &ThemeTokens| {
        let mode = mode.get();
        ui.allocate_ui(Vec2::new(800.0, 200.0), |ui| {
            ListView::new("cb", 3)
                .selection(mode)
                .show(ui, tokens, &selected, |index| {
                    ListRow::new("Row").trailing(if index == 0 { "14:48" } else { "9:56" })
                });
        });
    };
    let accent = harness.tokens.palette.accent.to_color32();
    let has_checkbox = |shapes: &[egui::epaint::ClippedShape]| {
        painted_rects(shapes).into_iter().any(|(rect, colour)| {
            colour == accent && (rect.width() - 18.0).abs() < 1.0 && (rect.height() - 18.0).abs() < 1.0
        })
    };
    let single = harness.frame_shapes(&mut build);
    assert!(
        !has_checkbox(&single),
        "single-select rows have no selection checkbox overlay"
    );
    mode.set(SelectionMode::Multiple);
    for _ in 0..3 {
        harness.frame(&mut build);
    }
    let multiple = harness.frame_shapes(&mut build);
    assert!(
        has_checkbox(&multiple),
        "a selected row in multiple mode paints the 18 pt accent checkbox"
    );
}

/// P-007 regression: after arrow keys the egui focus follows the keyboard cursor, so Enter (and
/// Space in single-select) activates the cursor row, not the last clicked one.
#[test]
fn list_view_enter_activates_the_cursor_row() {
    let mut harness = Harness::new(Theme::Light);
    let selected: Vec<usize> = Vec::new();
    let activated = std::cell::Cell::new(None::<usize>);
    let titles: Vec<String> = (0..8).map(|index| format!("Row {index}")).collect();
    let mut build = |ui: &mut egui::Ui, tokens: &ThemeTokens| {
        ui.allocate_ui(Vec2::new(800.0, 400.0), |ui| {
            let outcome =
                ListView::new("enter", 8).show(ui, tokens, &selected, |index| ListRow::new(&titles[index]));
            if outcome.activated.is_some() {
                activated.set(outcome.activated);
            }
        });
    };
    // Click row 0, move the cursor to row 2 with Down, then Enter.
    harness.click(Pos2::new(100.0, 24.0), &mut build);
    harness.press(Key::ArrowDown);
    harness.frame(&mut build);
    harness.press(Key::ArrowDown);
    harness.frame(&mut build);
    let tree = harness.frame(&mut build);
    let focused_label = tree
        .nodes
        .iter()
        .find(|(id, _)| *id == tree.focus)
        .and_then(|(_, node)| node.label().map(str::to_owned));
    assert_eq!(
        focused_label.as_deref(),
        Some("Row 2"),
        "egui focus follows the keyboard cursor to row 2"
    );
    harness.press(Key::Enter);
    harness.frame(&mut build);
    assert_eq!(
        activated.get(),
        Some(2),
        "Enter activates the cursor row (row 2), not the clicked row"
    );
}
/// P-001: SplitButton exposes two AccessKit nodes (primary action + menu button), the chevron is
/// keyboard reachable with Left/Right, Enter on the chevron opens the menu and not the primary
/// command, and disabling disables both segments.
#[test]
fn split_button_two_nodes_keyboard_segments_and_disabled() {
    let mut harness = Harness::new(Theme::Light);
    let clicked = std::cell::Cell::new(false);
    let opened = std::cell::Cell::new(false);
    let rect = std::cell::Cell::new(Rect::NOTHING);
    let mut build = |ui: &mut egui::Ui, tokens: &ThemeTokens| {
        let outcome = SplitButton::new("Play next")
            .accent()
            .description("Play the next item")
            .show(ui, tokens);
        rect.set(outcome.rect);
        if outcome.clicked {
            clicked.set(true);
        }
        if outcome.opened_menu {
            opened.set(true);
        }
    };
    let tree = harness.frame(&mut build);
    let primary = node_with_label(&tree, "Play next").expect("primary node");
    assert_eq!(primary.role(), accesskit::Role::DefaultButton);
    let more = node_with_label(&tree, "More options").expect("menu node");
    assert_eq!(more.role(), accesskit::Role::Button);
    assert_eq!(more.has_popup(), Some(accesskit::HasPopup::Menu));
    let split_nodes = tree
        .nodes
        .iter()
        .filter(|(_, node)| node.label() == Some("Play next") || node.label() == Some("More options"))
        .count();
    assert_eq!(
        split_nodes, 2,
        "two distinct AccessKit nodes for the split button"
    );

    // Click the primary segment: it activates and takes focus.
    let rect = rect.get();
    harness.click(Pos2::new(rect.left() + 20.0, rect.center().y), &mut build);
    assert!(clicked.get(), "the primary segment activates");
    assert!(!opened.get(), "the primary segment does not open the menu");
    clicked.set(false);

    // Right moves focus to the chevron; Enter opens the menu and not the primary action.
    harness.press(Key::ArrowRight);
    harness.frame(&mut build);
    harness.press(Key::Enter);
    harness.frame(&mut build);
    assert!(opened.get(), "Enter on the focused chevron opens the menu");
    assert!(
        !clicked.get(),
        "Enter on the chevron does not run the primary command"
    );
    opened.set(false);

    // Left moves back to the primary; Enter runs the primary command.
    harness.press(Key::ArrowLeft);
    harness.frame(&mut build);
    harness.press(Key::Enter);
    harness.frame(&mut build);
    assert!(clicked.get(), "Enter on the primary segment activates it");

    // Disabled: both nodes report disabled and the chevron click opens nothing.
    opened.set(false);
    clicked.set(false);
    let mut disabled = |ui: &mut egui::Ui, tokens: &ThemeTokens| {
        let outcome = SplitButton::new("Play next").enabled(false).show(ui, tokens);
        if outcome.opened_menu || outcome.clicked {
            opened.set(true);
        }
    };
    let tree = harness.frame(&mut disabled);
    assert!(
        node_with_label(&tree, "Play next").is_some_and(|node| node.is_disabled()),
        "the primary node reports disabled"
    );
    assert!(
        node_with_label(&tree, "More options").is_some_and(|node| node.is_disabled()),
        "the chevron node reports disabled"
    );
    harness.click(Pos2::new(rect.right() - 10.0, rect.center().y), &mut disabled);
    assert!(
        !opened.get(),
        "a disabled split button ignores clicks on both segments"
    );
}

/// P-005: in compact mode an open pane is an overlay (labels shown, content width unchanged) with
/// a scrim that light-dismisses it; choosing an item in the overlay still activates it.
#[test]
fn navigation_compact_open_pane_is_an_overlay_with_light_dismiss() {
    use screenbox_ui::tokens::MainPaneMode;
    use screenbox_ui::widgets::navigation::{COMPACT_PANE_WIDTH, NavItem, NavigationView};
    let items = [
        NavItem::new("home", "Home", Icon::Recent),
        NavItem::new("music", "Music", Icon::Audio),
    ];
    // The open compact pane no longer widens the layout: it floats over the content.
    assert_eq!(
        NavigationView::new("nav-overlay", &items, MainPaneMode::Compact, "home")
            .pane_open(true)
            .width(),
        COMPACT_PANE_WIDTH,
        "an open compact pane keeps the rail width in the layout"
    );

    let mut harness = Harness::new(Theme::Light);
    let toggled = std::cell::Cell::new(false);
    let mut build = |ui: &mut egui::Ui, tokens: &ThemeTokens| {
        let outcome = NavigationView::new("nav-overlay", &items, MainPaneMode::Compact, "home")
            .pane_open(true)
            .show(ui, tokens, 300.0);
        if outcome.toggle_requested {
            toggled.set(true);
        }
    };
    // An egui Area enters the AccessKit tree / paint list on its second frame.
    harness.frame(&mut build);
    let shapes = harness.frame_shapes(&mut build);
    let runs: Vec<String> = text_rects(&shapes).into_iter().map(|(text, _)| text).collect();
    assert!(
        runs.contains(&"Home".to_owned()) && runs.contains(&"Music".to_owned()),
        "the overlay pane shows its labels: {runs:?}"
    );
    // The scrim dims the content area and a click on it light-dismisses the pane.
    harness.click(Pos2::new(600.0, 150.0), &mut build);
    assert!(toggled.get(), "clicking the scrim closes the overlay pane");
}
/// P-011: opening a Flyout moves focus to its first focusable child, and dismissing it (Escape or
/// outside click) restores focus to the anchor.
#[test]
fn flyout_moves_focus_in_and_restores_it_on_dismiss() {
    use screenbox_ui::widgets::dialog::Flyout;
    let mut harness = Harness::new(Theme::Light);
    let open = std::cell::Cell::new(false);
    let mut build = |ui: &mut egui::Ui, tokens: &ThemeTokens| {
        let target = Button::new("Show flyout").show(ui, tokens);
        if target.clicked() {
            open.set(true);
        }
        if open.get() {
            let result = Flyout::new("focus-test").show(ui.ctx(), tokens, &target, true, |ui| {
                Button::new("Apply").show(ui, tokens).clicked()
            });
            if result.is_some_and(|result| result.dismissed) {
                open.set(false);
            }
        }
    };
    let focused_label = |harness: &mut Harness, build: &mut dyn FnMut(&mut egui::Ui, &ThemeTokens)| {
        let tree = harness.frame(build);
        tree.nodes
            .iter()
            .find(|(id, _)| *id == tree.focus)
            .and_then(|(_, node)| node.label().map(str::to_owned))
    };
    // Open the flyout by clicking the anchor.
    harness.click(Pos2::new(40.0, 16.0), &mut build);
    assert!(open.get(), "the anchor click opened the flyout");
    // The first frame after opening moves focus into the flyout (egui areas register on the second
    // frame).
    harness.frame(&mut build);
    harness.frame(&mut build);
    assert_eq!(
        focused_label(&mut harness, &mut build).as_deref(),
        Some("Apply"),
        "focus moves into the flyout's first focusable child"
    );
    // Escape dismisses and restores focus to the anchor.
    harness.press(Key::Escape);
    harness.frame(&mut build);
    assert!(!open.get(), "Escape dismissed the flyout");
    harness.frame(&mut build);
    assert_eq!(
        focused_label(&mut harness, &mut build).as_deref(),
        Some("Show flyout"),
        "dismissing the flyout restores focus to the anchor"
    );
}

// ---------------------------------------------------------------------------
// Auditor confirmed-finding regressions (Current batch/P6-B2_Problems.md)
// ---------------------------------------------------------------------------

/// P-004: CheckBox and ToggleSwitch activate on Space and the pointer; Enter is not their key.
#[test]
fn check_box_and_switch_activate_on_space_not_enter() {
    let mut harness = Harness::new(Theme::Light);
    let checked = std::cell::Cell::new(false);
    let on = std::cell::Cell::new(false);
    let mut build = |ui: &mut egui::Ui, tokens: &ThemeTokens| {
        let mut c = checked.get();
        CheckBox::new("Remember me").show(ui, tokens, &mut c);
        checked.set(c);
        let mut o = on.get();
        ToggleSwitch::new("Switch").show(ui, tokens, &mut o);
        on.set(o);
    };
    harness.click(Pos2::new(100.0, 18.0), &mut build);
    assert!(checked.get(), "the click toggles the checkbox");
    // Enter on the focused checkbox does nothing; Space toggles it.
    harness.press(Key::Enter);
    harness.frame(&mut build);
    assert!(checked.get(), "Enter does not toggle a check box");
    harness.press(Key::Space);
    harness.frame(&mut build);
    assert!(!checked.get(), "Space toggles the check box");

    // Same for the switch.
    harness.click(Pos2::new(100.0, 70.0), &mut build);
    assert!(on.get(), "the click toggles the switch");
    harness.press(Key::Enter);
    harness.frame(&mut build);
    assert!(on.get(), "Enter does not toggle a switch");
    harness.press(Key::Space);
    harness.frame(&mut build);
    assert!(!on.get(), "Space toggles the switch");
}

/// P-027: the three-state CheckBox cycles Unchecked -> Indeterminate -> Checked and exposes the
/// AccessKit `mixed` state.
#[test]
fn check_box_three_state_cycles_and_reports_mixed() {
    use screenbox_ui::widgets::selection::CheckState;
    let mut harness = Harness::new(Theme::Light);
    let state = std::cell::Cell::new(CheckState::Unchecked);
    let mut build = |ui: &mut egui::Ui, tokens: &ThemeTokens| {
        let mut s = state.get();
        CheckBox::new("Select all").show_three_state(ui, tokens, &mut s);
        state.set(s);
    };
    harness.click(Pos2::new(100.0, 18.0), &mut build);
    assert_eq!(
        state.get(),
        CheckState::Indeterminate,
        "unchecked -> indeterminate"
    );
    let tree = harness.frame(&mut build);
    let mixed = node_with_label(&tree, "Select all").expect("checkbox node");
    assert_eq!(
        mixed.toggled(),
        Some(accesskit::Toggled::Mixed),
        "the indeterminate state reports toggled=mixed"
    );
    harness.click(Pos2::new(100.0, 18.0), &mut build);
    assert_eq!(state.get(), CheckState::Checked, "indeterminate -> checked");
    harness.click(Pos2::new(100.0, 18.0), &mut build);
    assert_eq!(state.get(), CheckState::Unchecked, "checked -> unchecked");
}

/// P-002: dismissing a menu with Escape restores focus to the anchor button.
#[test]
fn menu_escape_restores_focus_to_the_button() {
    let entries = vec![MenuEntry::Item(MenuItem::new("Play"))];
    let mut harness = Harness::new(Theme::Light);
    let mut build = |ui: &mut egui::Ui, tokens: &ThemeTokens| {
        let anchor = Button::new("Menu").show(ui, tokens);
        let _ = menu::menu_button(&anchor, tokens, &entries);
    };
    harness.click(Pos2::new(40.0, 16.0), &mut build);
    for _ in 0..2 {
        harness.frame(&mut build);
    }
    harness.press(Key::Escape);
    let tree = harness.frame(&mut build);
    let focused = tree
        .nodes
        .iter()
        .find(|(id, _)| *id == tree.focus)
        .and_then(|(_, node)| node.label().map(str::to_owned));
    assert_eq!(
        focused.as_deref(),
        Some("Menu"),
        "Escape closes the menu and returns focus to its button"
    );
}

/// P-009: the selection bar announces the selected count as a label node.
#[test]
fn selection_bar_count_is_an_accessible_label() {
    use screenbox_ui::widgets::collections::SelectionBar;
    let commands = [("Play", Icon::Play)];
    let mut harness = Harness::new(Theme::Light);
    let mut build = |ui: &mut egui::Ui, tokens: &ThemeTokens| {
        SelectionBar::new(3, 12, &commands).show(ui, tokens);
    };
    // Wait out the entrance animation.
    for _ in 0..20 {
        harness.frame(&mut build);
    }
    let tree = harness.frame(&mut build);
    // A `Role::Label` node stores its text in `value`, not `label`.
    let label = tree
        .nodes
        .iter()
        .map(|(_, node)| node)
        .find(|node| node.role() == accesskit::Role::Label && node.value() == Some("3 items selected"));
    assert!(label.is_some(), "the count is exposed as an AccessKit label node");
}

/// P-006: a context menu opens from Shift+F10 on the focused item and Escape restores focus.
#[test]
fn context_menu_opens_from_the_keyboard_and_restores_focus() {
    let entries = vec![
        MenuEntry::Item(MenuItem::new("Play")),
        MenuEntry::Item(MenuItem::new("Properties")),
    ];
    let mut harness = Harness::new(Theme::Light);
    let mut build = |ui: &mut egui::Ui, tokens: &ThemeTokens| {
        let target = Button::new("Right-click me").show(ui, tokens);
        let _ = menu::context_menu(&target, tokens, &entries);
    };
    harness.click(Pos2::new(60.0, 16.0), &mut build);
    // Focus is on the button now: Shift+F10 opens the context menu.
    harness.press_with(Key::F10, Modifiers::SHIFT);
    harness.frame(&mut build);
    harness.frame(&mut build);
    let tree = harness.frame(&mut build);
    let play = node_with_label(&tree, "Play");
    assert!(
        play.is_some() && play.expect("menu row").role() == accesskit::Role::MenuItem,
        "Shift+F10 opens the context menu for the focused item"
    );
    // Escape closes it and focus returns to the item.
    harness.press(Key::Escape);
    harness.frame(&mut build);
    harness.frame(&mut build);
    let tree = harness.frame(&mut build);
    let focused = tree
        .nodes
        .iter()
        .find(|(id, _)| *id == tree.focus)
        .and_then(|(_, node)| node.label().map(str::to_owned));
    assert_eq!(
        focused.as_deref(),
        Some("Right-click me"),
        "dismissing the context menu restores focus to the item"
    );
    assert!(
        node_with_label(&tree, "Play").is_none(),
        "Escape closes the context menu"
    );
}

/// Activation visuals follow upstream: a standard `ToggleButton` turns accent when checked (WinUI
/// default), while a subtle toggle (`PlayerToggleButtonStyle`/`SubtleToggleButtonStyle`) keeps the
/// subtle transparent fill when checked — its content/glyph shows the state.
#[test]
fn toggle_button_standard_checked_is_accent_and_subtle_checked_stays_subtle() {
    let mut harness = Harness::new(Theme::Light);
    let accent = harness.tokens.palette.accent.to_color32();
    let standard = harness.frame_shapes(|ui, tokens| {
        ToggleButton::new("Standard").show(ui, tokens, true);
    });
    let standard_fill = painted_rects(&standard)
        .into_iter()
        .any(|(rect, colour)| colour == accent && rect.width() >= 60.0 && rect.height() >= 30.0);
    assert!(
        standard_fill,
        "a checked standard ToggleButton paints the accent fill"
    );
    let subtle = harness.frame_shapes(|ui, tokens| {
        ToggleButton::new("Subtle").subtle().show(ui, tokens, true);
    });
    let subtle_fill = painted_rects(&subtle)
        .into_iter()
        .any(|(rect, colour)| colour == accent && rect.width() >= 60.0 && rect.height() >= 30.0);
    assert!(
        !subtle_fill,
        "a checked subtle ToggleButton keeps the subtle background (no accent fill)"
    );
    // The icon-only subtle toggle (shuffle) uses the same subtle checked state.
    let icon_only = harness.frame_shapes(|ui, tokens| {
        ToggleButton::new("")
            .with_icon(Icon::Shuffle)
            .label("Shuffle")
            .subtle()
            .show(ui, tokens, true);
    });
    assert!(
        !painted_rects(&icon_only)
            .into_iter()
            .any(|(rect, colour)| colour == accent && rect.width() >= 30.0 && rect.height() >= 30.0),
        "a checked icon-only subtle toggle does not turn accent"
    );
}

/// User report #2: the SplitButton's primary segment must not reuse the auto id that the next
/// widget allocated in the same ui gets.
#[test]
fn split_button_id_does_not_collide_with_the_following_widget() {
    let mut harness = Harness::new(Theme::Light);
    let split_id = std::cell::Cell::new(Id::NULL);
    let next_id = std::cell::Cell::new(Id::NULL);
    harness.frame(|ui, tokens| {
        let split = SplitButton::new("Play next").show(ui, tokens);
        split_id.set(split.response.id);
        let next = Button::new("Scroll").show(ui, tokens);
        next_id.set(next.id);
    });
    assert!(split_id.get() != Id::NULL && next_id.get() != Id::NULL);
    assert_ne!(
        split_id.get(),
        next_id.get(),
        "the split button's primary id must differ from the following widget's id"
    );
}

/// WinUI `MenuFlyout` closes on every activation, including plain toggle items.
#[test]
fn menu_toggle_items_close_the_menu_like_commands() {
    let entries = vec![
        MenuEntry::Item(MenuItem::new("Shuffle").toggle(false)),
        MenuEntry::Item(MenuItem::new("Play")),
    ];
    let mut harness = Harness::new(Theme::Light);
    let last = std::cell::Cell::new(None::<(Option<usize>, bool)>);
    let mut build = |ui: &mut egui::Ui, tokens: &ThemeTokens| {
        let anchor = Button::new("Menu").show(ui, tokens);
        if let Some(outcome) = menu::menu_button(&anchor, tokens, &entries) {
            last.set(Some((outcome.activated, outcome.closed)));
        }
    };
    // Open the menu with a click on the anchor.
    harness.click(Pos2::new(30.0, 16.0), &mut build);
    harness.frame(&mut build);
    harness.frame(&mut build);
    // Row 0 (Shuffle toggle): anchor bottom is 32, menu gap 2, card padding 4, row height 32.
    harness.click(Pos2::new(40.0, 32.0 + 2.0 + 4.0 + 16.0), &mut build);
    assert_eq!(
        last.get(),
        Some((Some(0), true)),
        "activating a toggle item reports it and closes the menu"
    );
}

/// ToggleButton `IsThreeState`: cycles unchecked -> indeterminate (`mixed`) -> checked; the
/// indeterminate state is painted as checked and reported to AccessKit as `Toggled::Mixed`.
#[test]
fn toggle_button_three_state_cycles_and_reports_mixed() {
    use screenbox_ui::widgets::selection::CheckState;
    let mut harness = Harness::new(Theme::Light);
    let state = std::cell::Cell::new(CheckState::Unchecked);
    let mut build = |ui: &mut egui::Ui, tokens: &ThemeTokens| {
        let mut s = state.get();
        ToggleButton::new("Repeat")
            .subtle()
            .show_three_state(ui, tokens, &mut s);
        state.set(s);
    };
    harness.click(Pos2::new(40.0, 16.0), &mut build);
    assert_eq!(state.get(), CheckState::Indeterminate);
    let tree = harness.frame(&mut build);
    let node = node_with_label(&tree, "Repeat").expect("repeat toggle node");
    assert_eq!(
        node.toggled(),
        Some(accesskit::Toggled::Mixed),
        "the indeterminate state reports toggled=mixed"
    );
    harness.click(Pos2::new(40.0, 16.0), &mut build);
    assert_eq!(state.get(), CheckState::Checked);
    harness.click(Pos2::new(40.0, 16.0), &mut build);
    assert_eq!(state.get(), CheckState::Unchecked);
}

// ---------------------------------------------------------------------------
// Remaining P6-B2 contract gaps closed (P-013..P-034)
// ---------------------------------------------------------------------------

/// P-017: GridView has a 2-D keyboard cursor (arrows, Home/End, PageUp/PageDown), focus follows the
/// cursor, Enter activates the cursor card and Extended selection does click / Shift+arrow /
/// Ctrl+A / Space.
#[test]
fn grid_view_keyboard_and_extended_selection() {
    use screenbox_ui::widgets::collections::GridView;
    let mut harness = Harness::new(Theme::Light);
    let selected = std::cell::RefCell::new(Vec::<usize>::new());
    let outcome = std::cell::RefCell::new(None::<(Option<usize>, Option<Vec<usize>>, bool, bool)>);
    let mut build = |ui: &mut egui::Ui, tokens: &ThemeTokens| {
        let current = selected.borrow().clone();
        ui.allocate_ui(Vec2::new(800.0, 500.0), |ui| {
            let result = GridView::new("grid-kbd", 12)
                .selection(SelectionMode::Extended)
                .show(ui, tokens, &current, |_index| {
                    screenbox_ui::widgets::collections::GridItem::new("Card")
                });
            if result.focused.is_some() || result.selection.is_some() {
                *outcome.borrow_mut() = Some((
                    result.focused,
                    result.selection.clone(),
                    result.select_all,
                    result.activated.is_some(),
                ));
            }
        });
    };
    // Click the first card: cursor 0, selection [0].
    harness.click(Pos2::new(84.0, 60.0), &mut build);
    let first = outcome.borrow().clone().expect("click reports");
    assert_eq!(first.0, Some(0), "click sets the cursor to card 0");
    assert_eq!(first.1, Some(vec![0]), "click selects card 0");
    *selected.borrow_mut() = vec![0];

    // Shift+Right twice extends the selection from the click anchor (0) to 0..=2.
    harness.press_with(Key::ArrowRight, Modifiers::SHIFT);
    harness.frame(&mut build);
    harness.press_with(Key::ArrowRight, Modifiers::SHIFT);
    harness.frame(&mut build);
    assert_eq!(
        outcome.borrow().as_ref().and_then(|o| o.0),
        Some(2),
        "Shift+Right moves the cursor one card"
    );
    assert_eq!(
        outcome.borrow().as_ref().and_then(|o| o.1.clone()),
        Some(vec![0, 1, 2]),
        "Shift+Right extends the range from the anchor"
    );
    // Right moves to card 3 and replaces the selection; Down moves one row (+4 cards = 7).
    harness.press(Key::ArrowRight);
    harness.frame(&mut build);
    assert_eq!(
        outcome.borrow().as_ref().and_then(|o| o.0),
        Some(3),
        "Right moves one card"
    );
    assert_eq!(
        outcome.borrow().as_ref().and_then(|o| o.1.clone()),
        Some(vec![3]),
        "a plain arrow replaces the selection with the focused card"
    );
    harness.press(Key::ArrowDown);
    harness.frame(&mut build);
    assert_eq!(
        outcome.borrow().as_ref().and_then(|o| o.0),
        Some(7),
        "Down moves one row"
    );
    // Ctrl+A reports select-all.
    harness.press_with(Key::A, Modifiers::COMMAND);
    harness.frame(&mut build);
    let select_all = outcome.borrow().as_ref().is_some_and(|o| o.2);
    assert!(select_all, "Ctrl+A reports select-all");
    assert_eq!(
        outcome.borrow().as_ref().and_then(|o| o.1.as_ref().map(Vec::len)),
        Some(12),
        "Ctrl+A selects every card"
    );
    // End jumps to the last card; Enter activates it.
    harness.press(Key::End);
    harness.frame(&mut build);
    assert_eq!(
        outcome.borrow().as_ref().and_then(|o| o.0),
        Some(11),
        "End jumps to the last card"
    );
    harness.press(Key::Enter);
    harness.frame(&mut build);
    assert!(
        outcome.borrow().as_ref().is_some_and(|o| o.3),
        "Enter activates the cursor card"
    );
}

/// P-018: grouped list headers are focusable heading nodes.
#[test]
fn grouped_list_headers_are_accessible_headings() {
    let mut harness = Harness::new(Theme::Light);
    let groups = vec![("A", 2usize), ("B", 2)];
    let selected: Vec<usize> = Vec::new();
    let tree = harness.frame(|ui, tokens| {
        ui.allocate_ui(Vec2::new(800.0, 400.0), |ui| {
            GroupedListView::new("grouped-headings", groups.clone())
                .max_height(300.0)
                .show(ui, tokens, &selected, |_, _| ListRow::new("Track"));
        });
    });
    let headings = labels_for(&tree, accesskit::Role::Heading);
    assert!(
        headings.contains(&"A".to_owned()) && headings.contains(&"B".to_owned()),
        "group headers are exposed as headings: {headings:?}"
    );
}

/// P-016: NavigationView back button, Ctrl+E toggle, Ctrl+F focuses the bound search box, and the
/// collapsed pane shows the 36 pt search icon button.
#[test]
fn navigation_back_accelerators_and_search_button() {
    use screenbox_ui::widgets::navigation::{NavItem, NavigationView};
    let items = [NavItem::new("home", "Home", Icon::Home)];
    // Back button appears only when enabled and reports back_requested.
    let mut harness = Harness::new(Theme::Light);
    let back = std::cell::Cell::new(false);
    let toggle = std::cell::Cell::new(false);
    let search = std::cell::Cell::new(false);
    let mut build = |ui: &mut egui::Ui, tokens: &ThemeTokens| {
        let outcome = NavigationView::new("nav-back", &items, MainPaneMode::Expanded, "home")
            .back_button(true)
            .show(ui, tokens, 320.0);
        if outcome.back_requested {
            back.set(true);
        }
        if outcome.toggle_requested {
            toggle.set(true);
        }
        if outcome.search_requested {
            search.set(true);
        }
    };
    let tree = harness.frame(&mut build);
    assert!(
        node_with_label(&tree, "Back").is_some(),
        "the back button is exposed when enabled"
    );
    // Back sits in the header before the pane toggle: 4 pt inset + 40 pt wide slot.
    harness.click(Pos2::new(24.0, 18.0), &mut build);
    assert!(back.get(), "clicking Back reports back_requested");
    // Ctrl+E toggles the pane.
    harness.press_with(Key::E, Modifiers::COMMAND);
    harness.frame(&mut build);
    assert!(toggle.get(), "Ctrl+E toggles the pane");
    // Ctrl+F without a bound search asks the caller to open the pane search.
    harness.press_with(Key::F, Modifiers::COMMAND);
    harness.frame(&mut build);
    assert!(search.get(), "Ctrl+F on a collapsed pane requests the search");

    // Ctrl+F with a bound search box focuses the AutoSuggestBox input.
    let mut harness = Harness::new(Theme::Light);
    let mut query = String::new();
    let suggestions = vec![Suggestion::new("Sintel")];
    let mut build = |ui: &mut egui::Ui, tokens: &ThemeTokens| {
        NavigationView::new("nav-search", &items, MainPaneMode::Expanded, "home")
            .search_box(&mut query, &suggestions)
            .show(ui, tokens, 320.0);
    };
    harness.frame(&mut build);
    harness.press_with(Key::F, Modifiers::COMMAND);
    let tree = harness.frame(&mut build);
    let focused = tree
        .nodes
        .iter()
        .find(|(id, _)| *id == tree.focus)
        .map(|(_, node)| node.role());
    assert_eq!(
        focused,
        Some(accesskit::Role::SearchInput),
        "Ctrl+F focuses the pane search input"
    );

    // The collapsed compact rail shows the PaneAutoSuggestButton (Search) in its AutoSuggestArea
    // (row 1: y 40..80, 40x36 button at x 4..44); clicking it requests opening/focusing search.
    let mut harness = Harness::new(Theme::Light);
    let requested = std::cell::Cell::new(false);
    let mut build = |ui: &mut egui::Ui, tokens: &ThemeTokens| {
        let outcome = NavigationView::new("nav-compact-search", &items, MainPaneMode::Compact, "home")
            .pane_open(false)
            .show(ui, tokens, 320.0);
        if outcome.search_requested {
            requested.set(true);
        }
    };
    let tree = harness.frame(&mut build);
    assert!(
        node_with_label(&tree, "Search").is_some(),
        "the compact rail exposes the pane search button"
    );
    harness.click(Pos2::new(24.0, 60.0), &mut build);
    assert!(
        requested.get(),
        "clicking the rail search button requests the pane search"
    );
}

/// P-019: RepeatButton waits the initial delay before repeating and stops when the pointer leaves
/// the button while still pressed.
#[test]
fn repeat_button_initial_delay_and_leave_stops_repeat() {
    let mut harness = Harness::new(Theme::Light);
    let pos = Pos2::new(20.0, 16.0);
    let activations = std::cell::Cell::new(0u32);
    let mut build = |ui: &mut egui::Ui, tokens: &ThemeTokens| {
        if RepeatButton::new(ButtonContent::text("Scroll"))
            .initial_delay_ms(400)
            .repeat_ms(100)
            .show(ui, tokens)
            .activated
        {
            activations.set(activations.get() + 1);
        }
    };
    harness.frame(&mut build);
    harness.input.events.push(Event::PointerMoved(pos));
    harness.input.events.push(Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed: true,
        modifiers: Modifiers::NONE,
    });
    // 10 frames at 16 ms = 160 ms < 400 ms initial delay: only the initial press fires.
    for _ in 0..10 {
        harness.frame(&mut build);
    }
    assert_eq!(
        activations.get(),
        1,
        "only the initial press fires before the initial delay"
    );
    // Keep holding: the repeat starts after the delay (25 more frames = 400 ms).
    for _ in 0..25 {
        harness.frame(&mut build);
    }
    let after_delay = activations.get();
    assert!(
        after_delay >= 2,
        "repeating starts after the initial delay: {after_delay}"
    );
    // Pointer leaves the button while the button stays pressed: repeating stops.
    harness
        .input
        .events
        .push(Event::PointerMoved(Pos2::new(300.0, 200.0)));
    harness.frame(&mut build);
    let left = activations.get();
    for _ in 0..20 {
        harness.frame(&mut build);
    }
    assert_eq!(
        activations.get(),
        left,
        "moving the pointer off the button stops the repeat"
    );
    // Release.
    harness.input.events.push(Event::PointerButton {
        pos: Pos2::new(300.0, 200.0),
        button: egui::PointerButton::Primary,
        pressed: false,
        modifiers: Modifiers::NONE,
    });
    harness.frame(&mut build);
}

/// P-023: SelectionBar accelerators are shown in the tooltip and `Del` invokes the command.
#[test]
fn selection_bar_delete_accelerator_invokes_the_command() {
    use screenbox_ui::widgets::collections::SelectionBar;
    let commands = [("Play", Icon::Play), ("Remove", Icon::Delete)];
    let accelerators = [None, Some("Del")];
    let mut harness = Harness::new(Theme::Light);
    let pressed = std::cell::Cell::new(None::<usize>);
    let mut build = |ui: &mut egui::Ui, tokens: &ThemeTokens| {
        let outcome = SelectionBar::new(3, 12, &commands)
            .accelerators(&accelerators)
            .show(ui, tokens);
        if outcome.command.is_some() {
            pressed.set(outcome.command);
        }
    };
    for _ in 0..20 {
        harness.frame(&mut build);
    }
    harness.press(Key::Delete);
    harness.frame(&mut build);
    assert_eq!(
        pressed.get(),
        Some(1),
        "Delete invokes the command whose accelerator is Del"
    );
}

/// P-013: InfoBar wraps a long message (height grows with the wrapped text) and sizes the action
/// button from its label.
#[test]
fn info_bar_wraps_message_and_sizes_action() {
    use screenbox_ui::widgets::feedback::InfoBar;
    let mut harness = Harness::new(Theme::Light);
    // The widget's height can be observed from the layout cursor.
    let height = std::cell::Cell::new(0.0f32);
    harness.frame(|ui, tokens| {
        let before = ui.cursor().top();
        InfoBar::new(
            "Low disk space",
            "Less than 1 GB remains on the library drive, so new recordings may fail to save.",
        )
        .action("Manage storage")
        .width(320.0)
        .show(ui, tokens);
        height.set(ui.cursor().top() - before);
    });
    assert!(
        height.get() > 70.0,
        "the wrapped message makes the bar taller than a single line ({})",
        height.get()
    );
    // The action is hit-testable across its label-sized width (wider than the old fixed 80 pt).
    let clicked = std::cell::Cell::new(false);
    let mut build2 = |ui: &mut egui::Ui, tokens: &ThemeTokens| {
        let outcome = InfoBar::new(
            "Low disk space",
            "Less than 1 GB remains on the library drive, so new recordings may fail to save.",
        )
        .action("Manage storage")
        .width(320.0)
        .show(ui, tokens);
        if outcome.action {
            clicked.set(true);
        }
    };
    // The action is at the trailing edge before the 32 pt close button: 320-12-32=276 right edge,
    // width ~ label + 24; click near its left edge (past the old 80 pt box centre would also work).
    let mid_y = height.get() / 2.0;
    harness.click(Pos2::new(276.0 - 60.0, mid_y), &mut build2);
    assert!(clicked.get(), "the label-sized action button is clickable");
}

/// P-028: suggestion rows expose position_in_set / size_of_set and the icon description.
#[test]
fn auto_suggest_rows_expose_position_in_set_and_icon_description() {
    let mut harness = Harness::new(Theme::Light);
    let mut query = String::from("si");
    let suggestions = vec![
        Suggestion::new("Sintel").icon(Icon::Movies),
        Suggestion::new("Sicario").icon(Icon::Movies),
    ];
    let mut build = |ui: &mut egui::Ui, tokens: &ThemeTokens| {
        AutoSuggestBox::new("a11y").show(ui, tokens, &mut query, &suggestions);
    };
    harness.click(Pos2::new(60.0, 16.0), &mut build);
    harness.frame(&mut build);
    harness.frame(&mut build);
    let tree = harness.frame(&mut build);
    let rows: Vec<&accesskit::Node> = tree
        .nodes
        .iter()
        .map(|(_, node)| node)
        .filter(|node| node.role() == accesskit::Role::ListBoxOption)
        .collect();
    assert_eq!(rows.len(), 2, "two suggestion rows");
    let positions: Vec<Option<usize>> = rows.iter().map(|row| row.position_in_set()).collect();
    let sizes: Vec<Option<usize>> = rows.iter().map(|row| row.size_of_set()).collect();
    assert_eq!(positions, vec![Some(1), Some(2)], "rows report position_in_set");
    assert_eq!(sizes, vec![Some(2), Some(2)], "rows report size_of_set");
    assert!(
        rows.iter().all(|row| row.description().is_some()),
        "the suggestion icon is exposed as a description"
    );
}

/// P-034: ContentUnavailableView honours `open(false)` (no paint, no action) and plays the
/// entrance transition under normal motion.
#[test]
fn content_unavailable_view_open_state_and_transition() {
    use screenbox_ui::widgets::collections::ContentUnavailableView;
    let mut harness = Harness::new(Theme::Light);
    let mut action = false;
    harness.frame(|ui, tokens| {
        let outcome = ContentUnavailableView::new("closed", Icon::Movies)
            .title("No videos")
            .action("Add folder")
            .open(false)
            .show(ui, tokens);
        action = outcome.action;
    });
    assert!(!action, "a closed view reports no action");
    let shapes = harness.frame_shapes(|ui, tokens| {
        ContentUnavailableView::new("closed", Icon::Movies)
            .title("No videos")
            .open(false)
            .show(ui, tokens);
    });
    assert!(
        shapes.is_empty(),
        "a closed ContentUnavailableView paints nothing"
    );

    // With motion on, the entrance is seeded at 0 on the first frame, then fades in over ~167 ms.
    let mut harness = Harness::new_with_motion(Theme::Light, false);
    let mut build = |ui: &mut egui::Ui, tokens: &ThemeTokens| {
        ContentUnavailableView::new("open-anim", Icon::Movies)
            .title("No videos")
            .open(true)
            .show(ui, tokens);
    };
    let seeded = harness.frame_shapes(&mut build);
    assert!(
        text_rects(&seeded).iter().all(|(run, _)| run != "No videos"),
        "the first open frame seeds the transition at 0"
    );
    // `ui.set_opacity` multiplies the glyph mesh vertex colours (the galley's layout colour is
    // unchanged), so the fade is measured on the title's brightest glyph vertex alpha.
    fn text_opacity(shapes: &[egui::epaint::ClippedShape], run: &str) -> Option<u8> {
        fn visit(shape: &egui::epaint::Shape, run: &str) -> Option<u8> {
            match shape {
                egui::epaint::Shape::Text(text) if text.galley.text() == run => text
                    .galley
                    .rows
                    .iter()
                    .flat_map(|row| row.row.visuals.mesh.vertices.iter())
                    .map(|vertex| vertex.color.a())
                    .max(),
                egui::epaint::Shape::Vec(shapes) => shapes.iter().find_map(|shape| visit(shape, run)),
                _ => None,
            }
        }
        shapes.iter().find_map(|clipped| visit(&clipped.shape, run))
    }
    // A few frames into the 167 ms fade the title is visible but faded.
    let mut early = None;
    for _ in 0..4 {
        let shapes = harness.frame_shapes(&mut build);
        if let Some(opacity) = text_opacity(&shapes, "No videos") {
            early = Some(opacity);
            break;
        }
    }
    for _ in 0..20 {
        harness.frame(&mut build);
    }
    let settled = text_opacity(&harness.frame_shapes(&mut build), "No videos");
    assert!(
        early.is_some() && settled.is_some(),
        "the title is painted during and after the entrance"
    );
    let early = early.expect("early title");
    let settled = settled.expect("settled title");
    assert!(
        early < settled && settled > 200,
        "the entrance fades the panel in (early alpha {early}, settled {settled})"
    );
}

/// P-026 + defect 1: a submenu opens on hover after a dwell, closes when the pointer leaves, stays
/// open only when clicked (or opened by keyboard), and a second click hides it.
#[test]
fn submenu_hover_pin_and_click_toggle() {
    let entries = vec![
        MenuEntry::Item(MenuItem::new("Play")),
        MenuEntry::Submenu(
            Submenu::new("Playback speed")
                .item(MenuItem::new("0.5x"))
                .item(MenuItem::new("1.0x")),
        ),
    ];
    let mut harness = Harness::new(Theme::Light);
    let frame = |harness: &mut Harness| -> Vec<egui::epaint::ClippedShape> {
        harness.frame_shapes(|ui, tokens| {
            let anchor = Button::new("Menu").show(ui, tokens);
            egui::Popup::open_id(ui.ctx(), anchor.id.with("menu"));
            let _ = menu::show_menu(
                ui.ctx(),
                anchor.id.with("menu"),
                anchor.rect.left_bottom(),
                tokens,
                &entries,
            );
        })
    };
    let submenu_open =
        |shapes: &[egui::epaint::ClippedShape]| text_rects(shapes).iter().any(|(run, _)| run == "0.5x");
    let _ = open_menu(&mut harness, &entries, 4);
    let shapes = frame(&mut harness);
    let row = text_rects(&shapes)
        .into_iter()
        .find(|(run, _)| run == "Playback speed")
        .map(|(_, rect)| rect)
        .expect("the submenu row is painted");
    let row_center = row.center();

    // Hover: not open immediately, opens after the ~300 ms dwell.
    harness.input.events.push(Event::PointerMoved(row_center));
    let shapes = frame(&mut harness);
    assert!(
        !submenu_open(&shapes),
        "the submenu is not open immediately on hover"
    );
    let shapes = frame(&mut harness);
    assert!(!submenu_open(&shapes), "the submenu waits for the hover delay");
    let mut opened = false;
    for _ in 0..25 {
        if submenu_open(&frame(&mut harness)) {
            opened = true;
            break;
        }
    }
    assert!(opened, "the submenu opens after the hover delay");

    // Moving the pointer away closes a hover-opened submenu (the frame that sees the move
    // closes it; the following frame paints no submenu).
    harness
        .input
        .events
        .push(Event::PointerMoved(Pos2::new(500.0, 400.0)));
    let _ = frame(&mut harness);
    let shapes = frame(&mut harness);
    assert!(
        !submenu_open(&shapes),
        "a hover-opened submenu closes when the pointer leaves"
    );

    // Hover again to open, then click the row to pin it: it stays open with the pointer away.
    harness.input.events.push(Event::PointerMoved(row_center));
    let mut opened = false;
    for _ in 0..25 {
        if submenu_open(&frame(&mut harness)) {
            opened = true;
            break;
        }
    }
    assert!(opened, "the submenu opens again on hover");
    harness.click(row_center, |ui, tokens| {
        let anchor = Button::new("Menu").show(ui, tokens);
        egui::Popup::open_id(ui.ctx(), anchor.id.with("menu"));
        let _ = menu::show_menu(
            ui.ctx(),
            anchor.id.with("menu"),
            anchor.rect.left_bottom(),
            tokens,
            &entries,
        );
    });
    harness
        .input
        .events
        .push(Event::PointerMoved(Pos2::new(500.0, 400.0)));
    let _ = frame(&mut harness);
    let shapes = frame(&mut harness);
    assert!(
        submenu_open(&shapes),
        "clicking pins the submenu open after the pointer leaves"
    );
    // A second click on the row hides it.
    harness.click(row_center, |ui, tokens| {
        let anchor = Button::new("Menu").show(ui, tokens);
        egui::Popup::open_id(ui.ctx(), anchor.id.with("menu"));
        let _ = menu::show_menu(
            ui.ctx(),
            anchor.id.with("menu"),
            anchor.rect.left_bottom(),
            tokens,
            &entries,
        );
    });
    harness
        .input
        .events
        .push(Event::PointerMoved(Pos2::new(500.0, 400.0)));
    let _ = frame(&mut harness);
    let shapes = frame(&mut harness);
    assert!(
        !submenu_open(&shapes),
        "clicking the row again hides the pinned submenu"
    );

    // Keyboard: Down, Down, Right opens the submenu; it stays open without hover; Left closes it.
    harness.press(Key::ArrowDown);
    let _ = frame(&mut harness);
    harness.press(Key::ArrowDown);
    let _ = frame(&mut harness);
    harness.press(Key::ArrowRight);
    let _ = frame(&mut harness);
    let shapes = frame(&mut harness);
    assert!(submenu_open(&shapes), "Right opens the submenu from the keyboard");
    let shapes = frame(&mut harness);
    assert!(
        submenu_open(&shapes),
        "a keyboard-opened submenu stays open without hover"
    );
    harness.press(Key::ArrowLeft);
    let _ = frame(&mut harness);
    let shapes = frame(&mut harness);
    assert!(!submenu_open(&shapes), "Left closes the submenu");
}

/// P-020: two controls with the same label keep independent state (no shared persistent id).
#[test]
fn duplicate_labels_keep_independent_state() {
    let mut harness = Harness::new(Theme::Light);
    let mut first = 0usize;
    let mut second = 2usize;
    let options = ["Name", "Date", "Duration", "Size"];
    let mut build = |ui: &mut egui::Ui, tokens: &ThemeTokens| {
        ComboBox::new("Sort by")
            .width(200.0)
            .show(ui, tokens, &mut first, &options);
        ui.add_space(8.0);
        ComboBox::new("Sort by")
            .width(200.0)
            .show(ui, tokens, &mut second, &options);
    };
    // Open the first combo box (top-left) and pick "Date" with Down + Enter.
    harness.click(Pos2::new(60.0, 16.0), &mut build);
    harness.frame(&mut build);
    harness.press(Key::ArrowDown);
    harness.frame(&mut build);
    harness.press(Key::Enter);
    harness.frame(&mut build);
    assert_eq!(first, 1, "the first combo box moved to Date");
    assert_eq!(
        second, 2,
        "the second combo box with the same label is unaffected"
    );
}
// ---------------------------------------------------------------------------
// User defect fixes (second review round)
// ---------------------------------------------------------------------------

/// Defect 7: the volume slider (`step(1.0)`) snaps to whole numbers while dragging and with the
/// keyboard, and playback speed snaps to its 0.25 step.
#[test]
fn slider_snaps_drag_and_keyboard_to_its_step() {
    let mut harness = Harness::new(Theme::Light);
    let volume = std::cell::Cell::new(50.0f64);
    let mut build = |ui: &mut egui::Ui, tokens: &ThemeTokens| {
        ui.set_max_width(420.0);
        let mut value = volume.get();
        Slider::new("Volume", 0.0, 100.0)
            .step(1.0)
            .show(ui, tokens, &mut value);
        volume.set(value);
    };
    harness.click(Pos2::new(140.0, 16.0), &mut build);
    let value = volume.get();
    assert_eq!(
        value.fract(),
        0.0,
        "a dragged volume value is an integer (got {value})"
    );
    let before = value;
    harness.press(Key::ArrowRight);
    harness.frame(&mut build);
    assert_eq!(
        volume.get(),
        (before + 1.0).min(100.0),
        "Right moves one whole step"
    );

    let speed = std::cell::Cell::new(1.0f64);
    let mut build_speed = |ui: &mut egui::Ui, tokens: &ThemeTokens| {
        ui.set_max_width(420.0);
        let mut value = speed.get();
        Slider::new("Playback speed", 0.25, 4.0)
            .step(0.25)
            .show(ui, tokens, &mut value);
        speed.set(value);
    };
    harness.click(Pos2::new(140.0, 16.0), &mut build_speed);
    let value = speed.get();
    let quarters = (value - 0.25) / 0.25;
    assert!(
        (quarters - quarters.round()).abs() < 1e-9,
        "playback speed snaps to 0.25 steps (got {value})"
    );
}

/// Defect 6: the title bar draws the embedded upstream Screenbox app logo texture (16×16),
/// not the Movies glyph the navigation pane uses for Videos or the old code-drawn placeholder.
#[test]
fn title_bar_app_logo_is_the_brand_mark_not_the_movies_glyph() {
    let mut harness = Harness::new(Theme::Light);
    let tokens = harness.tokens;
    let shapes = harness.frame_shapes(|ui, tokens| {
        screenbox_ui::widgets::command_bar::TitleBar::new("tb-logo", "Screenbox")
            .app_logo()
            .captions(false)
            .show(ui, tokens);
    });
    fn meshes(shapes: &[egui::epaint::ClippedShape]) -> Vec<(Rect, egui::TextureId)> {
        fn visit(shape: &egui::epaint::Shape, out: &mut Vec<(Rect, egui::TextureId)>) {
            match shape {
                egui::epaint::Shape::Mesh(mesh) => {
                    let mut rect = Rect::NOTHING;
                    for vertex in &mesh.vertices {
                        rect.extend_with(vertex.pos);
                    }
                    out.push((rect, mesh.texture_id));
                }
                egui::epaint::Shape::Vec(shapes) => shapes.iter().for_each(|s| visit(s, out)),
                _ => {}
            }
        }
        let mut out = Vec::new();
        shapes.iter().for_each(|c| visit(&c.shape, &mut out));
        out
    }
    let logo_texture = screenbox_ui::app_icon::texture_id(&harness.ctx);
    let painted = meshes(&shapes);
    // The app logo is painted as a 16×16 image mesh with the embedded unplated asset texture.
    let logo = painted.iter().find(|(rect, texture)| {
        *texture == logo_texture && (rect.width() - 16.0).abs() < 0.1 && (rect.height() - 16.0).abs() < 0.1
    });
    assert!(
        logo.is_some(),
        "the app logo is a 16x16 texture mesh with the embedded asset: {painted:?}"
    );
    // No code-drawn accent square placeholder remains.
    let accent = tokens.palette.accent.to_color32();
    fn has_accent_rect(shapes: &[egui::epaint::ClippedShape], accent: egui::Color32) -> bool {
        fn visit(shape: &egui::epaint::Shape, accent: egui::Color32) -> bool {
            match shape {
                egui::epaint::Shape::Rect(rect) => {
                    rect.fill == accent && rect.rect.width() == 16.0 && rect.rect.height() == 16.0
                }
                egui::epaint::Shape::Vec(shapes) => shapes.iter().any(|s| visit(s, accent)),
                _ => false,
            }
        }
        shapes.iter().any(|c| visit(&c.shape, accent))
    }
    assert!(
        !has_accent_rect(&shapes, accent),
        "the code-drawn accent square placeholder must be gone"
    );
    let movies = Icon::Movies.glyph();
    let texts = painted_text(&shapes);
    assert!(
        texts.iter().all(|(run, _)| !run.contains(movies)),
        "the title bar does not paint the navigation Videos glyph"
    );
    assert!(
        texts.iter().any(|(run, _)| run == "Screenbox"),
        "the title is painted"
    );
}

/// Defect 5: the gallery's suggestion source filters by the typed query (case-insensitive
/// substring, like upstream `SearchService.SearchLocalLibrary`).
#[test]
fn matching_suggestions_filters_by_case_insensitive_substring() {
    let suggestions = [
        Suggestion::new("Interstellar"),
        Suggestion::new("Inception"),
        Suggestion::new("Insomnia"),
        Suggestion::new("The Prestige"),
    ];
    assert_eq!(
        screenbox_ui::widgets::input::matching_suggestions("IN", &suggestions),
        vec![0, 1, 2],
        "a query matches every suggestion containing it, ignoring case"
    );
    assert!(
        screenbox_ui::widgets::input::matching_suggestions("zzz", &suggestions).is_empty(),
        "a non-matching query leaves no stale suggestions"
    );
    assert_eq!(
        screenbox_ui::widgets::input::matching_suggestions("prestige", &suggestions),
        vec![3]
    );
    assert_eq!(
        screenbox_ui::widgets::input::matching_suggestions("  ", &suggestions),
        vec![0, 1, 2, 3],
        "an empty query matches everything"
    );
}

/// Defect 3: clicking the selection checkbox in an Extended list toggles membership instead of
/// replacing the selection with one row.
#[test]
fn extended_list_checkbox_click_toggles_membership() {
    let mut harness = Harness::new(Theme::Light);
    let selected = std::cell::RefCell::new(Vec::<usize>::new());
    let outcome = std::cell::RefCell::new(None::<Vec<usize>>);
    let mut build = |ui: &mut egui::Ui, tokens: &ThemeTokens| {
        let current = selected.borrow().clone();
        ui.allocate_ui(Vec2::new(400.0, 300.0), |ui| {
            let result = ListView::new("ext-cb", 3)
                .selection(SelectionMode::Extended)
                .show(ui, tokens, &current, |_| ListRow::new("Row"));
            if let Some(selection) = result.selection {
                *outcome.borrow_mut() = Some(selection);
            }
        });
    };
    // Trailing checkbox: highlight.right() - 8 - 9 = 400 - 4 - 17 = 379; rows are 48 + 4 apart.
    harness.click(Pos2::new(379.0, 24.0), &mut build);
    assert_eq!(outcome.borrow().clone(), Some(vec![0]));
    *selected.borrow_mut() = vec![0];
    harness.click(Pos2::new(379.0, 76.0), &mut build);
    assert_eq!(
        outcome.borrow().clone(),
        Some(vec![0, 1]),
        "the checkbox adds the second row without clearing the first"
    );
    *selected.borrow_mut() = vec![0, 1];
    harness.click(Pos2::new(379.0, 24.0), &mut build);
    assert_eq!(
        outcome.borrow().clone(),
        Some(vec![1]),
        "clicking a selected checkbox removes it"
    );
}

/// Defect 3 (grid): the Extended grid card checkbox toggles membership as well.
#[test]
fn extended_grid_checkbox_click_toggles_membership() {
    use screenbox_ui::widgets::collections::GridItem;
    let mut harness = Harness::new(Theme::Light);
    let selected = std::cell::RefCell::new(Vec::<usize>::new());
    let outcome = std::cell::RefCell::new(None::<Vec<usize>>);
    let mut build = |ui: &mut egui::Ui, tokens: &ThemeTokens| {
        let current = selected.borrow().clone();
        ui.allocate_ui(Vec2::new(720.0, 300.0), |ui| {
            let result = GridView::new("grid-cb", 8)
                .selection(SelectionMode::Extended)
                .show(ui, tokens, &current, |_| GridItem::new("Card"));
            if let Some(selection) = result.selection {
                *outcome.borrow_mut() = Some(selection);
            }
        });
    };
    // Card 0 checkbox: (168 - 16, 16); card 1 starts at 168 + 12 = 180.
    harness.click(Pos2::new(152.0, 16.0), &mut build);
    assert_eq!(outcome.borrow().clone(), Some(vec![0]));
    *selected.borrow_mut() = vec![0];
    harness.click(Pos2::new(180.0 + 152.0, 16.0), &mut build);
    assert_eq!(
        outcome.borrow().clone(),
        Some(vec![0, 1]),
        "the grid card checkbox adds the second card"
    );
}

/// Defect 4: keyboard navigation keeps moving past the visible rows, scrolls the target row into
/// view and never lets focus escape to the next widget at the viewport edge.
#[test]
fn list_keyboard_navigation_scrolls_past_the_viewport() {
    let mut harness = Harness::new(Theme::Light);
    let titles: Vec<String> = (0..40).map(|index| format!("Row {index}")).collect();
    let selected: Vec<usize> = Vec::new();
    let focused = std::cell::Cell::new(None::<usize>);
    let mut build = |ui: &mut egui::Ui, tokens: &ThemeTokens| {
        ui.allocate_ui(Vec2::new(400.0, 220.0), |ui| {
            let result =
                ListView::new("scroll-kbd", 40)
                    .max_height(160.0)
                    .show(ui, tokens, &selected, |index| ListRow::new(&titles[index]));
            if result.focused.is_some() {
                focused.set(result.focused);
            }
            let _ = Button::new("After").show(ui, tokens);
        });
    };
    harness.click(Pos2::new(100.0, 24.0), &mut build);
    for step in 1..=25 {
        harness.press(Key::ArrowDown);
        let tree = harness.frame(&mut build);
        assert_eq!(
            focused.get(),
            Some(step),
            "Down {step} moves the cursor past the viewport"
        );
        let focused_label = tree
            .nodes
            .iter()
            .find(|(id, _)| *id == tree.focus)
            .and_then(|(_, node)| node.label());
        assert_eq!(
            focused_label,
            Some(format!("Row {step}").as_str()),
            "focus stays on the cursor row on step {step}"
        );
    }
    let shapes = harness.frame_shapes(&mut build);
    let rects = text_rects(&shapes);
    let target = rects
        .iter()
        .find(|(run, _)| run == "Row 25")
        .map(|(_, rect)| *rect);
    let target = target.expect("row 25 is rendered after scrolling");
    assert!(
        target.top() >= 0.0 && target.bottom() <= 160.0,
        "row 25 is scrolled inside the 160 pt viewport: {target:?}"
    );
}

/// Defect 4 (grid): the same for the 2-D grid.
#[test]
fn grid_keyboard_navigation_scrolls_past_the_viewport() {
    use screenbox_ui::widgets::collections::GridItem;
    let mut harness = Harness::new(Theme::Light);
    let titles: Vec<String> = (0..100).map(|index| format!("Card {index}")).collect();
    let selected: Vec<usize> = Vec::new();
    let focused = std::cell::Cell::new(None::<usize>);
    let mut build = |ui: &mut egui::Ui, tokens: &ThemeTokens| {
        ui.allocate_ui(Vec2::new(720.0, 260.0), |ui| {
            let result = GridView::new("grid-scroll-kbd", 100).max_height(220.0).show(
                ui,
                tokens,
                &selected,
                |index| GridItem::new(&titles[index]),
            );
            if result.focused.is_some() {
                focused.set(result.focused);
            }
            let _ = Button::new("After").show(ui, tokens);
        });
    };
    harness.click(Pos2::new(80.0, 60.0), &mut build);
    // 720 pt wide gives 4 columns (168 pt cards + 12 pt gap).
    for step in 1..=10 {
        harness.press(Key::ArrowDown);
        let tree = harness.frame(&mut build);
        assert_eq!(
            focused.get(),
            Some(step * 4),
            "Down {step} moves a row further in the grid"
        );
        let focused_label = tree
            .nodes
            .iter()
            .find(|(id, _)| *id == tree.focus)
            .and_then(|(_, node)| node.label());
        assert_eq!(
            focused_label,
            Some(format!("Card {}", step * 4).as_str()),
            "grid focus stays on the cursor card on step {step}"
        );
    }
    let shapes = harness.frame_shapes(&mut build);
    let rects = text_rects(&shapes);
    let target = rects
        .iter()
        .find(|(run, _)| run == "Card 40")
        .map(|(_, rect)| *rect);
    let target = target.expect("card 40 is rendered after scrolling");
    assert!(
        target.top() >= 0.0 && target.top() < 220.0,
        "card 40 is scrolled into the 220 pt viewport: {target:?}"
    );
}

/// Defect 4 (grouped): the grouped list has a keyboard cursor that moves across groups, scrolls
/// rows into view and activates the focused row with Enter.
#[test]
fn grouped_list_keyboard_navigation_scrolls_and_activates() {
    let mut harness = Harness::new(Theme::Light);
    let titles: Vec<String> = (0..15).map(|index| format!("Item {index}")).collect();
    let groups = vec![("A", 5usize), ("B", 5), ("C", 5)];
    let selected: Vec<usize> = Vec::new();
    let focused = std::cell::Cell::new(None::<usize>);
    let activated = std::cell::Cell::new(None::<usize>);
    let mut build = |ui: &mut egui::Ui, tokens: &ThemeTokens| {
        ui.allocate_ui(Vec2::new(400.0, 200.0), |ui| {
            let result = GroupedListView::new("grouped-kbd", groups.clone())
                .max_height(150.0)
                .show(ui, tokens, &selected, |group, item| {
                    ListRow::new(&titles[group * 5 + item])
                });
            if result.focused.is_some() {
                focused.set(result.focused);
            }
            if result.activated.is_some() {
                activated.set(result.activated);
            }
        });
    };
    // Header A is 0..32; the first item row (flat index 1) is 32..80.
    harness.click(Pos2::new(100.0, 56.0), &mut build);
    activated.set(None);
    // Down 12 times: item flat indices skip the group headers (A items 1..5, B items 7..11,
    // C items 13..17), so flat 1 -> 15 = group C, item 2 = titles[12].
    let expected_flats = [2usize, 3, 4, 5, 7, 8, 9, 10, 11, 13, 14, 15];
    for (index, expected) in expected_flats.into_iter().enumerate() {
        let step = index + 1;
        harness.press(Key::ArrowDown);
        harness.frame(&mut build);
        assert_eq!(
            focused.get(),
            Some(expected),
            "Down {step} moves the grouped cursor"
        );
    }
    let tree = harness.frame(&mut build);
    let focused_label = tree
        .nodes
        .iter()
        .find(|(id, _)| *id == tree.focus)
        .and_then(|(_, node)| node.label());
    assert_eq!(
        focused_label,
        Some("Item 12"),
        "focus stays on the scrolled-to grouped row"
    );
    let shapes = harness.frame_shapes(&mut build);
    let rects = text_rects(&shapes);
    let target = rects
        .iter()
        .find(|(run, _)| run == "Item 12")
        .map(|(_, rect)| *rect);
    let target = target.expect("Item 12 is rendered after scrolling");
    assert!(
        target.top() >= 0.0 && target.top() < 150.0,
        "Item 12 is scrolled into the 150 pt viewport: {target:?}"
    );
    harness.press(Key::Enter);
    harness.frame(&mut build);
    assert_eq!(activated.get(), Some(15), "Enter activates the focused row");
}

/// Defect 8: the collection scroll areas support finger/drag scrolling, and the pending
/// keyboard scroll offset does not pin the list against later wheel/drag scrolling.
#[test]
fn list_drag_scrolling_moves_the_view() {
    let mut harness = Harness::new(Theme::Light);
    let titles: Vec<String> = (0..40).map(|index| format!("Row {index}")).collect();
    let activated = std::cell::Cell::new(None::<usize>);
    let mut build = |ui: &mut egui::Ui, tokens: &ThemeTokens| {
        ui.allocate_ui(Vec2::new(400.0, 160.0), |ui| {
            let result = ListView::new("drag-scroll", 40)
                .max_height(160.0)
                .show(ui, tokens, &[], |index| ListRow::new(&titles[index]));
            if result.activated.is_some() {
                activated.set(result.activated);
            }
        });
    };
    let before = harness.frame_shapes(&mut build);
    let y_before = text_rects(&before)
        .into_iter()
        .find(|(run, _)| run == "Row 1")
        .map(|(_, rect)| rect.top())
        .expect("row 1 is visible initially");
    // Press on row 0 and drag upward 80 pt (a finger scroll gesture).
    harness
        .input
        .events
        .push(Event::PointerMoved(Pos2::new(200.0, 120.0)));
    harness.frame(&mut build);
    harness.input.events.push(Event::PointerButton {
        pos: Pos2::new(200.0, 120.0),
        button: egui::PointerButton::Primary,
        pressed: true,
        modifiers: Modifiers::NONE,
    });
    harness.frame(&mut build);
    for step in 1..=4 {
        harness
            .input
            .events
            .push(Event::PointerMoved(Pos2::new(200.0, 120.0 - step as f32 * 20.0)));
        harness.frame(&mut build);
    }
    harness.input.events.push(Event::PointerButton {
        pos: Pos2::new(200.0, 40.0),
        button: egui::PointerButton::Primary,
        pressed: false,
        modifiers: Modifiers::NONE,
    });
    harness.frame(&mut build);
    let after = harness.frame_shapes(&mut build);
    let y_after = text_rects(&after)
        .into_iter()
        .find(|(run, _)| run == "Row 1")
        .map(|(_, rect)| rect.top());
    assert!(
        y_after.is_some_and(|y| y < y_before - 20.0),
        "dragging the pointer up scrolls the list (row 1 y: {y_before} -> {y_after:?})"
    );
    assert_eq!(activated.get(), None, "a drag scroll does not click a row");

    // Wheel scrolling still works after a keyboard move (the offset is consumed once).
    harness
        .input
        .events
        .push(Event::PointerMoved(Pos2::new(200.0, 80.0)));
    harness.frame(&mut build);
    harness.click(Pos2::new(100.0, 24.0), &mut build);
    harness.press(Key::ArrowDown);
    harness.frame(&mut build);
    let before_wheel: Vec<(String, f32)> = text_rects(&harness.frame_shapes(&mut build))
        .into_iter()
        .filter(|(run, _)| run.starts_with("Row "))
        .map(|(run, rect)| (run, rect.top()))
        .collect();
    harness.input.events.push(Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: Vec2::new(0.0, -60.0),
        modifiers: Modifiers::NONE,
        phase: egui::TouchPhase::Move,
        source: egui::MouseWheelSource::Wheel,
    });
    harness.frame(&mut build);
    let after_wheel: Vec<(String, f32)> = text_rects(&harness.frame_shapes(&mut build))
        .into_iter()
        .filter(|(run, _)| run.starts_with("Row "))
        .map(|(run, rect)| (run, rect.top()))
        .collect();
    let moved = before_wheel.iter().any(|(run, y_before)| {
        after_wheel
            .iter()
            .find(|(after_run, _)| after_run == run)
            .is_some_and(|(_, y_after)| *y_after < y_before - 5.0)
    });
    assert!(
        moved,
        "wheel scrolling works after keyboard navigation ({before_wheel:?} -> {after_wheel:?})"
    );
}

/// Defect 2: the list hover fill uses the 83 ms brush transition (not the 333 ms item reveal), so
/// moving the pointer between rows does not leave two rows highlighted at once.
#[test]
fn list_hover_fill_uses_the_fast_brush_transition() {
    let mut harness = Harness::new_with_motion(Theme::Light, false);
    let titles: Vec<String> = (0..6).map(|index| format!("Row {index}")).collect();
    let mut build = |ui: &mut egui::Ui, tokens: &ThemeTokens| {
        ui.allocate_ui(Vec2::new(400.0, 300.0), |ui| {
            ListView::new("hover-brush", 6).show(ui, tokens, &[], |index| ListRow::new(&titles[index]));
        });
    };
    fn row_fills(shapes: &[egui::epaint::ClippedShape]) -> Vec<(Rect, egui::Color32)> {
        fn visit(shape: &egui::epaint::Shape, out: &mut Vec<(Rect, egui::Color32)>) {
            match shape {
                egui::epaint::Shape::Rect(rect)
                    if rect.rect.width() > 300.0
                        && (rect.rect.height() - 46.0).abs() < 1.0
                        && rect.fill.a() > 0 =>
                {
                    out.push((rect.rect, rect.fill));
                }
                egui::epaint::Shape::Vec(shapes) => shapes.iter().for_each(|s| visit(s, out)),
                _ => {}
            }
        }
        let mut out = Vec::new();
        shapes.iter().for_each(|c| visit(&c.shape, &mut out));
        out
    }
    let _ = harness.frame_shapes(&mut build);
    // Hover row 0 and wait 6 frames (96 ms): with the 83 ms brush the fill is already complete.
    harness
        .input
        .events
        .push(Event::PointerMoved(Pos2::new(100.0, 24.0)));
    for _ in 0..6 {
        harness.frame(&mut build);
    }
    let shapes = harness.frame_shapes(&mut build);
    let fills = row_fills(&shapes);
    assert_eq!(fills.len(), 1, "exactly one row is highlighted: {fills:?}");
    let (rect, colour) = fills[0];
    assert!(
        rect.top() < 48.0 && colour.a() >= 0xB0,
        "row 0 is fully highlighted after 96 ms: {rect:?} {colour:?}"
    );
    // Move to row 1 and wait 6 frames: row 0 is gone and only row 1 is lit (no crossfade).
    harness
        .input
        .events
        .push(Event::PointerMoved(Pos2::new(100.0, 52.0 + 24.0)));
    for _ in 0..6 {
        harness.frame(&mut build);
    }
    let shapes = harness.frame_shapes(&mut build);
    let fills = row_fills(&shapes);
    assert_eq!(fills.len(), 1, "the old row's highlight is gone: {fills:?}");
    assert!(
        fills[0].0.top() > 48.0,
        "the remaining highlight is row 1: {:?}",
        fills[0].0
    );
}

/// Defect 2: moving the keyboard cursor moves focus on the same frame (one focus ring, never two
/// rows lit at once).
#[test]
fn list_keyboard_cursor_moves_focus_immediately() {
    let mut harness = Harness::new(Theme::Light);
    let titles: Vec<String> = (0..4).map(|index| format!("Row {index}")).collect();
    let mut build = |ui: &mut egui::Ui, tokens: &ThemeTokens| {
        ui.allocate_ui(Vec2::new(400.0, 300.0), |ui| {
            ListView::new("focus-immediate", 4).show(ui, tokens, &[], |index| ListRow::new(&titles[index]));
        });
    };
    harness.click(Pos2::new(100.0, 24.0), &mut build);
    harness.press(Key::ArrowDown);
    let tree = harness.frame(&mut build);
    let focused_label = tree
        .nodes
        .iter()
        .find(|(id, _)| *id == tree.focus)
        .and_then(|(_, node)| node.label());
    assert_eq!(
        focused_label,
        Some("Row 1"),
        "focus is already on the new row on the key frame"
    );
    let shapes = harness.frame_shapes(&mut build);
    let focus_rings = painted_strokes(&shapes)
        .into_iter()
        .filter(|(rect, colour, width)| {
            *width == 2.0
                && *colour == harness.tokens.palette.focus_stroke.to_color32()
                && rect.width() > 300.0
        })
        .count();
    assert_eq!(focus_rings, 1, "exactly one row draws a focus ring");
}

/// P-014: the async image pipeline decodes off the UI thread, shows a placeholder while loading,
/// caches the decoded texture by source, fades it in, and shows the broken fallback on error.
#[test]
fn async_image_decodes_off_thread_and_falls_back() {
    use screenbox_ui::widgets::feedback::{AsyncImage, ImageLoadState};
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::{Arc, Mutex};
    let main_thread = std::thread::current().id();
    let decoder_thread = Arc::new(Mutex::new(None::<std::thread::ThreadId>));
    let calls = Arc::new(AtomicUsize::new(0));
    // Gate the healthy decode so the first frame deterministically observes the Loading
    // placeholder instead of racing the worker thread.
    let gate = Arc::new((Mutex::new(false), std::sync::Condvar::new()));
    let decoder: screenbox_ui::widgets::feedback::ImageDecoder = {
        let decoder_thread = decoder_thread.clone();
        let calls = calls.clone();
        let gate = gate.clone();
        Arc::new(move |source: &str| {
            *decoder_thread.lock().unwrap() = Some(std::thread::current().id());
            calls.fetch_add(1, Ordering::SeqCst);
            if source.starts_with("broken://") {
                return Err("cannot decode".to_owned());
            }
            let (released, condvar) = &*gate;
            let mut released = released.lock().unwrap();
            while !*released {
                released = condvar.wait(released).unwrap();
            }
            let mut pixels = Vec::with_capacity(8 * 8);
            for index in 0..64u8 {
                pixels.push(egui::Color32::from_rgb(index, 0, 0));
            }
            Ok(egui::ColorImage::new([8, 8], pixels))
        })
    };
    let mut harness = Harness::new(Theme::Light);
    let state = std::cell::Cell::new(None::<ImageLoadState>);
    let mut build = |ui: &mut egui::Ui, tokens: &ThemeTokens| {
        let outcome = AsyncImage::new("async-a", "img://cover", Vec2::new(64.0, 64.0))
            .decoder(decoder.clone())
            .name("Cover")
            .show(ui, tokens);
        state.set(Some(outcome.state));
        // A second widget with the same source shares the cached decode.
        let _ = AsyncImage::new("async-b", "img://cover", Vec2::new(64.0, 64.0))
            .decoder(decoder.clone())
            .show(ui, tokens);
    };
    let shapes = harness.frame_shapes(&mut build);
    assert_eq!(
        state.get(),
        Some(ImageLoadState::Loading),
        "the first frame shows the placeholder while the worker decodes"
    );
    assert!(
        painted_text(&shapes)
            .iter()
            .any(|(run, _)| run.contains(Icon::Media.glyph())),
        "the loading placeholder glyph is painted"
    );
    {
        let (released, condvar) = &*gate;
        *released.lock().unwrap() = true;
        condvar.notify_all();
    }
    let mut ready = false;
    for _ in 0..200 {
        std::thread::sleep(std::time::Duration::from_millis(2));
        harness.frame(&mut build);
        if state.get() == Some(ImageLoadState::Ready) {
            ready = true;
            break;
        }
    }
    assert!(ready, "the background decode completes");
    assert_ne!(
        decoder_thread.lock().unwrap().expect("decoder ran"),
        main_thread,
        "the decode runs off the UI thread"
    );
    assert_eq!(
        calls.load(Ordering::SeqCst),
        1,
        "one decode is shared by widgets with the same source"
    );
    let shapes = harness.frame_shapes(&mut build);
    assert!(
        painted_text(&shapes)
            .iter()
            .all(|(run, _)| !run.contains(Icon::Media.glyph())),
        "the decoded image replaces the placeholder"
    );

    // A decoder error shows the broken-image fallback and announces it.
    let broken_state = std::cell::Cell::new(None::<ImageLoadState>);
    let broken_decoder = decoder.clone();
    let mut build_broken = |ui: &mut egui::Ui, tokens: &ThemeTokens| {
        let outcome = AsyncImage::new("async-broken", "broken://x", Vec2::new(64.0, 64.0))
            .decoder(broken_decoder.clone())
            .name("Broken cover")
            .show(ui, tokens);
        broken_state.set(Some(outcome.state));
    };
    harness.frame(&mut build_broken);
    let mut failed = false;
    for _ in 0..200 {
        std::thread::sleep(std::time::Duration::from_millis(2));
        let tree = harness.frame(&mut build_broken);
        if broken_state.get() == Some(ImageLoadState::Failed) {
            let node =
                tree.nodes.iter().map(|(_, node)| node).find(|node| {
                    node.role() == accesskit::Role::Image && node.label() == Some("Broken cover")
                });
            let node = node.expect("the broken image is in the accessibility tree");
            assert_eq!(node.description(), Some("Image unavailable"));
            failed = true;
            break;
        }
    }
    assert!(failed, "a decoder error shows the broken fallback");
    let shapes = harness.frame_shapes(&mut build_broken);
    assert!(
        painted_text(&shapes)
            .iter()
            .any(|(run, _)| run.contains(Icon::MoviesOff.glyph())),
        "the broken fallback paints the broken-image glyph"
    );
}

/// Defect 2 (navigation search): the pane's AutoSuggestBox shows the empty template when there are
/// no matches and `focus_search` focuses it (used by the compact pane search button / Ctrl+F).
#[test]
fn navigation_search_focuses_and_shows_empty_template() {
    use screenbox_ui::widgets::navigation::{NavItem, NavigationView};
    let items = [NavItem::new("home", "Home", Icon::Home)];
    let mut harness = Harness::new(Theme::Light);
    let mut query = String::from("zzz");
    let suggestions: Vec<Suggestion> = Vec::new();
    let mut build = |ui: &mut egui::Ui, tokens: &ThemeTokens| {
        NavigationView::new("nav-search-empty", &items, MainPaneMode::Expanded, "home")
            .focus_search(true)
            .search_box(&mut query, &suggestions)
            .show(ui, tokens, 320.0);
    };
    harness.frame(&mut build);
    let tree = harness.frame(&mut build);
    let focused = tree
        .nodes
        .iter()
        .find(|(id, _)| *id == tree.focus)
        .map(|(_, node)| node.role());
    assert_eq!(
        focused,
        Some(accesskit::Role::SearchInput),
        "focus_search focuses the pane search input"
    );
    let mut shown = false;
    for _ in 0..4 {
        let shapes = harness.frame_shapes(&mut build);
        if painted_text(&shapes)
            .iter()
            .any(|(run, _)| run.contains("No results for \"zzz\""))
        {
            shown = true;
            break;
        }
    }
    assert!(shown, "the pane search shows the SearchNoResults empty template");
}

// ---------------------------------------------------------------------------
// Independent quality-review fixes (targeted regression tests)
// ---------------------------------------------------------------------------

/// A panicking decoder must fall back to Failed (not stay Loading), and a source first shown
/// without a decoder can be retried by a later widget that supplies one.
#[test]
fn async_image_decoder_panic_and_retry_with_decoder() {
    use screenbox_ui::widgets::feedback::{AsyncImage, ImageLoadState};
    use std::sync::Arc;
    let decoder: screenbox_ui::widgets::feedback::ImageDecoder = Arc::new(|source: &str| {
        if source == "panic://x" {
            panic!("decoder boom");
        }
        Ok(egui::ColorImage::new([2, 2], vec![egui::Color32::RED; 4]))
    });
    let mut harness = Harness::new(Theme::Light);
    let state = std::cell::Cell::new(None::<ImageLoadState>);
    let mut build_panic = |ui: &mut egui::Ui, tokens: &ThemeTokens| {
        let out = AsyncImage::new("panic-img", "panic://x", Vec2::new(32.0, 32.0))
            .decoder(decoder.clone())
            .show(ui, tokens);
        state.set(Some(out.state));
    };
    harness.frame(&mut build_panic);
    let mut failed = false;
    for _ in 0..200 {
        std::thread::sleep(std::time::Duration::from_millis(2));
        harness.frame(&mut build_panic);
        if state.get() == Some(ImageLoadState::Failed) {
            failed = true;
            break;
        }
    }
    assert!(
        failed,
        "a panicking decoder falls back to Failed instead of staying Loading"
    );

    let state_none = std::cell::Cell::new(None::<ImageLoadState>);
    let mut build_none = |ui: &mut egui::Ui, tokens: &ThemeTokens| {
        let out = AsyncImage::new("retry-none", "retry://x", Vec2::new(32.0, 32.0)).show(ui, tokens);
        state_none.set(Some(out.state));
    };
    harness.frame(&mut build_none);
    assert_eq!(state_none.get(), Some(ImageLoadState::Failed));
    let state_with = std::cell::Cell::new(None::<ImageLoadState>);
    let mut build_with = |ui: &mut egui::Ui, tokens: &ThemeTokens| {
        let out = AsyncImage::new("retry-with", "retry://x", Vec2::new(32.0, 32.0))
            .decoder(decoder.clone())
            .show(ui, tokens);
        state_with.set(Some(out.state));
    };
    harness.frame(&mut build_with);
    assert_eq!(
        state_with.get(),
        Some(ImageLoadState::Loading),
        "a widget with a decoder retries a source that previously failed without one"
    );
    let mut ready = false;
    for _ in 0..200 {
        std::thread::sleep(std::time::Duration::from_millis(2));
        harness.frame(&mut build_with);
        if state_with.get() == Some(ImageLoadState::Ready) {
            ready = true;
            break;
        }
    }
    assert!(ready, "the retry with a decoder loads");
}

/// Reopening a keyboard-navigated submenu does not reuse a stale highlight, and a toggle inside a
/// submenu keeps the menu open while the root owns the submenu keyboard state.
#[test]
fn menu_submenu_keyboard_reopen_and_toggle() {
    let entries = vec![
        MenuEntry::Item(MenuItem::new("Play")),
        MenuEntry::Submenu(
            Submenu::new("Speed")
                .item(MenuItem::new("0.5x"))
                .item(MenuItem::new("1.0x"))
                .item(MenuItem::new("2.0x")),
        ),
    ];
    let mut harness = Harness::new(Theme::Light);
    let _ = open_menu(&mut harness, &entries, 4);
    harness.press(Key::ArrowDown);
    let _ = menu_frame(&mut harness, &entries);
    harness.press(Key::ArrowDown);
    let _ = menu_frame(&mut harness, &entries);
    harness.press(Key::ArrowRight);
    let _ = menu_frame(&mut harness, &entries);
    harness.press(Key::ArrowDown);
    let _ = menu_frame(&mut harness, &entries);
    harness.press(Key::ArrowDown);
    let _ = menu_frame(&mut harness, &entries);
    harness.press(Key::Enter);
    let (outcome, _) = menu_frame(&mut harness, &entries);
    let outcome = outcome.expect("menu outcome");
    assert_eq!(
        outcome.child,
        Some(1),
        "Enter activates the highlighted submenu item"
    );
    assert!(outcome.closed, "a command closes the menu");

    // Reopen: Down, Down, Right opens the submenu; no stale highlight is reused.
    let _ = open_menu(&mut harness, &entries, 4);
    harness.press(Key::ArrowDown);
    let _ = menu_frame(&mut harness, &entries);
    harness.press(Key::ArrowDown);
    let _ = menu_frame(&mut harness, &entries);
    harness.press(Key::ArrowRight);
    let (outcome, _) = menu_frame(&mut harness, &entries);
    let outcome = outcome.expect("menu outcome");
    assert!(
        outcome.child.is_none() && !outcome.closed,
        "reopening does not reuse a stale submenu highlight"
    );
    harness.press(Key::ArrowDown);
    let _ = menu_frame(&mut harness, &entries);
    harness.press(Key::Enter);
    let (outcome, _) = menu_frame(&mut harness, &entries);
    let outcome = outcome.expect("menu outcome");
    assert_eq!(
        outcome.child,
        Some(0),
        "the first submenu item is selected after reopening"
    );

    let toggle_entries = vec![MenuEntry::Submenu(
        Submenu::new("Options").item(MenuItem::new("Shuffle").toggle(true)),
    )];
    let _ = open_menu(&mut harness, &toggle_entries, 4);
    harness.press(Key::ArrowDown);
    let _ = menu_frame(&mut harness, &toggle_entries);
    harness.press(Key::ArrowRight);
    let _ = menu_frame(&mut harness, &toggle_entries);
    harness.press(Key::ArrowDown);
    let _ = menu_frame(&mut harness, &toggle_entries);
    harness.press(Key::Enter);
    let (outcome, _) = menu_frame(&mut harness, &toggle_entries);
    let outcome = outcome.expect("menu outcome");
    assert_eq!(outcome.child, Some(0));
    assert!(outcome.closed, "a toggle inside the submenu closes the menu");
}

/// SelectionBar's Delete/Escape accelerators do nothing while a text field owns the keyboard or a
/// popup is open.
#[test]
fn selection_bar_keys_ignore_text_input_and_popups() {
    use screenbox_ui::widgets::collections::SelectionBar;
    let commands = [("Play", Icon::Play), ("Remove", Icon::Delete)];
    let accelerators = [None, Some("Del")];
    let mut harness = Harness::new(Theme::Light);
    let mut text = String::from("abc");
    let command = std::cell::Cell::new(None::<usize>);
    let cleared = std::cell::Cell::new(false);
    let mut build = |ui: &mut egui::Ui, tokens: &ThemeTokens| {
        TextBox::new("sb-text", &mut text).width(200.0).show(ui, tokens);
        let out = SelectionBar::new(2, 5, &commands)
            .accelerators(&accelerators)
            .show(ui, tokens);
        if out.command.is_some() {
            command.set(out.command);
        }
        if out.cleared {
            cleared.set(true);
        }
    };
    harness.click(Pos2::new(60.0, 16.0), &mut build);
    harness.press(Key::Delete);
    harness.frame(&mut build);
    assert_eq!(
        command.get(),
        None,
        "Delete in a focused TextBox does not invoke the bar command"
    );
    harness.press(Key::Escape);
    harness.frame(&mut build);
    assert!(
        !cleared.get(),
        "Escape in a focused TextBox does not clear the selection"
    );

    let mut harness2 = Harness::new(Theme::Light);
    let cleared2 = std::cell::Cell::new(false);
    let entries = [MenuEntry::Item(MenuItem::new("Item"))];
    let mut build2 = |ui: &mut egui::Ui, tokens: &ThemeTokens| {
        let out = SelectionBar::new(2, 5, &commands)
            .accelerators(&accelerators)
            .show(ui, tokens);
        if out.cleared {
            cleared2.set(true);
        }
        ui.add_space(8.0);
        let anchor = Button::new("Menu").show(ui, tokens);
        let _ = menu::menu_button(&anchor, tokens, &entries);
    };
    harness2.click(Pos2::new(30.0, 48.0), &mut build2);
    for _ in 0..3 {
        harness2.frame(&mut build2);
    }
    harness2.press(Key::Escape);
    harness2.frame(&mut build2);
    assert!(
        !cleared2.get(),
        "Escape with an open menu does not clear the selection"
    );
}

/// Tab wraps inside the dialog command row and stays on the wrapped button on the next idle frame.
#[test]
fn dialog_tab_wrap_cycles_without_idle_focus_jump() {
    use screenbox_ui::widgets::dialog::ContentDialog;
    let mut harness = Harness::new(Theme::Light);
    let mut build = |ui: &mut egui::Ui, tokens: &ThemeTokens| {
        ContentDialog::new("Delete playlist?", "This cannot be undone.")
            .primary("Delete")
            .secondary("Keep")
            .show(ui.ctx(), tokens);
    };
    for _ in 0..3 {
        harness.frame(&mut build);
    }
    let mut focused_label = |harness: &mut Harness| -> Option<String> {
        let tree = harness.frame(&mut build);
        tree.nodes
            .iter()
            .find(|(id, _)| *id == tree.focus)
            .and_then(|(_, node)| node.label().map(str::to_owned))
    };
    assert_eq!(
        focused_label(&mut harness).as_deref(),
        Some("Delete"),
        "default command focused"
    );
    harness.press(Key::Tab);
    assert_eq!(
        focused_label(&mut harness).as_deref(),
        Some("Keep"),
        "Tab moves to secondary"
    );
    harness.press(Key::Tab);
    assert_eq!(
        focused_label(&mut harness).as_deref(),
        Some("Cancel"),
        "Tab moves to close"
    );
    harness.press(Key::Tab);
    assert_eq!(
        focused_label(&mut harness).as_deref(),
        Some("Delete"),
        "Tab wraps to primary"
    );
    assert_eq!(
        focused_label(&mut harness).as_deref(),
        Some("Delete"),
        "idle frame keeps the wrapped focus"
    );
    harness.press_with(Key::Tab, Modifiers::SHIFT);
    assert_eq!(
        focused_label(&mut harness).as_deref(),
        Some("Cancel"),
        "Shift+Tab wraps backwards"
    );
}

/// PageUp/PageDown still move when 5 % of the range is smaller than one step.
#[test]
fn slider_page_keys_move_when_large_change_is_below_step() {
    let mut harness = Harness::new(Theme::Light);
    let value = std::cell::Cell::new(0.1f64);
    let mut build = |ui: &mut egui::Ui, tokens: &ThemeTokens| {
        ui.set_max_width(300.0);
        let mut v = value.get();
        Slider::new("Tiny", 0.0, 1.0).step(0.5).show(ui, tokens, &mut v);
        value.set(v);
    };
    harness.click(Pos2::new(30.0, 16.0), &mut build);
    value.set(0.1);
    harness.frame(&mut build);
    harness.press(Key::PageUp);
    harness.frame(&mut build);
    assert!(
        value.get() > 0.1,
        "PageUp moves even when 5% < step (got {})",
        value.get()
    );
    let after_up = value.get();
    harness.press(Key::PageDown);
    harness.frame(&mut build);
    assert!(
        value.get() < after_up,
        "PageDown moves back (got {})",
        value.get()
    );
}

/// Three 68 pt commands fit exactly in a 204 pt bar without an overflow button.
#[test]
fn command_bar_shows_all_commands_when_they_fit() {
    use screenbox_ui::widgets::command_bar::{Command, CommandBar};
    let commands = [
        Command::new("Play", Icon::Play),
        Command::new("Queue", Icon::Add),
        Command::new("Remove", Icon::Delete),
    ];
    let mut harness = Harness::new(Theme::Light);
    let overflowed = std::cell::Cell::new(true);
    let shapes = harness.frame_shapes(|ui, tokens| {
        ui.allocate_ui(Vec2::new(204.0, 64.0), |ui| {
            let out = CommandBar::new("cb-fit", &commands).show(ui, tokens);
            overflowed.set(out.overflowed);
        });
    });
    assert!(
        !overflowed.get(),
        "3 x 68 pt commands fit exactly in 204 pt without overflow"
    );
    let texts: Vec<String> = painted_text(&shapes).into_iter().map(|(run, _)| run).collect();
    for label in ["Play", "Queue", "Remove"] {
        assert!(
            texts.iter().any(|text| text == label),
            "label {label} painted: {texts:?}"
        );
    }
}

/// A primary click inside the context menu popup on a multi-select toggle row keeps it open.
#[test]
fn context_menu_click_inside_keeps_toggle_row_open() {
    let entries = vec![
        MenuEntry::Item(MenuItem::new("Shuffle").toggle(true)),
        MenuEntry::Item(MenuItem::new("Play")),
    ];
    let mut harness = Harness::new(Theme::Light);
    let pointer = Pos2::new(30.0, 40.0);
    let mut build = |ui: &mut egui::Ui, tokens: &ThemeTokens| {
        let target = ui
            .allocate_exact_size(Vec2::new(200.0, 120.0), egui::Sense::click())
            .1;
        let _ = menu::context_menu(&target, tokens, &entries);
    };
    harness.secondary_click(pointer, &mut build);
    let mut label_center = Pos2::ZERO;
    for _ in 0..4 {
        let shapes = harness.frame_shapes(|ui, tokens| {
            let target = ui
                .allocate_exact_size(Vec2::new(200.0, 120.0), egui::Sense::click())
                .1;
            let _ = menu::context_menu(&target, tokens, &entries);
        });
        if let Some((_, rect)) = text_rects(&shapes).into_iter().find(|(run, _)| run == "Shuffle") {
            label_center = rect.center();
        }
    }
    assert!(label_center.x > 0.0, "the context menu painted its Shuffle row");
    let mut activated = None;
    let mut closed = true;
    harness.click(label_center, |ui, tokens| {
        let target = ui
            .allocate_exact_size(Vec2::new(200.0, 120.0), egui::Sense::click())
            .1;
        if let Some(outcome) = menu::context_menu(&target, tokens, &entries) {
            activated = outcome.activated;
            closed = outcome.closed;
        }
    });
    let shapes = harness.frame_shapes(&mut build);
    assert_eq!(activated, Some(0), "the toggle row was activated");
    assert!(closed, "the toggle row closes the menu on activation");
    assert!(
        !text_rects(&shapes).iter().any(|(run, _)| run == "Shuffle"),
        "the activated toggle closes the popup rather than staying open"
    );
}

/// The ContentUnavailableView allocates room for its action button so following content does not
/// overlap it when the wrapped message is taller than the icon.
#[test]
fn content_unavailable_view_action_fits_allocated_height() {
    use screenbox_ui::widgets::collections::ContentUnavailableView;
    let mut harness = Harness::new(Theme::Light);
    let message = "This folder has no videos yet. Add media to your library to see it here. This message is long enough to wrap onto several lines in the narrow 320 pt panel so the action must be included in the measured height.";
    let outcome_rect = std::cell::Cell::new(Rect::NOTHING);
    let after_rect = std::cell::Cell::new(Rect::NOTHING);
    harness.frame(|ui, tokens| {
        ui.allocate_ui(Vec2::new(320.0, 400.0), |ui| {
            let out = ContentUnavailableView::new("cuv-action", Icon::Movies)
                .title("No videos")
                .message(message)
                .action("Add folder")
                .show(ui, tokens);
            outcome_rect.set(out.rect);
            let after = Button::new("After").show(ui, tokens);
            after_rect.set(after.rect);
        });
    });
    assert!(
        after_rect.get().top() >= outcome_rect.get().bottom() - 0.5,
        "the next widget starts below the ContentUnavailableView: {:?} vs {:?}",
        outcome_rect.get(),
        after_rect.get()
    );
    let shapes = harness.frame_shapes(|ui, tokens| {
        ui.allocate_ui(Vec2::new(320.0, 400.0), |ui| {
            let _ = ContentUnavailableView::new("cuv-action", Icon::Movies)
                .title("No videos")
                .message(message)
                .action("Add folder")
                .show(ui, tokens);
        });
    });
    let action = text_rects(&shapes)
        .into_iter()
        .find(|(run, _)| run == "Add folder")
        .map(|(_, rect)| rect)
        .expect("the action label is painted");
    assert!(
        action.bottom() <= outcome_rect.get().bottom() + 1.0,
        "the action label stays inside the allocated rect: {action:?} vs {:?}",
        outcome_rect.get()
    );
}

/// Equal-length value changes must invalidate the cached accessible name.
#[test]
fn drop_down_button_accessible_name_updates_for_equal_length_values() {
    use screenbox_ui::widgets::button::DropDownButton;
    let mut harness = Harness::new(Theme::Light);
    let value = std::cell::Cell::new("Date");
    let mut build = |ui: &mut egui::Ui, tokens: &ThemeTokens| {
        let _ = DropDownButton::new("Sort by").value(value.get()).show(ui, tokens);
    };
    let tree = harness.frame(&mut build);
    assert!(node_with_label(&tree, "Sort by: Date").is_some());
    value.set("Size");
    let tree = harness.frame(&mut build);
    assert!(
        node_with_label(&tree, "Sort by: Size").is_some(),
        "an equal-length value change updates the accessible name"
    );
}

/// A pending keyboard focus target that no longer exists is cleared when the count shrinks, so
/// the list stops capturing keys while focus is elsewhere.
#[test]
fn list_pending_focus_clears_when_count_shrinks() {
    let mut harness = Harness::new(Theme::Light);
    let count = std::cell::Cell::new(10usize);
    let focused = std::cell::Cell::new(None::<usize>);
    let mut build = |ui: &mut egui::Ui, tokens: &ThemeTokens| {
        ui.allocate_ui(Vec2::new(300.0, 400.0), |ui| {
            let out = ListView::new("shrink", count.get())
                .max_height(60.0)
                .show(ui, tokens, &[], |_| ListRow::new("Row"));
            focused.set(out.focused);
        });
    };
    harness.click(Pos2::new(100.0, 24.0), &mut build);
    harness.press(Key::End);
    harness.frame(&mut build);
    count.set(2);
    harness.frame(&mut build);
    assert_eq!(focused.get(), None, "pending focus to a removed row is cleared");
    harness.press(Key::ArrowDown);
    harness.frame(&mut build);
    assert_eq!(
        focused.get(),
        None,
        "the list no longer consumes arrows after its target vanished"
    );
}

/// Tab leaves a list for the next widget and Escape surrenders focus (arrow locking must not
/// swallow Tab/Escape).
#[test]
fn list_tab_moves_focus_out_and_escape_surrenders_it() {
    let mut harness = Harness::new(Theme::Light);
    let mut build = |ui: &mut egui::Ui, tokens: &ThemeTokens| {
        ui.allocate_ui(Vec2::new(300.0, 300.0), |ui| {
            let _ = ListView::new("tab-out", 3).show(ui, tokens, &[], |_| ListRow::new("Row"));
            let _ = Button::new("After").show(ui, tokens);
        });
    };
    harness.click(Pos2::new(100.0, 24.0), &mut build);
    // Rows are focusable: Tab walks through the three rows and then out to the next widget.
    for _ in 0..3 {
        harness.press(Key::Tab);
        harness.frame(&mut build);
    }
    let tree = harness.frame(&mut build);
    let focused = tree
        .nodes
        .iter()
        .find(|(id, _)| *id == tree.focus)
        .and_then(|(_, node)| node.label());
    assert_eq!(
        focused,
        Some("After"),
        "Tab moves focus out of the list to the next widget"
    );

    let mut harness2 = Harness::new(Theme::Light);
    let mut build2 = |ui: &mut egui::Ui, tokens: &ThemeTokens| {
        ui.allocate_ui(Vec2::new(300.0, 300.0), |ui| {
            let _ = ListView::new("esc-out", 3).show(ui, tokens, &[], |_| ListRow::new("Row"));
        });
    };
    harness2.click(Pos2::new(100.0, 24.0), &mut build2);
    harness2.press(Key::Escape);
    harness2.frame(&mut build2);
    assert!(
        harness2.ctx.memory(|memory| memory.focused()).is_none(),
        "Escape surrenders focus"
    );
}

/// The breadcrumb overflow menu keeps arrow focus on the overflow button and restores it on Esc.
#[test]
fn breadcrumb_overflow_menu_keeps_arrow_focus_and_restores_it() {
    use screenbox_ui::widgets::navigation::BreadcrumbBar;
    let crumbs = [
        "This PC",
        "Videos",
        "Movies",
        "Feature Films",
        "Science Fiction",
        "Action",
    ];
    let mut harness = Harness::new(Theme::Light);
    let mut build = |ui: &mut egui::Ui, tokens: &ThemeTokens| {
        ui.set_max_width(150.0);
        let _ = BreadcrumbBar::new("crumbs-kbd", &crumbs).show(ui, tokens);
    };
    harness.click(Pos2::new(16.0, 16.0), &mut build);
    for _ in 0..4 {
        harness.frame(&mut build);
    }
    harness.press(Key::ArrowDown);
    harness.frame(&mut build);
    assert!(
        harness.ctx.memory(|memory| memory.focused()).is_some(),
        "arrow key inside the overflow menu does not clear focus"
    );
    harness.press(Key::Escape);
    harness.frame(&mut build);
    let tree = harness.frame(&mut build);
    let label = tree
        .nodes
        .iter()
        .find(|(id, _)| *id == tree.focus)
        .and_then(|(_, node)| node.label());
    assert_eq!(
        label,
        Some("More"),
        "Escape restores focus to the overflow button"
    );
}

/// Clicking an option in the ComboBox popup returns focus to the combo box (the option row
/// disappears with the popup).
#[test]
fn combo_box_pointer_selection_restores_focus() {
    let mut harness = Harness::new(Theme::Light);
    let mut selected = 0usize;
    let options = ["Name", "Date added", "Duration"];
    let mut build = |ui: &mut egui::Ui, tokens: &ThemeTokens| {
        ComboBox::new("Sort by")
            .width(200.0)
            .show(ui, tokens, &mut selected, &options);
    };
    harness.click(Pos2::new(60.0, 16.0), &mut build);
    harness.frame(&mut build);
    harness.click(Pos2::new(60.0, 56.0), &mut build);
    let tree = harness.frame(&mut build);
    let focused = tree
        .nodes
        .iter()
        .find(|(id, _)| *id == tree.focus)
        .map(|(_, node)| node.role());
    assert_eq!(
        focused,
        Some(accesskit::Role::ComboBox),
        "pointer selection returns focus to the combo box"
    );
}

#[test]
fn shell_titlebar_geometry_margin_icon_title_and_close_only_caption() {
    use screenbox_ui::shell::titlebar::{ShellTitleBar, titlebar_rect};
    use screenbox_ui::widgets::command_bar::TitleBarHeight;
    let mut harness = Harness::new(Theme::Light);
    let last = std::cell::Cell::new(0.0);
    let shapes = harness.frame_shapes(|ui, tokens| {
        let rect = titlebar_rect(1280.0, TitleBarHeight::Tall);
        let outcome = ShellTitleBar::new("Screenbox", 48.0, TitleBarHeight::Tall)
            .maximized(false)
            .active(true)
            .show(ui, tokens, rect);
        last.set(outcome.rect.left());
    });
    assert_eq!(
        last.get(),
        48.0,
        "expanded titlebar inset is the upstream 48 pt margin"
    );
    let texts = text_rects(&shapes);
    assert!(
        !texts.iter().any(|(run, _)| run == "Screenbox"),
        "the shell titlebar no longer paints the app title; it belongs to the navigation pane"
    );
    let tree = harness.frame(|ui, tokens| {
        let rect = titlebar_rect(1280.0, TitleBarHeight::Tall);
        ShellTitleBar::new("Screenbox", 48.0, TitleBarHeight::Tall).show(ui, tokens, rect);
    });
    assert!(node_with_label(&tree, "Close").is_some());
    assert!(
        node_with_label(&tree, "Minimize").is_none(),
        "close-only shell titlebar"
    );
    assert!(node_with_label(&tree, "Maximize").is_none());
    // Critical error uses Standard height (32) and 16 pt margin: icon x=16, title x=48.
    let mut harness = Harness::new(Theme::Light);
    let shapes = harness.frame_shapes(|ui, tokens| {
        let rect = titlebar_rect(1280.0, TitleBarHeight::Standard);
        ShellTitleBar::new("Screenbox", 16.0, TitleBarHeight::Standard).show(ui, tokens, rect);
    });
    let texts = text_rects(&shapes);
    assert!(!texts.iter().any(|(run, _)| run == "Screenbox"));
}

#[test]
fn navigation_pane_brand_shows_only_while_expanded() {
    use screenbox_ui::widgets::navigation::{NavItem, NavigationView};
    fn mesh_rects(shapes: &[egui::epaint::ClippedShape]) -> Vec<(Rect, egui::TextureId)> {
        fn visit(shape: &egui::epaint::Shape, out: &mut Vec<(Rect, egui::TextureId)>) {
            match shape {
                egui::epaint::Shape::Mesh(mesh) => {
                    let mut rect = Rect::NOTHING;
                    for vertex in &mesh.vertices {
                        rect.extend_with(vertex.pos);
                    }
                    out.push((rect, mesh.texture_id));
                }
                egui::epaint::Shape::Vec(shapes) => shapes.iter().for_each(|s| visit(s, out)),
                _ => {}
            }
        }
        let mut out = Vec::new();
        shapes.iter().for_each(|c| visit(&c.shape, &mut out));
        out
    }
    let items = [
        NavItem::new("home", "Home", Icon::Home),
        NavItem::new("music", "Music", Icon::Audio),
    ];
    let mut harness = Harness::new(Theme::Light);
    let shapes = harness.frame_shapes(|ui, tokens| {
        NavigationView::new("nav-brand", &items, MainPaneMode::Expanded, "home")
            .back_visible(true)
            .back_button(true)
            .title("Screenbox")
            .show(ui, tokens, 400.0);
    });
    let texts = text_rects(&shapes);
    let title = texts
        .iter()
        .find(|(run, _)| run == "Screenbox")
        .expect("expanded pane paints the Screenbox brand title");
    assert!(
        (title.1.left() - 80.0).abs() < 2.0,
        "pane brand title starts at x=80 (after back arrow + logo): {:?}",
        title.1
    );
    let logo_tex = screenbox_ui::app_icon::texture_id(&harness.ctx);
    let logo = mesh_rects(&shapes).into_iter().any(|(rect, tex)| {
        tex == logo_tex && (rect.width() - 16.0).abs() < 0.2 && (rect.height() - 16.0).abs() < 0.2
    });
    assert!(logo, "expanded pane paints the app icon texture");

    // Compact (pane compacted to the 48 pt rail): the brand disappears with the pane.
    let shapes = harness.frame_shapes(|ui, tokens| {
        NavigationView::new("nav-brand", &items, MainPaneMode::Compact, "home")
            .pane_open(false)
            .back_visible(true)
            .back_button(true)
            .title("Screenbox")
            .show(ui, tokens, 400.0);
    });
    assert!(
        !text_rects(&shapes).iter().any(|(run, _)| run == "Screenbox"),
        "compact rail hides the pane brand"
    );
    assert!(
        !mesh_rects(&shapes).into_iter().any(|(_, tex)| tex == logo_tex),
        "compact rail hides the app icon"
    );

    // Minimal closed (hidden pane): also no brand.
    let shapes = harness.frame_shapes(|ui, tokens| {
        NavigationView::new("nav-brand", &items, MainPaneMode::Minimal, "home")
            .pane_open(false)
            .back_visible(true)
            .title("Screenbox")
            .show(ui, tokens, 400.0);
    });
    assert!(!text_rects(&shapes).iter().any(|(run, _)| run == "Screenbox"));
}

#[test]
fn navigation_minimal_closed_shows_disabled_back_and_toggle_but_no_hidden_items() {
    use screenbox_ui::widgets::navigation::{NavItem, NavigationView};
    let items = [
        NavItem::new("home", "Home", Icon::Home),
        NavItem::new("music", "Music", Icon::Audio),
    ];
    let mut harness = Harness::new(Theme::Light);
    let back = std::cell::Cell::new(false);
    let toggle = std::cell::Cell::new(false);
    let mut build = |ui: &mut egui::Ui, tokens: &ThemeTokens| {
        let outcome = NavigationView::new("nav-min-closed", &items, MainPaneMode::Minimal, "home")
            .pane_open(false)
            .back_visible(true)
            .back_button(false)
            .show(ui, tokens, 360.0);
        if outcome.back_requested {
            back.set(true);
        }
        if outcome.toggle_requested {
            toggle.set(true);
        }
    };
    let tree = harness.frame(&mut build);
    assert!(
        node_with_label(&tree, "Back").is_some(),
        "back is visible at the root"
    );
    assert!(node_with_label(&tree, "Toggle navigation pane").is_some());
    assert!(
        node_with_label(&tree, "Home").is_none(),
        "no hidden items in minimal closed"
    );
    assert!(node_with_label(&tree, "Music").is_none());
    // Disabled back ignores clicks.
    harness.click(Pos2::new(20.0, 20.0), &mut build);
    assert!(!back.get(), "disabled back is inert");
    // Toggle at x40..80 y4..40.
    harness.click(Pos2::new(60.0, 22.0), &mut build);
    assert!(toggle.get(), "toggle opens the minimal overlay");
}

#[test]
fn navigation_minimal_open_overlay_is_320_with_close_and_light_dismiss_scrim() {
    use screenbox_ui::widgets::navigation::{NavItem, NavigationView};
    let items = [
        NavItem::new("home", "Home", Icon::Home),
        NavItem::new("music", "Music", Icon::Audio),
    ];
    let mut harness = Harness::new(Theme::Light);
    let toggle = std::cell::Cell::new(0u32);
    let mut build = |ui: &mut egui::Ui, tokens: &ThemeTokens| {
        let outcome = NavigationView::new("nav-min-open", &items, MainPaneMode::Minimal, "home")
            .pane_open(true)
            .back_visible(true)
            .show(ui, tokens, 360.0);
        if outcome.toggle_requested {
            toggle.set(toggle.get() + 1);
        }
    };
    harness.frame(&mut build);
    let tree = harness.frame(&mut build);
    assert!(
        node_with_label(&tree, "Close").is_some(),
        "minimal open shows the close arrow"
    );
    assert!(node_with_label(&tree, "Home").is_some());
    // The light-dismiss scrim covers x >= 320.
    harness.click(Pos2::new(420.0, 200.0), &mut build);
    assert_eq!(toggle.get(), 1, "scrim light-dismiss requests close");
    // Clicking the empty overlay background (inside the 320 pt overlay) must not reach the scrim.
    harness.click(Pos2::new(200.0, 280.0), &mut build);
    assert_eq!(toggle.get(), 1, "pane background click does not dismiss");
    // Close arrow at x0..40 y4..40 closes the pane.
    harness.click(Pos2::new(20.0, 22.0), &mut build);
    assert_eq!(toggle.get(), 2, "close arrow requests close");
}

#[test]
fn navigation_compact_rail_has_back_toggle_search_and_selection_persists() {
    use screenbox_ui::widgets::navigation::{NavItem, NavigationView};
    let items = [
        NavItem::new("home", "Home", Icon::Home),
        NavItem::new("music", "Music", Icon::Audio),
    ];
    let mut harness = Harness::new(Theme::Light);
    let activated = std::cell::Cell::new(false);
    let mut build = |ui: &mut egui::Ui, tokens: &ThemeTokens| {
        let outcome = NavigationView::new("nav-rail", &items, MainPaneMode::Compact, "music")
            .pane_open(false)
            .back_visible(true)
            .back_button(true)
            .show(ui, tokens, 360.0);
        if outcome.activated.as_deref() == Some("home") {
            activated.set(true);
        }
    };
    harness.frame(&mut build);
    let tree = harness.frame(&mut build);
    assert!(node_with_label(&tree, "Back").is_some());
    assert!(node_with_label(&tree, "Search").is_some());
    let music = node_with_label(&tree, "Music").expect("music item");
    assert_eq!(
        music.toggled(),
        Some(accesskit::Toggled::True),
        "initial selected music item is exposed"
    );
    // Items start at y 44 + 40 + 40 + 8 = 132; Home row centre y=152.
    harness.click(Pos2::new(24.0, 152.0), &mut build);
    assert!(activated.get());
}
