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
use screenbox_ui::theme::{SystemAppearance, Theme, ThemeTokens};
use screenbox_ui::tokens::MotionPreferences;
use screenbox_ui::widgets::button::{Button, ToggleButton};
use screenbox_ui::widgets::collections::{
    GridLayout, GridView, GroupedListView, ListRow, ListView, SelectionMode,
};
use screenbox_ui::widgets::dialog::Flyout;
use screenbox_ui::widgets::feedback::{ProgressBar, ProgressRing};
use screenbox_ui::widgets::input::{AutoSuggestBox, PasswordBox, SearchBox, Suggestion, TextBox};
use screenbox_ui::widgets::menu::{self, MenuEntry, MenuItem};
use screenbox_ui::widgets::selection::{CheckBox, ComboBox, RadioButton, Slider, ToggleSwitch};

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
    assert!(labels_for(&tree, accesskit::Role::TextInput).contains(&"Title".to_owned()));
    assert!(labels_for(&tree, accesskit::Role::PasswordInput).contains(&"Password".to_owned()));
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
    assert_eq!(combo_node.numeric_value(), Some(0.0));

    // Text values and placeholders are exposed.
    let title = node_with_label(&tree, "Title").expect("text node");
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
    assert!((value - 56.0).abs() < 0.01, "Up adds 5 %, got {value}");
    harness.press(Key::ArrowDown);
    harness.frame(|ui, tokens| {
        Slider::new("Volume", 0.0, 100.0)
            .step(1.0)
            .show(ui, tokens, &mut value);
    });
    assert!((value - 51.0).abs() < 0.01, "Down removes 5 %, got {value}");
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
fn indeterminate_progress_is_static_under_reduced_motion() {
    let ctx = Context::default();
    screenbox_ui::fonts::install(&ctx);
    screenbox_ui::typography::apply_text_styles(&ctx);
    let tokens = ThemeTokens::resolve(
        Theme::Light,
        SystemAppearance {
            motion: MotionPreferences {
                reduce_motion: true,
                animations_enabled: true,
            },
            ..SystemAppearance::default()
        },
    );
    let run = |time: f64| {
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(640.0, 240.0))),
            time: Some(time),
            ..RawInput::default()
        };
        let output = ctx.run_ui(input, |ui| {
            ProgressBar::indeterminate().width(200.0).show(ui, &tokens);
            ProgressRing::new(24.0).show(ui, &tokens);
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
    // Let the startup repaint settle (egui schedules an immediate follow-up pass per request).
    for step in 0..4 {
        let _ = run(f64::from(step) * 0.1);
    }
    let (repaint_a, shapes_a) = run(10.0);
    let (repaint_b, shapes_b) = run(11.0);
    assert_eq!(
        repaint_a,
        std::time::Duration::MAX,
        "reduced motion must not repaint"
    );
    assert_eq!(
        repaint_b,
        std::time::Duration::MAX,
        "reduced motion must not keep repainting"
    );
    assert_eq!(shapes_a, shapes_b, "the static frame is identical over time");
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
    let node = node_with_label(&tree, "Title").expect("text node");
    assert_eq!(node.value(), Some("initial!"));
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
    let node = node_with_label(&tree, "Password").expect("password node");
    assert_eq!(node.role(), accesskit::Role::PasswordInput);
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
