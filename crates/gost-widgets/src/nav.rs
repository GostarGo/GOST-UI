//! nav widgets: split from lib.rs by cohesion (see lib.rs).

#![forbid(unsafe_code)]

use std::rc::Rc;

use gost_core::{
    Align, Color, ColorToken, Corners, Element, Justify, Role, Shadow, TextStyle, Theme, Weight,
};

use crate::Widget;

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
            .gap(12.0);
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
                    TextStyle::new(20.0)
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
                                TextStyle::new(10.0)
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
            .gap(4.0)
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
                        .font(TextStyle::new(10.0).weight(Weight::Semibold).color(color))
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
            .radius(24.0)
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
                .gap(8.0)
                .padding_top(18.0);
            for action in &self.actions {
                actions = actions.child(action.build(theme));
            }
            dialog = dialog.child(actions);
        }
        dialog
    }
}
