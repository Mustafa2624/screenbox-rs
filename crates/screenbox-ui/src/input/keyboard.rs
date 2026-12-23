//! Keyboard keys, modifiers, Linux physical-key mapping and hotkey display formatting.
//!
//! Upstream (`Screenbox/Helpers/KeyboardAcceleratorHelper.cs`, `Extensions/AcceleratorService.cs`):
//! - Windows order of modifiers in a display name: `Ctrl`, `Alt`, `Windows`, `Shift`.
//! - OEM keys `=`/`+`, `,`/`<`, `-`/`_`, `.`/`>` are physical keys (`0xBB..0xBE`) so the shortcut works
//!   regardless of the active layout; on Linux these are the evdev codes for `=`, `,`, `-`, `.`.
//! - Numpad keys are distinct from the top-row digits (`Numpad0..9` vs `Number0..9`).
//! - Keys are displayed with the `KeyboardResources.resw` names (`Esc`, `Space`, `PageUp`, `Num 0`, …).

use crate::icons::Icon;
use screenbox_i18n::{Key as I18nKey, lookup};

/// Modifier keys. `windows` is kept for display parity with Windows shortcuts; Linux has no
/// Windows key in any upstream accelerator, but the formatter keeps the hook.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct KeyModifiers {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub windows: bool,
}

impl KeyModifiers {
    /// No modifiers.
    pub const NONE: Self = Self {
        ctrl: false,
        alt: false,
        shift: false,
        windows: false,
    };
    /// Ctrl.
    pub const CTRL: Self = Self {
        ctrl: true,
        ..Self::NONE
    };
    /// Alt (Windows `Menu`).
    pub const ALT: Self = Self {
        alt: true,
        ..Self::NONE
    };
    /// Shift.
    pub const SHIFT: Self = Self {
        shift: true,
        ..Self::NONE
    };

    /// Builds modifiers.
    #[must_use]
    pub const fn new(ctrl: bool, alt: bool, shift: bool, windows: bool) -> Self {
        Self {
            ctrl,
            alt,
            shift,
            windows,
        }
    }

    /// Whether any modifier is held.
    #[must_use]
    pub const fn any(self) -> bool {
        self.ctrl || self.alt || self.shift || self.windows
    }

    /// Parses upstream XAML `Modifiers="Control,Shift"` (empty or `None` = no modifiers).
    #[must_use]
    pub fn from_xaml(text: &str) -> Self {
        let mut modifiers = Self::NONE;
        for part in text.split(',') {
            match part.trim() {
                "Control" | "Ctrl" => modifiers.ctrl = true,
                "Menu" | "Alt" => modifiers.alt = true,
                "Shift" => modifiers.shift = true,
                "Windows" => modifiers.windows = true,
                _ => {}
            }
        }
        modifiers
    }

    /// Windows tooltip order: `Ctrl`, `Alt`, `Windows`, `Shift` joined by the localized separator.
    #[must_use]
    pub fn display(self) -> String {
        let separator = lookup(I18nKey::KeyboardAcceleratorValueSeparator);
        let mut parts: Vec<&str> = Vec::with_capacity(4);
        if self.ctrl {
            parts.push(lookup(I18nKey::VirtualKeyModifiersControl));
        }
        if self.alt {
            parts.push(lookup(I18nKey::VirtualKeyModifiersMenu));
        }
        if self.windows {
            parts.push(lookup(I18nKey::VirtualKeyModifiersWindows));
        }
        if self.shift {
            parts.push(lookup(I18nKey::VirtualKeyModifiersShift));
        }
        parts.join(separator)
    }
}

