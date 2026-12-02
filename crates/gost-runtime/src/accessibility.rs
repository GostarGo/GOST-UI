//! The semantic snapshot a screen reader consumes.
//!
//! Kept apart from the frame pipeline on purpose: this is a read-only view of
//! the tree for accessibility tooling (and for the AT-SPI end-to-end test). It
//! must not grow into a second rendering path by accident.

pub struct AccessibilityNode {
    pub id: usize,
    pub role: gost_core::Role,
    pub label: String,
    pub rect: gost_core::Rect,
    pub focusable: bool,
    pub focused: bool,
    pub disabled: bool,
    pub selected: bool,
    pub clickable: bool,
}

impl AccessibilityNode {
    /// One JSON object, without the surrounding array. Lives next to the node
    /// so the serializer and the shape it serializes cannot drift apart.
    pub(crate) fn json(&self) -> String {
        format!(
            "{{\"id\":{},\"role\":\"{}\",\"label\":\"{}\",\"x\":{:.1},\"y\":{:.1},\"w\":{:.1},\"h\":{:.1},\"focusable\":{},\"focused\":{},\"disabled\":{},\"selected\":{}}}",
            self.id,
            format!("{:?}", self.role).to_lowercase(),
            json_escape(&self.label),
            self.rect.x,
            self.rect.y,
            self.rect.width,
            self.rect.height,
            self.focusable,
            self.focused,
            self.disabled,
            self.selected
        )
    }
}

fn json_escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            ch if ch.is_control() => out.push(' '),
            ch => out.push(ch),
        }
    }
    out
}
