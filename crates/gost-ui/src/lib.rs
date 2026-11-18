//! Public facade for GOST UI 2.0.

#![forbid(unsafe_code)]

pub use gost_core::{Color, ColorToken, Element, Key, Role, Size, TextStyle, Theme, Weight};
pub use gost_runtime::{RuntimeError, UiRuntime};
pub use gost_widgets::{
    AppBar, Badge, BottomNav, Button, ButtonVariant, Card, Checkbox, Column, Dialog, Grid, Icon,
    IconButton, IconKind, List, ListRow, NavItem, NavKind, ProgressBar, Radio, Row, ScrollView,
    SectionLabel, SizedBox, Slider, Spacer, Spinner, Stack, Text, TextField, Toast, Toggle, Widget,
};

pub mod prelude {
    pub use crate::{
        AppBar, Badge, BottomNav, Button, ButtonVariant, Card, Checkbox, Color, ColorToken, Column,
        Dialog, Element, Grid, Icon, IconButton, IconKind, Key, List, ListRow, NavItem, NavKind,
        ProgressBar, Radio, Role, Row, ScrollView, SectionLabel, Size, SizedBox, Slider, Spacer,
        Spinner, Stack, Text, TextField, TextStyle, Theme, Toast, Toggle, UiRuntime, Weight,
        Widget,
    };
    pub use gost_core::{
        Align, Border, Corners, Dimension, EdgeInsets, GradientStop, Justify, Paint, Point, Shadow,
        TextAlign,
    };
}
