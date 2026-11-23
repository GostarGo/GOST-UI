//! Platform-neutral input events.

use crate::geometry::{Point, Rect};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Tab,
    Enter,
    Escape,
    Backspace,
    Delete,
    ArrowUp,
    ArrowDown,
    ArrowLeft,
    ArrowRight,
    Home,
    End,
    Character(char),
}

#[derive(Clone, Debug, PartialEq)]
pub enum UiEvent {
    PointerMove { position: Point },
    PointerDown { position: Point },
    PointerUp { position: Point },
    Click { position: Point },
    Scroll { position: Point, delta: f32 },
    KeyDown { key: Key },
    TextInput { text: String },
}

impl UiEvent {
    pub fn position(&self) -> Option<Point> {
        match self {
            Self::PointerMove { position }
            | Self::PointerDown { position }
            | Self::PointerUp { position }
            | Self::Click { position }
            | Self::Scroll { position, .. } => Some(*position),
            _ => None,
        }
    }
}

/// Keyboard modifiers as delivered with an event.
///
/// Modelled as a struct rather than four optional booleans in every handler
/// signature: shortcuts need the whole state at once, and a missing modifier
/// argument is exactly the kind of thing that silently makes Ctrl+A mean "a".
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Modifiers {
    pub shift: bool,
    pub ctrl: bool,
    pub alt: bool,
    pub meta: bool,
}

impl Modifiers {
    #[must_use]
    pub const fn none() -> Self {
        Self {
            shift: false,
            ctrl: false,
            alt: false,
            meta: false,
        }
    }

    #[must_use]
    pub const fn is_none(self) -> bool {
        !self.shift && !self.ctrl && !self.alt && !self.meta
    }
}

/// Which pointer button an event refers to.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PointerButton {
    #[default]
    Primary,
    Secondary,
    Middle,
}

/// What a pointer handler is told about the event.
#[derive(Clone, Copy, Debug)]
pub struct PointerInfo {
    /// Position in painted space — what the user sees.
    pub position: Point,
    /// Position inside the handling node's own box.
    pub local: Point,
    /// The handling node's painted rect, for drag math.
    pub rect: Rect,
    pub button: PointerButton,
    pub modifiers: Modifiers,
}

/// Whether an event should keep travelling up the ancestor chain.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum EventFlow {
    /// Let ancestors see it too: the default, and what a container needs for
    /// "click anywhere inside me" behaviour.
    #[default]
    Continue,
    /// Consumed here. Anything above must not react as well, or one tap would
    /// fire two handlers.
    Stop,
}

impl EventFlow {
    #[must_use]
    pub const fn is_stop(self) -> bool {
        matches!(self, Self::Stop)
    }
}

/// The kinds of events the runtime routes. Kept separate from `UiEvent`, which
/// is the older, un-routed description still used by `PlatformApp`.
#[derive(Clone, Debug)]
pub enum InputEvent {
    PointerDown(PointerInfo),
    PointerUp(PointerInfo),
    PointerMove {
        position: Point,
        modifiers: Modifiers,
    },
    Wheel {
        position: Point,
        delta: f32,
        modifiers: Modifiers,
    },
    KeyDown {
        key: Key,
        modifiers: Modifiers,
    },
    TextInput {
        text: String,
    },
}