/// Physical key codes matching the upstream Windows `VirtualKey` names we use.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum KeyCode {
    /// A letter key (uppercase `A`..=`Z`).
    Letter(char),
    /// A top-row digit (`0`..=`9`, Windows `Number0..9`).
    Digit(u8),
    /// A function key (`F1`..=`F24`).
    Function(u8),
    /// A numpad digit (`0`..=`9`, Windows `NumberPad0..9`).
    Numpad(u8),
    /// Physical `=`/`+` key (Windows `OemPlus` 0xBB).
    OemPlus,
    /// Physical `,`/`<` key (Windows `OemComma` 0xBC).
    OemComma,
    /// Physical `-`/`_` key (Windows `OemMinus` 0xBD).
    OemMinus,
    /// Physical `.`/`>` key (Windows `OemPeriod` 0xBE).
    OemPeriod,
    /// Numpad `+` (Windows `Add`).
    Add,
    /// Numpad `-` (Windows `Subtract`).
    Subtract,
    /// `PageUp`.
    PageUp,
    /// `PageDown`.
    PageDown,
    /// `Home`.
    Home,
    /// `End`.
    End,
    /// Left arrow.
    Left,
    /// Up arrow.
    Up,
    /// Right arrow.
    Right,
    /// Down arrow.
    Down,
    /// Space.
    Space,
    /// Enter/Return.
    Enter,
    /// Escape.
    Escape,
    /// Tab.
    Tab,
    /// Delete.
    Delete,
    /// Mouse back button (`XButton1`).
    MouseXButton1,
    /// Gamepad X (bottom face button / play-pause).
    GamepadX,
    /// Gamepad Y (top face button).
    GamepadY,
    /// Gamepad B (right face button).
    GamepadB,
    /// Gamepad View button.
    GamepadView,
    /// Gamepad Menu button.
    GamepadMenu,
    /// Left shoulder button.
    GamepadLeftShoulder,
    /// Right shoulder button.
    GamepadRightShoulder,
    /// Left trigger.
    GamepadLeftTrigger,
    /// Right trigger.
    GamepadRightTrigger,
    /// Right thumbstick moved left.
    GamepadRightThumbstickLeft,
    /// Right thumbstick moved right.
    GamepadRightThumbstickRight,
    /// Right thumbstick moved up.
    GamepadRightThumbstickUp,
    /// Right thumbstick moved down.
    GamepadRightThumbstickDown,
}

impl KeyCode {
    /// Parses an upstream XAML `Key` attribute, including the `{x:Bind helpers:KeyboardAcceleratorHelper.OemX}`
    /// OEM constants used by `PlayerPage.xaml`.
    #[must_use]
    pub fn from_xaml(name: &str) -> Option<Self> {
        let name = name.trim();
        if let Some(oem) = name
            .strip_prefix("{x:Bind helpers:KeyboardAcceleratorHelper.")
            .and_then(|rest| rest.strip_suffix('}'))
        {
            return match oem {
                "OemPlus" => Some(Self::OemPlus),
                "OemComma" => Some(Self::OemComma),
                "OemMinus" => Some(Self::OemMinus),
                "OemPeriod" => Some(Self::OemPeriod),
                _ => None,
            };
        }
        if let Some(rest) = name.strip_prefix("NumberPad")
            && let Ok(digit) = rest.parse::<u8>()
        {
            return (digit <= 9).then_some(Self::Numpad(digit));
        }
        if let Some(rest) = name.strip_prefix("Number")
            && let Ok(digit) = rest.parse::<u8>()
        {
            return (digit <= 9).then_some(Self::Digit(digit));
        }
        if let Some(rest) = name.strip_prefix('F')
            && let Ok(number) = rest.parse::<u8>()
        {
            return (1..=24).contains(&number).then_some(Self::Function(number));
        }
        if name.len() == 1 {
            let ch = name.chars().next()?;
            if ch.is_ascii_alphabetic() {
                return Some(Self::Letter(ch.to_ascii_uppercase()));
            }
            if ch.is_ascii_digit() {
                return ch.to_digit(10).map(|digit| Self::Digit(digit as u8));
            }
        }
        match name {
            "OemPlus" => Some(Self::OemPlus),
            "OemComma" => Some(Self::OemComma),
            "OemMinus" => Some(Self::OemMinus),
            "OemPeriod" => Some(Self::OemPeriod),
            "Add" => Some(Self::Add),
            "Subtract" => Some(Self::Subtract),
            "PageUp" => Some(Self::PageUp),
            "PageDown" => Some(Self::PageDown),
            "Home" => Some(Self::Home),
            "End" => Some(Self::End),
            "Left" => Some(Self::Left),
            "Up" => Some(Self::Up),
            "Right" => Some(Self::Right),
            "Down" => Some(Self::Down),
            "Space" => Some(Self::Space),
            "Enter" | "Return" => Some(Self::Enter),
            "Escape" | "Esc" => Some(Self::Escape),
            "Tab" => Some(Self::Tab),
            "Delete" => Some(Self::Delete),
            "XButton1" => Some(Self::MouseXButton1),
            "GamepadX" => Some(Self::GamepadX),
            "GamepadY" => Some(Self::GamepadY),
            "GamepadB" => Some(Self::GamepadB),
            "GamepadView" => Some(Self::GamepadView),
            "GamepadMenu" => Some(Self::GamepadMenu),
            "GamepadLeftShoulder" => Some(Self::GamepadLeftShoulder),
            "GamepadRightShoulder" => Some(Self::GamepadRightShoulder),
            "GamepadLeftTrigger" => Some(Self::GamepadLeftTrigger),
            "GamepadRightTrigger" => Some(Self::GamepadRightTrigger),
            "GamepadRightThumbstickLeft" => Some(Self::GamepadRightThumbstickLeft),
            "GamepadRightThumbstickRight" => Some(Self::GamepadRightThumbstickRight),
            "GamepadRightThumbstickUp" => Some(Self::GamepadRightThumbstickUp),
            "GamepadRightThumbstickDown" => Some(Self::GamepadRightThumbstickDown),
            _ => None,
        }
    }

