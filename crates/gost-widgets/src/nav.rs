//! nav widgets: split from lib.rs by cohesion (see lib.rs).

#![forbid(unsafe_code)]

use std::rc::Rc;

use gost_core::event::{EventFlow, Key};

use gost_core::{
    Align, Color, ColorToken, Corners, Element, Justify, Role, Shadow, TextStyle, Theme, Weight,
};

use crate::{TextChangeHandler, Widget, interactive};

pub struct AppBar {
    title: String,
    subtitle: Option<String>,
    status: Option<(String, ColorToken)>,
    leading: Option<Box<dyn Widget>>,
    actions: Vec<Box<dyn Widget>>,
}

impl AppBar {
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            subtitle: None,
            status: None,
            leading: None,
            actions: Vec::new(),
        }
    }

    pub fn subtitle(mut self, subtitle: impl Into<String>) -> Self {
        self.subtitle = Some(subtitle.into());
        self
    }

    pub fn status(mut self, text: impl Into<String>, token: ColorToken) -> Self {
        self.status = Some((text.into(), token));
        self
    }

    pub fn leading(mut self, widget: impl Widget + 'static) -> Self {
        self.leading = Some(Box::new(widget));
        self
    }

    pub fn action(mut self, widget: impl Widget + 'static) -> Self {
        self.actions.push(Box::new(widget));
        self
    }
}

impl Widget for AppBar {
    fn build(&self, theme: &Theme) -> Element {
        let mut head = Element::new("app-bar-head")
            .width_full()
            .row()
            .align(Align::Center)
            .justify(Justify::Between)
            .gap(theme.spacing.md);
        let mut left = Element::new("app-bar-left")
            .row()
            .align(Align::Center)
            .gap(10.0)
            .grow(1.0)
            .min_width(0.0);
        if let Some(leading) = &self.leading {
            left = left.child(leading.build(theme));
        }
        left = left.child(
            Element::new("app-bar-title")
                .font(
                    TextStyle::new(theme.typography.title)
                        .weight(Weight::Bold)
                        .color(theme.colors.text),
                )
                .label(self.title.clone())
                .nowrap(),
        );
        head = head.child(left);
        if let Some((status, token)) = &self.status {
            head = head.child(
                Element::new("app-bar-status")
                    .row()
                    .align(Align::Center)
                    .height(26.0)
                    .padding_xy(12.0, 0.0)
                    .background(theme.colors.inset)
                    .radius(13.0)
                    .child(
                        Element::new("app-bar-status-text")
                            .font(
                                TextStyle::new(theme.typography.caption)
                                    .weight(Weight::Bold)
                                    .color(theme.color(*token)),
                            )
                            .label(status.clone())
                            .nowrap(),
                    ),
            );
        }
        for action in &self.actions {
            head = head.child(action.build(theme));
        }
        let mut bar = Element::new("app-bar")
            .width_full()
            .column()
            .gap(theme.spacing.xs)
            .child(head);
        if let Some(subtitle) = &self.subtitle {
            bar = bar.child(
                Element::new("app-bar-subtitle")
                    .font(
                        TextStyle::new(12.0)
                            .weight(Weight::Medium)
                            .color(theme.colors.dim),
                    )
                    .label(subtitle.clone()),
            );
        }
        bar
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum NavKind {
    #[default]
    Ios,
    Android,
}

pub struct NavItem {
    label: String,
    icon: Element,
}

impl NavItem {
    pub fn new(label: impl Into<String>, icon: Element) -> Self {
        Self {
            label: label.into(),
            icon,
        }
    }
}

pub struct BottomNav {
    items: Vec<NavItem>,
    active: usize,
    kind: NavKind,
    on_select: Option<Rc<dyn Fn(usize)>>,
}

impl BottomNav {
    pub fn new(items: Vec<NavItem>) -> Self {
        Self {
            items,
            active: 0,
            kind: NavKind::Ios,
            on_select: None,
        }
    }

    pub fn active(mut self, index: usize) -> Self {
        self.active = index;
        self
    }

    pub fn kind(mut self, kind: NavKind) -> Self {
        self.kind = kind;
        self
    }

    pub fn on_select(mut self, handler: impl Fn(usize) + 'static) -> Self {
        self.on_select = Some(Rc::new(handler));
        self
    }
}

impl Widget for BottomNav {
    fn build(&self, theme: &Theme) -> Element {
        let android = self.kind == NavKind::Android;
        let mut nav = Element::new(if android { "android-nav" } else { "nav" })
            .width_full()
            .height(if android { 92.0 } else { 96.0 })
            .background(theme.colors.widget)
            .radius(Corners {
                top_left: 24.0,
                top_right: 24.0,
                bottom_right: 0.0,
                bottom_left: 0.0,
            })
            .row()
            .align(Align::Start)
            .justify(Justify::Around)
            .padding_top(8.0);
        for (index, item) in self.items.iter().enumerate() {
            let active = index == self.active;
            let color = if active {
                theme.colors.accent
            } else {
                theme.colors.dim
            };
            let mut icon_wrap = if android {
                let mut pill = Element::new("android-nav-pill")
                    .size(58.0, 30.0)
                    .radius(15.0)
                    .align(Align::Center)
                    .justify(Justify::Center)
                    .child(item.icon.clone());
                if active {
                    pill = pill.background(theme.colors.accent.with_alpha(28));
                }
                pill
            } else {
                item.icon.clone()
            };
            let mut item_el = Element::new("nav-item")
                .grow(1.0)
                .column()
                .align(Align::Center)
                .gap(3.0)
                .padding_top(if android { 2.0 } else { 6.0 })
                .padding_bottom(2.0)
                .child(std::mem::replace(
                    &mut icon_wrap,
                    Element::new("nav-icon-placeholder"),
                ))
                .child(
                    Element::new("nav-label")
                        .font(
                            TextStyle::new(theme.typography.caption)
                                .weight(Weight::Semibold)
                                .color(color),
                        )
                        .label(item.label.clone())
                        .nowrap(),
                );
            if let Some(handler) = &self.on_select {
                let handler = Rc::clone(handler);
                item_el = item_el.on_click(move || handler(index));
            }
            nav = nav.child(item_el);
        }
        nav
    }
}

pub struct Dialog {
    title: String,
    subtitle: Option<String>,
    width: f32,
    children: Vec<Box<dyn Widget>>,
    actions: Vec<Box<dyn Widget>>,
}

impl Dialog {
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            subtitle: None,
            width: 355.0,
            children: Vec::new(),
            actions: Vec::new(),
        }
    }

