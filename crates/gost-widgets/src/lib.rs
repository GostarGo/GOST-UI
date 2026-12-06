//! Typed widget kit. Widgets resolve theme tokens at build time.

#![forbid(unsafe_code)]

pub mod icons;

use std::rc::Rc;

use gost_core::{Element, Role, Theme};

pub type ClickHandler = Rc<dyn Fn()>;
pub type TextChangeHandler = Rc<dyn Fn(&str)>;
pub type BoolChangeHandler = Rc<dyn Fn(bool)>;
pub type FloatChangeHandler = Rc<dyn Fn(f32)>;

/// Kept in one place on purpose: `focusable` used to be set only on `Button`
/// and `TextField`, so Tab skipped every toggle, checkbox, radio and list row
/// that a mouse user could click — an accessibility gap that no counter
/// reports and only a keyboard user notices.
fn interactive(element: Element, role: Role, disabled: bool) -> Element {
    element.role(role).focusable(!disabled)
}

pub trait Widget {
    fn build(&self, theme: &Theme) -> Element;
}

impl Widget for Element {
    fn build(&self, _theme: &Theme) -> Element {
        self.clone()
    }
}

impl<T: Widget + ?Sized> Widget for Box<T> {
    fn build(&self, theme: &Theme) -> Element {
        (**self).build(theme)
    }
}

// Split into cohesive modules (layout primitives, controls, list/nav,
// feedback, icons) by the structural linter's long-file finding; every public
// type, the `Widget` trait and the handler aliases are defined here once and
// imported by the modules, so the crate API is unchanged.

mod basic;
mod data_grid;
pub mod demo;
mod feedback;
mod icon;
mod input;
mod layout;
mod list;
mod matrix;
mod nav;

pub use icons::IconKind;

pub use basic::{Button, ButtonVariant, Card, SectionLabel, Text};
pub use data_grid::{DataGrid, GridColumn, SortDirection};
pub use feedback::{Badge, ProgressBar, Spinner, Toast};
pub use icon::Icon;
pub use input::{Checkbox, IconButton, Radio, Segmented, Slider, TextField, Toggle};
pub use layout::{Column, Row, SizedBox, Spacer, Stack};
pub use list::{Grid, List, ListRow, ScrollView};
pub use matrix::{Matrix, qr};
pub use nav::{AppBar, BottomNav, Dialog, NavItem, NavKind, Tabs};