    /// Maps a Linux evdev key code (physical key, layout-independent) to a key code.
    ///
    /// `KEY_EQUAL`/`KEY_MINUS`/`KEY_COMMA`/`KEY_DOT` map to the Windows OEM keys so `Ctrl+=`,
    /// `Shift+.`, etc. work on any layout; numpad keys stay distinct from top-row digits.
    #[must_use]
    pub const fn from_evdev(code: u32) -> Option<Self> {
        Some(match code {
            2 => Self::Digit(1),
            3 => Self::Digit(2),
            4 => Self::Digit(3),
            5 => Self::Digit(4),
            6 => Self::Digit(5),
            7 => Self::Digit(6),
            8 => Self::Digit(7),
            9 => Self::Digit(8),
            10 => Self::Digit(9),
            11 => Self::Digit(0),
            12 => Self::OemMinus,
            13 => Self::OemPlus,
            16 => Self::Letter('Q'),
            17 => Self::Letter('W'),
            18 => Self::Letter('E'),
            19 => Self::Letter('R'),
            20 => Self::Letter('T'),
            21 => Self::Letter('Y'),
            22 => Self::Letter('U'),
            23 => Self::Letter('I'),
            24 => Self::Letter('O'),
            25 => Self::Letter('P'),
            28 => Self::Enter,
            30 => Self::Letter('A'),
            31 => Self::Letter('S'),
            32 => Self::Letter('D'),
            33 => Self::Letter('F'),
            34 => Self::Letter('G'),
            35 => Self::Letter('H'),
            36 => Self::Letter('J'),
            37 => Self::Letter('K'),
            38 => Self::Letter('L'),
            44 => Self::Letter('Z'),
            45 => Self::Letter('X'),
            46 => Self::Letter('C'),
            47 => Self::Letter('V'),
            48 => Self::Letter('B'),
            49 => Self::Letter('N'),
            50 => Self::Letter('M'),
            51 => Self::OemComma,
            52 => Self::OemPeriod,
            57 => Self::Space,
            59 => Self::Function(1),
            60 => Self::Function(2),
            61 => Self::Function(3),
            62 => Self::Function(4),
            63 => Self::Function(5),
            64 => Self::Function(6),
            65 => Self::Function(7),
            66 => Self::Function(8),
            67 => Self::Function(9),
            68 => Self::Function(10),
            71 => Self::Numpad(7),
            72 => Self::Numpad(8),
            73 => Self::Numpad(9),
            74 => Self::Subtract,
            75 => Self::Numpad(4),
            76 => Self::Numpad(5),
            77 => Self::Numpad(6),
            78 => Self::Add,
            79 => Self::Numpad(1),
            80 => Self::Numpad(2),
            81 => Self::Numpad(3),
            82 => Self::Numpad(0),
            87 => Self::Function(11),
            88 => Self::Function(12),
            96 => Self::Enter,
            102 => Self::Home,
            103 => Self::Up,
            104 => Self::PageUp,
            105 => Self::Left,
            106 => Self::Right,
            107 => Self::End,
            108 => Self::Down,
            109 => Self::PageDown,
            111 => Self::Delete,
            183 => Self::Function(13),
            184 => Self::Function(14),
            185 => Self::Function(15),
            186 => Self::Function(16),
            187 => Self::Function(17),
            188 => Self::Function(18),
            189 => Self::Function(19),
            190 => Self::Function(20),
            191 => Self::Function(21),
            192 => Self::Function(22),
            193 => Self::Function(23),
            194 => Self::Function(24),
            _ => return None,
        })
    }

