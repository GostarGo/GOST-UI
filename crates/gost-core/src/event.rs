//! Platform-neutral input events.

use crate::geometry::Point;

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