    pub fn subtitle(mut self, subtitle: impl Into<String>) -> Self {
        self.subtitle = Some(subtitle.into());
        self
    }

    pub fn width(mut self, width: f32) -> Self {
        self.width = width;
        self
    }

    pub fn child(mut self, child: impl Widget + 'static) -> Self {
        self.children.push(Box::new(child));
        self
    }

    pub fn action(mut self, action: impl Widget + 'static) -> Self {
        self.actions.push(Box::new(action));
        self
    }
}

impl Widget for Dialog {
    fn build(&self, theme: &Theme) -> Element {
        let mut dialog = Element::new("dialog")
            // Two things a modal must say about itself: what it is (role, for
            // assistive technology) and that it owns the keyboard (scope).
            // Without the scope Tab walks straight out into the screen behind,
            // which is a picture of a modal rather than a modal.
            .role(Role::Dialog)
            .focus_scope(true)
            .width(self.width)
            .column()
            .gap(0.0)
            .padding(22.0)
            .background(theme.colors.bg)
            .radius(theme.radii.xl)
            .shadow(Shadow::new(0.0, 30.0, 80.0, Color::rgba(0, 0, 0, 128)))
            .child(
                Element::new("dialog-title")
                    .font(
                        TextStyle::new(17.0)
                            .weight(Weight::Bold)
                            .color(theme.colors.text),
                    )
                    .label(self.title.clone())
                    .nowrap(),
            );
        if let Some(subtitle) = &self.subtitle {
            dialog = dialog.child(
                Element::new("dialog-sub")
                    .padding_top(6.0)
                    .padding_bottom(18.0)
                    .font(
                        TextStyle::new(12.5)
                            .weight(Weight::Medium)
                            .color(theme.colors.dim),
                    )
                    .label(subtitle.clone()),
            );
        }
        for child in &self.children {
            dialog = dialog.child(child.build(theme));
        }
        if !self.actions.is_empty() {
            let mut actions = Element::new("dialog-actions")
                .width_full()
                .row()
                .gap(theme.spacing.sm)
                .padding_top(18.0);
            for action in &self.actions {
                actions = actions.child(action.build(theme));
            }
            dialog = dialog.child(actions);
        }
        dialog
    }
}

/// A tab container: a strip of headers plus the content of the active tab.
///
/// The active id comes from the caller — same view-of-state contract as
/// `Segmented`. The strip is ONE tab stop (ADR-021); arrows move the active
/// header and fire `on_change`, clicks select directly. Accessibility roles
/// follow the platform convention: the strip is `TabList`, every header is a
/// `Tab`, and the content pane is a `TabPanel`.
pub struct Tabs {
    tabs: Vec<(String, String, Box<dyn Widget>)>,
    active: String,
    disabled: bool,
    on_change: Option<TextChangeHandler>,
}

impl Tabs {
    #[must_use]
    pub fn new() -> Self {
        Self {
            tabs: Vec::new(),
            active: String::new(),
            disabled: false,
            on_change: None,
        }
    }

    /// Adds a tab. `id` is what `on_change` reports; duplicated ids collapse,
    /// last content wins (documented, same contract as `Segmented::option`).
    #[must_use]
    pub fn tab(
        mut self,
        id: impl Into<String>,
        title: impl Into<String>,
        content: impl Widget + 'static,
    ) -> Self {
        self.tabs.push((id.into(), title.into(), Box::new(content)));
        self
    }