    /// Maps an egui key (used by the inspector/tests) to a physical key code.
    #[must_use]
    pub fn from_egui(key: egui::Key) -> Option<Self> {
        use egui::Key;
        Some(match key {
            Key::A => Self::Letter('A'),
            Key::B => Self::Letter('B'),
            Key::C => Self::Letter('C'),
            Key::D => Self::Letter('D'),
            Key::E => Self::Letter('E'),
            Key::F => Self::Letter('F'),
            Key::G => Self::Letter('G'),
            Key::H => Self::Letter('H'),
            Key::I => Self::Letter('I'),
            Key::J => Self::Letter('J'),
            Key::K => Self::Letter('K'),
            Key::L => Self::Letter('L'),
            Key::M => Self::Letter('M'),
            Key::N => Self::Letter('N'),
            Key::O => Self::Letter('O'),
            Key::P => Self::Letter('P'),
            Key::Q => Self::Letter('Q'),
            Key::R => Self::Letter('R'),
            Key::S => Self::Letter('S'),
            Key::T => Self::Letter('T'),
            Key::U => Self::Letter('U'),
            Key::V => Self::Letter('V'),
            Key::W => Self::Letter('W'),
            Key::X => Self::Letter('X'),
            Key::Y => Self::Letter('Y'),
            Key::Z => Self::Letter('Z'),
            Key::Num0 => Self::Digit(0),
            Key::Num1 => Self::Digit(1),
            Key::Num2 => Self::Digit(2),
            Key::Num3 => Self::Digit(3),
            Key::Num4 => Self::Digit(4),
            Key::Num5 => Self::Digit(5),
            Key::Num6 => Self::Digit(6),
            Key::Num7 => Self::Digit(7),
            Key::Num8 => Self::Digit(8),
            Key::Num9 => Self::Digit(9),
            Key::F1 => Self::Function(1),
            Key::F2 => Self::Function(2),
            Key::F3 => Self::Function(3),
            Key::F4 => Self::Function(4),
            Key::F5 => Self::Function(5),
            Key::F6 => Self::Function(6),
            Key::F7 => Self::Function(7),
            Key::F8 => Self::Function(8),
            Key::F9 => Self::Function(9),
            Key::F10 => Self::Function(10),
            Key::F11 => Self::Function(11),
            Key::F12 => Self::Function(12),
            Key::PageUp => Self::PageUp,
            Key::PageDown => Self::PageDown,
            Key::Home => Self::Home,
            Key::End => Self::End,
            Key::ArrowLeft => Self::Left,
            Key::ArrowUp => Self::Up,
            Key::ArrowRight => Self::Right,
            Key::ArrowDown => Self::Down,
            Key::Space => Self::Space,
            Key::Enter => Self::Enter,
            Key::Escape => Self::Escape,
            Key::Tab => Self::Tab,
            Key::Delete => Self::Delete,
            Key::Plus | Key::Equals => Self::OemPlus,
            Key::Minus => Self::OemMinus,
            Key::Comma => Self::OemComma,
            Key::Period => Self::OemPeriod,
            _ => return None,
        })
    }

    /// Maps an egui key to a key code while preserving the physical OEM/numpad distinction when the
    /// backend reports it (`Key::Plus` / `Key::NumPad*` are distinct from top-row keys).
    ///
    /// egui's `Key` does not carry the `<`/`>` shifted OEM identity, so callers with winit physical
    /// keycodes should use [`Self::from_evdev`] instead; this helper is for egui-driven tests and
    /// the inspector path.
    #[must_use]
    pub fn from_egui_with_physical(key: egui::Key, raw_key: Option<u32>) -> Option<Self> {
        raw_key
            .and_then(Self::from_evdev)
            .or_else(|| Self::from_egui(key))
    }

