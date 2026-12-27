//! Platform input → [`cantle_ui_core::Event`] translation.
//!
//! Everything the window loop needs to turn a toolkit event into engine
//! events lives here, and none of it touches a window: the two halves are
//!
//! 1. *toolkit mapping* — [`key_inputs`], [`button_input`], [`scroll_input`]
//!    convert `winit` value types (`Key`, `MouseButton`, `ElementState`,
//!    `MouseScrollDelta`) into [`RawInput`]. These are plain data types, so
//!    the mapping is unit tested without a display server.
//! 2. *engine translation* — [`InputState::translate`] turns [`RawInput`]
//!    into `cantle_ui_core::Event`s, tracking the modifier keys so that
//!    shift-click and ctrl-click reach the engine, and remembering the last
//!    pointer position for wheel and button events.
//!
//! Coordinate space: logical pixels, origin at the top-left of the client
//! area. The window loop divides winit's physical positions by the scale
//! factor before handing them over.

use cantle_ui_core::{Event, EventKind, Key, MouseButton};
use winit::event::{ElementState, MouseButton as WinitButton, MouseScrollDelta};
use winit::keyboard::{Key as WinitKey, NamedKey};

/// Scroll distance of one wheel line (a notch on a mouse wheel) in logical
/// pixels. Matches the ~48 px a browser reports for `deltaMode = LINE`.
pub const LINE_PX: f32 = 48.0;

/// A toolkit-neutral input event.
#[derive(Clone, Debug, PartialEq)]
pub enum RawInput {
    PointerMove { x: f32, y: f32 },
    PointerDown { x: f32, y: f32, button: MouseButton },
    PointerUp { x: f32, y: f32, button: MouseButton },
    PointerLeave,
    /// `dx`/`dy` are in logical pixels, `dy` positive downwards (engine
    /// convention).
    Scroll { x: f32, y: f32, dx: f32, dy: f32 },
    Modifiers { shift: bool, ctrl: bool },
    KeyDown(Key),
    KeyUp(Key),
    Text(String),
}

/// Modifier keys held during a key event.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Modifiers {
    pub shift: bool,
    pub ctrl: bool,
    pub alt: bool,
}

/// Live input state of one window: modifiers, pointer position and focus.
#[derive(Clone, Debug)]
pub struct InputState {
    shift: bool,
    ctrl: bool,
    pointer: (f32, f32),
    focused: bool,
}

impl Default for InputState {
    fn default() -> Self {
        InputState::new()
    }
}

impl InputState {
    pub fn new() -> InputState {
        InputState { shift: false, ctrl: false, pointer: (0.0, 0.0), focused: true }
    }

    /// Last known pointer position in logical pixels.
    pub fn pointer(&self) -> (f32, f32) {
        self.pointer
    }

    /// Whether the window currently has keyboard focus.
    pub fn focused(&self) -> bool {
        self.focused
    }

    /// Current modifier state as `(shift, ctrl)`.
    pub fn modifiers(&self) -> (bool, bool) {
        (self.shift, self.ctrl)
    }

    /// Translate one raw input into the engine events it produces.
    ///
    /// Modifier changes are remembered and produce no event of their own;
    /// every pointer and key event carries the modifiers that were held.
    pub fn translate(&mut self, raw: RawInput) -> Vec<Event> {
        let (shift, ctrl) = (self.shift, self.ctrl);
        match raw {
            RawInput::Modifiers { shift, ctrl } => {
                self.shift = shift;
                self.ctrl = ctrl;
                Vec::new()
            }
            RawInput::PointerMove { x, y } => {
                self.pointer = (x, y);
                vec![Event::pointer_move(x, y).with_modifiers(shift, ctrl)]
            }
            RawInput::PointerDown { x, y, button } => {
                self.pointer = (x, y);
                vec![Event::new(EventKind::PointerDown { x, y, button }).with_modifiers(shift, ctrl)]
            }
            RawInput::PointerUp { x, y, button } => {
                self.pointer = (x, y);
                vec![Event::new(EventKind::PointerUp { x, y, button }).with_modifiers(shift, ctrl)]
            }
            RawInput::PointerLeave => vec![Event::new(EventKind::PointerLeave)],
            RawInput::Scroll { x, y, dx, dy } => {
                vec![Event::new(EventKind::Scroll { x, y, dx, dy }).with_modifiers(shift, ctrl)]
            }
            RawInput::KeyDown(key) => vec![Event::key_down(key).with_modifiers(shift, ctrl)],
            RawInput::KeyUp(key) => vec![Event::key_up(key).with_modifiers(shift, ctrl)],
            RawInput::Text(text) => {
                if text.is_empty() {
                    Vec::new()
                } else {
                    vec![Event::text_input(text)]
                }
            }
        }
    }
}