    #[must_use]
    pub fn active(mut self, active: impl Into<String>) -> Self {
        self.active = active.into();
        self
    }

    #[must_use]
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    #[must_use]
    pub fn on_change(mut self, handler: impl Fn(&str) + 'static) -> Self {
        self.on_change = Some(Rc::new(handler));
        self
    }

    fn index_of(&self, id: &str) -> Option<usize> {
        self.tabs
            .iter()
            .position(|(candidate, _, _)| candidate == id)
    }
}

impl Default for Tabs {
    fn default() -> Self {
        Self::new()
    }
}

impl Widget for Tabs {
    fn build(&self, theme: &Theme) -> Element {
        let active_index = self.index_of(&self.active);
        let disabled = self.disabled;

        // The strip: one stop, arrows move the active header.
        let mut strip = Element::new("tabs-strip")
            .width_full()
            .row()
            .gap(2.0)
            .on_key_down({
                // Owned captures, not `self.clone()`: `Box<dyn Widget>` is not
                // Clone, and the strip only needs ids, the active id, the flag
                // and the handler.
                let ids: Vec<String> = self.tabs.iter().map(|(id, _, _)| id.clone()).collect();
                let active = self.active.clone();
                let disabled = self.disabled;
                let handler = self.on_change.clone();
                move |key, _modifiers| {
                    if ids.is_empty() || disabled {
                        return EventFlow::Continue;
                    }
                    let current = ids.iter().position(|candidate| *candidate == active);
                    let next = match (key, current) {
                        (Key::ArrowRight, Some(i)) => Some((i + 1) % ids.len()),
                        (Key::ArrowRight, None) => Some(0),
                        (Key::ArrowLeft, Some(i)) => Some((i + ids.len() - 1) % ids.len()),
                        (Key::ArrowLeft, None) => Some(ids.len() - 1),
                        _ => None,
                    };
                    match next.and_then(|i| ids.get(i).cloned()) {
                        Some(id) if id != active => {
                            if let Some(handler) = &handler {
                                handler(&id);
                            }
                            EventFlow::Stop
                        }
                        _ => EventFlow::Continue,
                    }
                }
            })
            .role(Role::TabList);

        for (index, (id, title, _)) in self.tabs.iter().enumerate() {
            let is_active = active_index == Some(index);
            // An active tab is shown by an underlined label, not by a box
            // around it. The first version wrapped the header in a full
            // `Border`, which read as a focus ring on a button: a tab is a
            // piece of a strip, and a strip never draws a closed box around
            // one of its parts.
            // A column, not a row: the indicator sits under the label. It is
            // a real child, because an absolutely positioned strip with
            // `left`+`right`+`bottom` resolved to a 0x0 rect — measured, not
            // assumed.
            let mut header = Element::new("tabs-header")
                .grow(1.0)
                .min_width(0.0)
                .height(40.0)
                .column()
                .role(Role::Tab)
                .align(Align::Center)
                .justify(Justify::Center)
                .gap(theme.spacing.xs)
                .child(
                    Element::new("tabs-label")
                        .font(
                            TextStyle::new(theme.typography.body)
                                .weight(if is_active {
                                    Weight::Semibold
                                } else {
                                    Weight::Medium
                                })
                                .color(if is_active {
                                    theme.colors.accent
                                } else {
                                    theme.colors.dim
                                }),
                        )
                        .label(title.clone()),
                );
            // The indicator is a 2 px rule inset from both ends of the header,
            // which is how a tab strip shows selection — never a box around
            // one of its parts.
            header = header.child(
                Element::new("tabs-indicator-track")
                    .width_full()
                    .height(2.0)
                    .padding_xy(8.0, 0.0)
                    .child(
                        Element::new("tabs-indicator")
                            .width_full()
                            .height(2.0)
                            .radius(1.0)
                            .background(if is_active {
                                theme.colors.accent
                            } else {
                                Color::TRANSPARENT
                            }),
                    ),
            );
            if let Some(handler) = &self.on_change {
                let handler = Rc::clone(handler);
                let id = id.clone();
                header = header.on_click(move || {
                    if !disabled {
                        handler(&id);
                    }
                });
            }
            strip = strip.child(header);
        }

        // The content of the active tab; a TabPanel even when nothing is
        // active, so the role is stable across frames.
        let content = Element::new("tabs-panel")
            .width_full()
            .role(Role::TabPanel)
            .child(
                active_index
                    .and_then(|i| self.tabs.get(i))
                    .map(|(_, _, widget)| widget.build(theme))
                    .unwrap_or_else(|| Element::new("tabs-empty")),
            );

        Element::new("tabs")
            .width_full()
            .column()
            .child(interactive(strip, Role::TabList, self.disabled))
            .child(content)
    }
}