    /// Display name matching `KeyboardAcceleratorHelper.ToDisplayName(VirtualKey)`.
    #[must_use]
    pub fn display(self) -> String {
        match self {
            Self::Letter(ch) => ch.to_string(),
            Self::Digit(digit) => digit.to_string(),
            Self::Function(number) => format!("F{number}"),
            Self::Numpad(digit) => lookup(numpad_key(digit)).to_owned(),
            Self::OemPlus => "=".to_owned(),
            Self::OemMinus => "-".to_owned(),
            Self::OemComma => ",".to_owned(),
            Self::OemPeriod => ".".to_owned(),
            Self::Add => "+".to_owned(),
            Self::Subtract => "-".to_owned(),
            Self::PageUp => lookup(I18nKey::VirtualKeyPageUp).to_owned(),
            Self::PageDown => lookup(I18nKey::VirtualKeyPageDown).to_owned(),
            Self::Home => lookup(I18nKey::VirtualKeyHome).to_owned(),
            Self::End => lookup(I18nKey::VirtualKeyEnd).to_owned(),
            Self::Left => lookup(I18nKey::VirtualKeyLeft).to_owned(),
            Self::Up => lookup(I18nKey::VirtualKeyUp).to_owned(),
            Self::Right => lookup(I18nKey::VirtualKeyRight).to_owned(),
            Self::Down => lookup(I18nKey::VirtualKeyDown).to_owned(),
            Self::Space => lookup(I18nKey::VirtualKeySpace).to_owned(),
            Self::Enter => lookup(I18nKey::VirtualKeyEnter).to_owned(),
            Self::Escape => lookup(I18nKey::VirtualKeyEscape).to_owned(),
            Self::Tab => lookup(I18nKey::VirtualKeyTab).to_owned(),
            Self::Delete => lookup(I18nKey::VirtualKeyDelete).to_owned(),
            Self::MouseXButton1 => lookup(I18nKey::VirtualKeyXButton1).to_owned(),
            Self::GamepadX => "Gamepad X".to_owned(),
            Self::GamepadY => "Gamepad Y".to_owned(),
            Self::GamepadB => "Gamepad B".to_owned(),
            Self::GamepadView => "Gamepad View".to_owned(),
            Self::GamepadMenu => "Gamepad Menu".to_owned(),
            Self::GamepadLeftShoulder => "LB".to_owned(),
            Self::GamepadRightShoulder => "RB".to_owned(),
            Self::GamepadLeftTrigger => "LT".to_owned(),
            Self::GamepadRightTrigger => "RT".to_owned(),
            Self::GamepadRightThumbstickLeft => "RStick Left".to_owned(),
            Self::GamepadRightThumbstickRight => "RStick Right".to_owned(),
            Self::GamepadRightThumbstickUp => "RStick Up".to_owned(),
            Self::GamepadRightThumbstickDown => "RStick Down".to_owned(),
        }
    }

    /// Whether this key is a function key or a non-character key that may survive a focused text
    /// input (Ctrl/Alt accelerators are checked via modifiers; the plan keeps Ctrl/Alt/function
    /// shortcuts alive while a text field is focused unless a dialog/menu/IME owns the keyboard).
    #[must_use]
    pub const fn is_function(self) -> bool {
        matches!(self, Self::Function(_))
    }

    /// Whether this is a bare character/editing key that a focused text input owns.
    #[must_use]
    pub const fn is_bare_text_key(self) -> bool {
        matches!(
            self,
            Self::Letter(_)
                | Self::Digit(_)
                | Self::Numpad(_)
                | Self::OemPlus
                | Self::OemComma
                | Self::OemMinus
                | Self::OemPeriod
                | Self::Add
                | Self::Subtract
                | Self::Space
                | Self::Enter
                | Self::Tab
                | Self::Left
                | Self::Right
                | Self::Up
                | Self::Down
                | Self::Home
                | Self::End
                | Self::PageUp
                | Self::PageDown
        )
    }
}