/// Map a `winit` logical key to an engine [`Key`].
///
/// Character keys map to [`Key::Char`]; the text they type is delivered
/// separately as [`RawInput::Text`] so that IME and dead-key composition are
/// not bypassed.
pub fn named_key(key: &WinitKey) -> Option<Key> {
    match key {
        WinitKey::Named(NamedKey::Tab) => Some(Key::Tab),
        WinitKey::Named(NamedKey::Enter) => Some(Key::Enter),
        WinitKey::Named(NamedKey::Space) => Some(Key::Space),
        WinitKey::Named(NamedKey::Escape) => Some(Key::Escape),
        WinitKey::Named(NamedKey::Backspace) => Some(Key::Backspace),
        WinitKey::Named(NamedKey::Delete) => Some(Key::Delete),
        WinitKey::Named(NamedKey::ArrowUp) => Some(Key::ArrowUp),
        WinitKey::Named(NamedKey::ArrowDown) => Some(Key::ArrowDown),
        WinitKey::Named(NamedKey::ArrowLeft) => Some(Key::ArrowLeft),
        WinitKey::Named(NamedKey::ArrowRight) => Some(Key::ArrowRight),
        WinitKey::Named(NamedKey::Home) => Some(Key::Home),
        WinitKey::Named(NamedKey::End) => Some(Key::End),
        WinitKey::Character(s) => {
            let mut chars = s.chars();
            match (chars.next(), chars.next()) {
                (Some(c), None) if !c.is_control() => Some(Key::Char(c)),
                _ => None,
            }
        }
        _ => None,
    }
}

/// Convert a toolkit key event into raw inputs.
///
/// * Named keys (Enter, Tab, arrows, …) produce a [`RawInput::KeyDown`] or
///   [`RawInput::KeyUp`].
/// * Printable characters produce their [`RawInput::Text`] on press (and on
///   auto-repeat, which is how holding a key types `aaaa`). With Ctrl or Alt
///   held the text is suppressed so shortcuts do not leak into text fields.
/// * Key releases never produce text.
pub fn key_inputs(key: &WinitKey, text: Option<&str>, state: ElementState, mods: Modifiers) -> Vec<RawInput> {
    let mut out = Vec::new();
    let pressed = state == ElementState::Pressed;
    if let Some(k) = named_key(key) {
        out.push(if pressed { RawInput::KeyDown(k) } else { RawInput::KeyUp(k) });
    }
    if pressed && !mods.ctrl && !mods.alt {
        let typed = match text {
            Some(t) if !t.is_empty() && !t.chars().all(|c| c.is_control()) => Some(t.to_string()),
            // Some platforms omit `text` for plain characters; fall back to
            // the character itself when it is a single printable glyph.
            _ => match key {
                WinitKey::Character(s) if s.chars().count() == 1 && !s.chars().next().unwrap().is_control() => {
                    Some(s.to_string())
                }
                _ => None,
            },
        };
        if let Some(t) = typed {
            out.push(RawInput::Text(t));
        }
    }
    out
}

/// Convert a toolkit mouse button event at logical `(x, y)`.
///
/// Back/forward thumb buttons are ignored: the engine has three buttons.
pub fn button_input(button: WinitButton, state: ElementState, x: f32, y: f32) -> Option<RawInput> {
    let button = match button {
        WinitButton::Left => MouseButton::Left,
        WinitButton::Right => MouseButton::Right,
        WinitButton::Middle => MouseButton::Middle,
        _ => return None,
    };
    Some(match state {
        ElementState::Pressed => RawInput::PointerDown { x, y, button },
        ElementState::Released => RawInput::PointerUp { x, y, button },
    })
}

/// Convert a toolkit wheel event at logical `(x, y)`.
///
/// `winit` reports positive values as scrolling *up*; the engine's `dy` is
/// positive *downwards*, so the sign is flipped. Line deltas are scaled by
/// [`LINE_PX`]; pixel deltas (trackpads, touch) pass through unscaled.
pub fn scroll_input(delta: MouseScrollDelta, x: f32, y: f32) -> Option<RawInput> {
    let (dx, dy) = match delta {
        MouseScrollDelta::LineDelta(dx, dy) => (dx * LINE_PX, -dy * LINE_PX),
        MouseScrollDelta::PixelDelta(pos) => (pos.x as f32, -(pos.y as f32)),
    };
    if dx == 0.0 && dy == 0.0 {
        return None;
    }
    Some(RawInput::Scroll { x, y, dx, dy })
}

