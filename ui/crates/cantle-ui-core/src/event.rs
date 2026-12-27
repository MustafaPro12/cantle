//! Input events delivered to [`crate::Ui::dispatch`].

/// Mouse button.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum MouseButton {
    Left,
    Right,
    Middle,
}

/// Named keys plus printable characters (printable text is normally delivered
/// through [`EventKind::TextInput`]; `Key::Char` exists for shortcuts).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Key {
    Tab,
    Enter,
    Space,
    Escape,
    Backspace,
    Delete,
    ArrowUp,
    ArrowDown,
    ArrowLeft,
    ArrowRight,
    Home,
    End,
    Char(char),
}

/// The payload of an [`Event`].
#[derive(Clone, PartialEq, Debug)]
pub enum EventKind {
    PointerMove { x: f32, y: f32 },
    PointerDown { x: f32, y: f32, button: MouseButton },
    PointerUp { x: f32, y: f32, button: MouseButton },
    PointerLeave,
    KeyDown(Key),
    KeyUp(Key),
    TextInput(String),
    Scroll { x: f32, y: f32, dx: f32, dy: f32 },
    Resize { width: f32, height: f32 },
}

/// A single input event with modifier state.
#[derive(Clone, PartialEq, Debug)]
pub struct Event {
    pub kind: EventKind,
    pub shift: bool,
    pub ctrl: bool,
}

impl Event {
    pub fn new(kind: EventKind) -> Event {
        Event { kind, shift: false, ctrl: false }
    }
    pub fn with_modifiers(mut self, shift: bool, ctrl: bool) -> Event {
        self.shift = shift;
        self.ctrl = ctrl;
        self
    }
    pub fn pointer_move(x: f32, y: f32) -> Event {
        Event::new(EventKind::PointerMove { x, y })
    }
    pub fn pointer_down(x: f32, y: f32) -> Event {
        Event::new(EventKind::PointerDown { x, y, button: MouseButton::Left })
    }
    pub fn pointer_up(x: f32, y: f32) -> Event {
        Event::new(EventKind::PointerUp { x, y, button: MouseButton::Left })
    }
    /// Convenience: a full click (down + up at the same point).
    pub fn click(x: f32, y: f32) -> Event {
        // A click is represented as PointerUp; the app treats down/up pairing
        // itself, so tests can send down+up through `click_events`.
        Event::pointer_up(x, y)
    }
    pub fn click_events(x: f32, y: f32) -> [Event; 2] {
        [Event::pointer_down(x, y), Event::pointer_up(x, y)]
    }
    pub fn key_down(key: Key) -> Event {
        Event::new(EventKind::KeyDown(key))
    }
    pub fn key_up(key: Key) -> Event {
        Event::new(EventKind::KeyUp(key))
    }
    pub fn text_input(text: impl Into<String>) -> Event {
        Event::new(EventKind::TextInput(text.into()))
    }
    pub fn scroll(x: f32, y: f32, dy: f32) -> Event {
        Event::new(EventKind::Scroll { x, y, dx: 0.0, dy })
    }
    pub fn resize(width: f32, height: f32) -> Event {
        Event::new(EventKind::Resize { width, height })
    }
}