const fn numpad_key(digit: u8) -> I18nKey {
    match digit {
        0 => I18nKey::VirtualKeyNumberPad0,
        1 => I18nKey::VirtualKeyNumberPad1,
        2 => I18nKey::VirtualKeyNumberPad2,
        3 => I18nKey::VirtualKeyNumberPad3,
        4 => I18nKey::VirtualKeyNumberPad4,
        5 => I18nKey::VirtualKeyNumberPad5,
        6 => I18nKey::VirtualKeyNumberPad6,
        7 => I18nKey::VirtualKeyNumberPad7,
        8 => I18nKey::VirtualKeyNumberPad8,
        _ => I18nKey::VirtualKeyNumberPad9,
    }
}

/// Formats an accelerator chord as `KeyboardAcceleratorHelper.ToDisplayName` does.
#[must_use]
pub fn format_chord(modifiers: KeyModifiers, key: KeyCode) -> String {
    let separator = lookup(I18nKey::KeyboardAcceleratorValueSeparator);
    let key_text = key.display();
    let mut parts: Vec<String> = Vec::with_capacity(5);
    if modifiers.ctrl {
        parts.push(lookup(I18nKey::VirtualKeyModifiersControl).to_owned());
    }
    if modifiers.alt {
        parts.push(lookup(I18nKey::VirtualKeyModifiersMenu).to_owned());
    }
    if modifiers.windows {
        parts.push(lookup(I18nKey::VirtualKeyModifiersWindows).to_owned());
    }
    if modifiers.shift {
        parts.push(lookup(I18nKey::VirtualKeyModifiersShift).to_owned());
    }
    // Avoid adding the key if it is already represented as a modifier.
    if !key_text.is_empty() && !parts.iter().any(|part| part == &key_text) {
        parts.push(key_text);
    }
    parts.join(separator)
}

/// Formats a tooltip with the first enabled accelerator (`AcceleratorService.OnToolTipPropertyChanged`).
///
/// Returns `label (accelerator)` when `accelerator` is `Some`, otherwise just `label` (no keyboard
/// present or no enabled accelerator). The Hebrew RTL embedding hook is kept for parity though the
/// port ships English only.
#[must_use]
pub fn format_tooltip(label: &str, accelerator: Option<&str>, keyboard_present: bool) -> String {
    match (keyboard_present, accelerator) {
        (true, Some(text)) if !text.is_empty() => format!("{label} ({text})"),
        _ => label.to_owned(),
    }
}