#[cfg(test)]
mod tests {
    use super::*;
    use winit::dpi::PhysicalPosition;
    use winit::keyboard::SmolStr;

    fn kind(ev: &Event) -> &EventKind {
        &ev.kind
    }

    #[test]
    fn pointer_move_tracks_position_and_modifiers() {
        let mut st = InputState::new();
        assert!(st.translate(RawInput::Modifiers { shift: true, ctrl: false }).is_empty());
        let evs = st.translate(RawInput::PointerMove { x: 12.5, y: 40.0 });
        assert_eq!(evs.len(), 1);
        assert_eq!(*kind(&evs[0]), EventKind::PointerMove { x: 12.5, y: 40.0 });
        assert!(evs[0].shift && !evs[0].ctrl);
        assert_eq!(st.pointer(), (12.5, 40.0));
    }

    #[test]
    fn pointer_down_up_carry_button_and_modifiers() {
        let mut st = InputState::new();
        st.translate(RawInput::Modifiers { shift: false, ctrl: true });
        let down = st.translate(RawInput::PointerDown { x: 5.0, y: 6.0, button: MouseButton::Right });
        let up = st.translate(RawInput::PointerUp { x: 7.0, y: 8.0, button: MouseButton::Right });
        assert_eq!(*kind(&down[0]), EventKind::PointerDown { x: 5.0, y: 6.0, button: MouseButton::Right });
        assert_eq!(*kind(&up[0]), EventKind::PointerUp { x: 7.0, y: 8.0, button: MouseButton::Right });
        assert!(down[0].ctrl && !down[0].shift);
        assert_eq!(st.pointer(), (7.0, 8.0));
    }

    #[test]
    fn leave_emits_pointer_leave() {
        let mut st = InputState::new();
        let evs = st.translate(RawInput::PointerLeave);
        assert_eq!(*kind(&evs[0]), EventKind::PointerLeave);
    }

    #[test]
    fn scroll_is_positive_downwards() {
        let mut st = InputState::new();
        // winit: +y scrolls up → engine: negative dy.
        let up = scroll_input(MouseScrollDelta::LineDelta(0.0, 1.0), 10.0, 20.0).unwrap();
        assert_eq!(up, RawInput::Scroll { x: 10.0, y: 20.0, dx: 0.0, dy: -LINE_PX });
        let down = scroll_input(MouseScrollDelta::LineDelta(0.0, -2.0), 10.0, 20.0).unwrap();
        assert_eq!(down, RawInput::Scroll { x: 10.0, y: 20.0, dx: 0.0, dy: 2.0 * LINE_PX });
        let evs = st.translate(down);
        assert_eq!(*kind(&evs[0]), EventKind::Scroll { x: 10.0, y: 20.0, dx: 0.0, dy: 96.0 });
    }

    #[test]
    fn pixel_scroll_passes_through_and_zero_is_dropped() {
        let px = scroll_input(MouseScrollDelta::PixelDelta(PhysicalPosition::new(3.0, 12.0)), 1.0, 2.0).unwrap();
        assert_eq!(px, RawInput::Scroll { x: 1.0, y: 2.0, dx: 3.0, dy: -12.0 });
        assert!(scroll_input(MouseScrollDelta::LineDelta(0.0, 0.0), 0.0, 0.0).is_none());
        assert!(scroll_input(MouseScrollDelta::PixelDelta(PhysicalPosition::new(0.0, 0.0)), 0.0, 0.0).is_none());
    }

    #[test]
    fn named_keys_map_to_engine_keys() {
        let cases = [
            (NamedKey::Tab, Key::Tab),
            (NamedKey::Enter, Key::Enter),
            (NamedKey::Space, Key::Space),
            (NamedKey::Escape, Key::Escape),
            (NamedKey::Backspace, Key::Backspace),
            (NamedKey::Delete, Key::Delete),
            (NamedKey::ArrowUp, Key::ArrowUp),
            (NamedKey::ArrowDown, Key::ArrowDown),
            (NamedKey::ArrowLeft, Key::ArrowLeft),
            (NamedKey::ArrowRight, Key::ArrowRight),
            (NamedKey::Home, Key::Home),
            (NamedKey::End, Key::End),
        ];
        for (named, expected) in cases {
            assert_eq!(named_key(&WinitKey::Named(named)), Some(expected), "{named:?}");
        }
        assert_eq!(named_key(&WinitKey::Named(NamedKey::F5)), None);
        assert_eq!(named_key(&WinitKey::Character(SmolStr::new("k"))), Some(Key::Char('k')));
        assert_eq!(named_key(&WinitKey::Character(SmolStr::new("ş"))), Some(Key::Char('ş')));
        // Multi-character sequences (dead keys, IME) are not single keys.
        assert_eq!(named_key(&WinitKey::Character(SmolStr::new("ab"))), None);
    }