/// Icon used for an OSD badge from `GlyphConverter.ToOsdBadgeGlyph` (the register glyphs).
///
/// The mapping is binding for P7-B11: Play E768, Pause E769, Rewind/FastForward OSD ChevronLeftMed
/// E973 / ChevronRightMed E974, Next E893, Previous E892, Volume E992–E995, Mute E74F, RateUp
/// E628, RateDown E627.
#[must_use]
pub const fn osd_volume_icon(volume: i32, max_volume: i32) -> Icon {
    if volume <= 0 {
        Icon::Mute
    } else {
        // Four speaker levels across 0..=100 (boost region >100 keeps the loudest glyph).
        let positive = if volume < 0 { 0 } else { volume };
        let max = if max_volume < 1 { 1 } else { max_volume };
        let level = (positive * 4 + max - 1) / max;
        match level {
            0 => Icon::Mute,
            1 => Icon::Volume0,
            2 => Icon::Volume1,
            3 => Icon::Volume2,
            _ => Icon::Volume3,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn xaml_keys_parse_including_oem_and_numpad() {
        assert_eq!(KeyCode::from_xaml("O"), Some(KeyCode::Letter('O')));
        assert_eq!(KeyCode::from_xaml("Number1"), Some(KeyCode::Digit(1)));
        assert_eq!(KeyCode::from_xaml("NumberPad0"), Some(KeyCode::Numpad(0)));
        assert_eq!(KeyCode::from_xaml("F11"), Some(KeyCode::Function(11)));
        assert_eq!(
            KeyCode::from_xaml("{x:Bind helpers:KeyboardAcceleratorHelper.OemPlus}"),
            Some(KeyCode::OemPlus)
        );
        assert_eq!(
            KeyCode::from_xaml("{x:Bind helpers:KeyboardAcceleratorHelper.OemMinus}"),
            Some(KeyCode::OemMinus)
        );
        assert_eq!(KeyCode::from_xaml("Subtract"), Some(KeyCode::Subtract));
        assert_eq!(KeyCode::from_xaml("PageDown"), Some(KeyCode::PageDown));
        assert_eq!(KeyCode::from_xaml("Unknown"), None);
    }

    #[test]
    fn evdev_maps_physical_oem_and_numpad_distinctly() {
        assert_eq!(KeyCode::from_evdev(13), Some(KeyCode::OemPlus));
        assert_eq!(KeyCode::from_evdev(12), Some(KeyCode::OemMinus));
        assert_eq!(KeyCode::from_evdev(51), Some(KeyCode::OemComma));
        assert_eq!(KeyCode::from_evdev(52), Some(KeyCode::OemPeriod));
        assert_eq!(KeyCode::from_evdev(78), Some(KeyCode::Add));
        assert_eq!(KeyCode::from_evdev(74), Some(KeyCode::Subtract));
        assert_eq!(KeyCode::from_evdev(82), Some(KeyCode::Numpad(0)));
        assert_eq!(KeyCode::from_evdev(11), Some(KeyCode::Digit(0)));
        assert_eq!(KeyCode::from_evdev(87), Some(KeyCode::Function(11)));
        assert_eq!(KeyCode::from_evdev(30), Some(KeyCode::Letter('A')));
    }

    #[test]
    fn display_names_follow_windows_order_and_resources() {
        assert_eq!(format_chord(KeyModifiers::CTRL, KeyCode::Letter('O')), "Ctrl+O");
        assert_eq!(
            format_chord(KeyModifiers::new(false, false, true, false), KeyCode::OemPeriod),
            "Shift+."
        );
        assert_eq!(
            format_chord(KeyModifiers::new(true, false, true, false), KeyCode::Letter('C')),
            "Ctrl+Shift+C"
        );
        assert_eq!(format_chord(KeyModifiers::ALT, KeyCode::Left), "Alt+Left");
        assert_eq!(format_chord(KeyModifiers::NONE, KeyCode::Escape), "Esc");
        assert_eq!(format_chord(KeyModifiers::NONE, KeyCode::Numpad(0)), "Num 0");
        assert_eq!(format_chord(KeyModifiers::NONE, KeyCode::Space), "Space");
        assert_eq!(
            format_chord(KeyModifiers::new(true, false, true, true), KeyCode::Letter('K')),
            "Ctrl+Windows+Shift+K"
        );
        // A key that is itself a modifier is not repeated after the modifier part.
        assert_eq!(format_chord(KeyModifiers::CTRL, KeyCode::Letter('C')), "Ctrl+C");
    }

    #[test]
    fn tooltip_uses_first_accelerator_when_keyboard_present() {
        assert_eq!(format_tooltip("Play", Some("P"), true), "Play (P)");
        assert_eq!(format_tooltip("Play", None, true), "Play");
        assert_eq!(format_tooltip("Play", Some("P"), false), "Play");
    }

    #[test]
    fn xaml_modifiers_parse_windows_names() {
        assert_eq!(KeyModifiers::from_xaml("Control"), KeyModifiers::CTRL);
        assert_eq!(
            KeyModifiers::from_xaml("Control,Shift"),
            KeyModifiers::new(true, false, true, false)
        );
        assert_eq!(KeyModifiers::from_xaml("Menu"), KeyModifiers::ALT);
        assert_eq!(KeyModifiers::from_xaml(""), KeyModifiers::NONE);
    }

    #[test]
    fn osd_volume_icon_maps_four_levels() {
        assert_eq!(osd_volume_icon(0, 100), Icon::Mute);
        assert_eq!(osd_volume_icon(10, 100), Icon::Volume0);
        assert_eq!(osd_volume_icon(30, 100), Icon::Volume1);
        assert_eq!(osd_volume_icon(60, 100), Icon::Volume2);
        assert_eq!(osd_volume_icon(100, 100), Icon::Volume3);
        assert_eq!(osd_volume_icon(125, 125), Icon::Volume3);
    }
}