    #[test]
    fn typing_produces_key_and_text() {
        let mods = Modifiers::default();
        let press = key_inputs(&WinitKey::Character(SmolStr::new("a")), Some("a"), ElementState::Pressed, mods);
        assert_eq!(press, vec![RawInput::KeyDown(Key::Char('a')), RawInput::Text("a".into())]);
        let release = key_inputs(&WinitKey::Character(SmolStr::new("a")), Some("a"), ElementState::Released, mods);
        assert_eq!(release, vec![RawInput::KeyUp(Key::Char('a'))]);
    }

    #[test]
    fn shift_produces_the_shifted_glyph_and_unicode_text() {
        let mods = Modifiers { shift: true, ctrl: false, alt: false };
        let press = key_inputs(&WinitKey::Character(SmolStr::new("A")), Some("A"), ElementState::Pressed, mods);
        assert_eq!(press, vec![RawInput::KeyDown(Key::Char('A')), RawInput::Text("A".into())]);
        // Dead-key composition: the logical key is a spacing accent, the text
        // is the composed result.
        let composed = key_inputs(&WinitKey::Character(SmolStr::new(" ") ), Some("ü"), ElementState::Pressed, mods);
        assert!(composed.contains(&RawInput::Text("ü".into())));
    }

    #[test]
    fn ctrl_and_alt_suppress_text_but_keep_the_key() {
        let ctrl = Modifiers { shift: false, ctrl: true, alt: false };
        let press = key_inputs(&WinitKey::Character(SmolStr::new("c")), Some("c"), ElementState::Pressed, ctrl);
        assert_eq!(press, vec![RawInput::KeyDown(Key::Char('c'))]);
        let alt = Modifiers { shift: false, ctrl: false, alt: true };
        let press = key_inputs(&WinitKey::Character(SmolStr::new("c")), Some("c"), ElementState::Pressed, alt);
        assert_eq!(press, vec![RawInput::KeyDown(Key::Char('c'))]);
    }

    #[test]
    fn enter_and_space_deliver_named_keys_and_text() {
        let mods = Modifiers::default();
        let enter = key_inputs(&WinitKey::Named(NamedKey::Enter), Some("\r"), ElementState::Pressed, mods);
        assert_eq!(enter, vec![RawInput::KeyDown(Key::Enter)]);
        let space = key_inputs(&WinitKey::Named(NamedKey::Space), Some(" "), ElementState::Pressed, mods);
        assert_eq!(space, vec![RawInput::KeyDown(Key::Space), RawInput::Text(" ".into())]);
    }

    #[test]
    fn character_without_text_falls_back_to_the_character() {
        let mods = Modifiers::default();
        let press = key_inputs(&WinitKey::Character(SmolStr::new("z")), None, ElementState::Pressed, mods);
        assert_eq!(press, vec![RawInput::KeyDown(Key::Char('z')), RawInput::Text("z".into())]);
    }

    #[test]
    fn text_events_skip_empty_strings() {
        let mut st = InputState::new();
        assert!(st.translate(RawInput::Text(String::new())).is_empty());
        let evs = st.translate(RawInput::Text("merhaba".into()));
        assert_eq!(*kind(&evs[0]), EventKind::TextInput("merhaba".into()));
    }

    #[test]
    fn buttons_map_and_thumb_buttons_are_ignored() {
        assert_eq!(
            button_input(WinitButton::Left, ElementState::Pressed, 1.0, 2.0),
            Some(RawInput::PointerDown { x: 1.0, y: 2.0, button: MouseButton::Left })
        );
        assert_eq!(
            button_input(WinitButton::Right, ElementState::Released, 1.0, 2.0),
            Some(RawInput::PointerUp { x: 1.0, y: 2.0, button: MouseButton::Right })
        );
        assert_eq!(
            button_input(WinitButton::Middle, ElementState::Pressed, 1.0, 2.0),
            Some(RawInput::PointerDown { x: 1.0, y: 2.0, button: MouseButton::Middle })
        );
        assert_eq!(button_input(WinitButton::Back, ElementState::Pressed, 0.0, 0.0), None);
        assert_eq!(button_input(WinitButton::Forward, ElementState::Pressed, 0.0, 0.0), None);
        assert_eq!(button_input(WinitButton::Other(7), ElementState::Pressed, 0.0, 0.0), None);
    }
}
