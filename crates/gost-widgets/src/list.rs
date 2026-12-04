//! list widgets: split from lib.rs by cohesion (see lib.rs).

#![forbid(unsafe_code)]

use std::rc::Rc;

use gost_core::{
    Align, Border, Dimension, EdgeInsets, Element, Role, Shadow, TextStyle, Theme, Weight,
};

use crate::ClickHandler;
use crate::Widget;

pub struct ListRow {
    title: String,
    subtitle: Option<String>,
    meta: Option<String>,
    selected: bool,
    leading: Option<Box<dyn Widget>>,
    trailing: Option<Box<dyn Widget>>,
    on_click: Option<ClickHandler>,
}

impl ListRow {
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            subtitle: None,
            meta: None,
            selected: false,
            leading: None,
            trailing: None,
            on_click: None,
        }
    }

    pub fn subtitle(mut self, subtitle: impl Into<String>) -> Self {
        self.subtitle = Some(subtitle.into());
        self
    }

    pub fn meta(mut self, meta: impl Into<String>) -> Self {
        self.meta = Some(meta.into());
        self
    }

    pub fn selected(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }

    pub fn leading(mut self, widget: impl Widget + 'static) -> Self {
        self.leading = Some(Box::new(widget));
        self
    }

    pub fn trailing(mut self, widget: impl Widget + 'static) -> Self {
        self.trailing = Some(Box::new(widget));
        self
    }

    pub fn on_click(mut self, handler: impl Fn() + 'static) -> Self {
        self.on_click = Some(Rc::new(handler));
        self
    }
}

impl Widget for ListRow {
    fn build(&self, theme: &Theme) -> Element {
        let mut row = Element::new("list-row")
            .width_full()
            .row()
            .align(Align::Center)
            .gap(13.0)
            .height(64.0)
            .padding_xy(9.0, 9.0)
            .background(theme.colors.inset)
            .radius(theme.radii.lg);
        if self.selected {
            row = row
                .border(Border::new(1.0, theme.colors.accent.with_alpha(80)))
                .shadow(Shadow::new(
                    0.0,
                    0.0,
                    24.0,
                    theme.colors.accent.with_alpha(45),
                ));
        }
        if let Some(leading) = &self.leading {
            row = row.child(leading.build(theme));
        }
        let mut text = Element::new("list-row-text")
            .column()
            .grow(1.0)
            .min_width(0.0)
            .gap(2.0)
            .child(
                Element::new("list-row-title")
                    .font(
                        TextStyle::new(14.5)
                            .weight(Weight::Bold)
                            .color(theme.colors.text),
                    )
                    .label(self.title.clone())
                    .nowrap(),
            );
        if let Some(subtitle) = &self.subtitle {
            text = text.child(
                Element::new("list-row-subtitle")
                    .font(
                        TextStyle::new(11.5)
                            .weight(Weight::Medium)
                            .color(theme.colors.dim),
                    )
                    .label(subtitle.clone())
                    .nowrap(),
            );
        }
        row = row.child(text);
        if let Some(meta) = &self.meta {
            row = row.child(
                Element::new("list-row-meta")
                    .font(
                        TextStyle::new(12.0)
                            .weight(Weight::Semibold)
                            .color(theme.colors.dim),
                    )
                    .label(meta.clone())
                    .nowrap(),
            );
        }
        if let Some(trailing) = &self.trailing {
            row = row.child(trailing.build(theme));
        }
        let clickable = self.on_click.is_some();
        if let Some(handler) = &self.on_click {
            let handler = Rc::clone(handler);
            row = row.on_click(move || handler());
        }
        // A row that can be clicked must be reachable without a mouse; a plain
        // display row stays out of the tab order rather than being noise.
        let mut row = row.role(Role::ListItem);
        if clickable {
            row = row.focusable(true);
        }
        row
    }
}

pub struct ScrollView {
    offset: f32,
    gap: f32,
    padding: EdgeInsets,
    grow: f32,
    height: Option<Dimension>,
    child: Option<Box<dyn Widget>>,
}

impl ScrollView {
    pub fn new() -> Self {
        Self {
            offset: 0.0,
            gap: 0.0,
            padding: EdgeInsets::ZERO,
            grow: 0.0,
            height: None,
            child: None,
        }
    }

    pub fn offset(mut self, offset: f32) -> Self {
        self.offset = offset.max(0.0);
        self
    }

    pub fn gap(mut self, gap: f32) -> Self {
        self.gap = gap;
        self
    }

    pub fn padding(mut self, padding: impl Into<EdgeInsets>) -> Self {
        self.padding = padding.into();
        self
    }

    pub fn grow(mut self, grow: f32) -> Self {
        self.grow = grow;
        self
    }

    pub fn height(mut self, height: impl Into<Dimension>) -> Self {
        self.height = Some(height.into());
        self
    }

    pub fn child(mut self, child: impl Widget + 'static) -> Self {
        self.child = Some(Box::new(child));
        self
    }
}

impl Default for ScrollView {
    fn default() -> Self {
        Self::new()
    }
}

impl Widget for ScrollView {
    fn build(&self, theme: &Theme) -> Element {
        let mut viewport = Element::new("scroll-view")
            .width_full()
            .clip()
            .grow(self.grow);
        if let Some(height) = self.height {
            viewport = viewport.height(height);
        }
        // Scroll is a paint-time offset on the viewport, not a negative `top`
        // on the content. The old form made scrolling a layout input, so one
        // wheel step rewrote every row's rect (ADR-019 measures 16.25 ms per
        // scroll frame for 2 000 rows because of it).
        viewport = viewport.scroll(0.0, self.offset);
        if let Some(child) = &self.child {
            let mut content = Element::new("scroll-content")
                .absolute()
                .left(0.0)
                .right(0.0)
                .top(0.0)
                .column()
                .gap(self.gap)
                .padding(self.padding);
            content = content.child(child.build(theme));
            viewport = viewport.child(content);
        }
        viewport
    }
}

// ---------------------------------------------------------------------------
// Layout/composite catalog: Grid, List, BottomNav, Dialog.
// ---------------------------------------------------------------------------

pub struct Grid {
    columns: usize,
    gap: f32,
    row_gap: f32,
    padding: EdgeInsets,
    children: Vec<Box<dyn Widget>>,
}

impl Grid {
    pub fn new(columns: usize) -> Self {
        Self {
            columns: columns.max(1),
            gap: 8.0,
            row_gap: 8.0,
            padding: EdgeInsets::ZERO,
            children: Vec::new(),
        }
    }

    pub fn gap(mut self, gap: f32) -> Self {
        self.gap = gap;
        self.row_gap = gap;
        self
    }

    pub fn row_gap(mut self, gap: f32) -> Self {
        self.row_gap = gap;
        self
    }

    pub fn padding(mut self, padding: impl Into<EdgeInsets>) -> Self {
        self.padding = padding.into();
        self
    }

    pub fn child(mut self, child: impl Widget + 'static) -> Self {
        self.children.push(Box::new(child));
        self
    }
}

impl Widget for Grid {
    fn build(&self, theme: &Theme) -> Element {
        let mut grid = Element::new("grid")
            .width_full()
            .column()
            .gap(self.row_gap)
            .padding(self.padding);
        for chunk in self.children.chunks(self.columns) {
            let mut row = Element::new("grid-row")
                .width_full()
                .row()
                .gap(self.gap)
                .align(Align::Stretch);
            for child in chunk {
                row = row.child(
                    Element::new("grid-cell")
                        .grow(1.0)
                        .min_width(0.0)
                        .child(child.build(theme)),
                );
            }
            for _ in chunk.len()..self.columns {
                row = row.child(Element::new("grid-cell").grow(1.0));
            }
            grid = grid.child(row);
        }
        grid
    }
}

pub struct List {
    gap: f32,
    children: Vec<ListItem>,
}

struct ListItem {
    key: Option<u64>,
    widget: Box<dyn Widget>,
}

impl List {
    pub fn new() -> Self {
        Self {
            gap: 7.0,
            children: Vec::new(),
        }
    }

    pub fn gap(mut self, gap: f32) -> Self {
        self.gap = gap;
        self
    }

    /// An unkeyed row: identity falls back to position, so reordering the
    /// data moves the row's state with it. Prefer [`List::rows`] for anything
    /// that can be sorted, filtered or paged.
    pub fn child(mut self, child: impl Widget + 'static) -> Self {
        self.children.push(ListItem {
            key: None,
            widget: Box::new(child),
        });
        self
    }

    /// One row per item, each carrying a stable key.
    ///
    /// The key is what lets `UiTree::sync` keep the node — and with it focus,
    /// scroll and later the caret — when rows move around.
    pub fn rows<T, K, W>(data: &[T], key: impl Fn(&T) -> K, row: impl Fn(&T) -> W) -> Self
    where
        K: Into<gost_core::WidgetKey>,
        W: Widget + 'static,
    {
        let mut list = Self::new();
        for item in data {
            list = list.keyed(key(item).into().0, row(item));
        }
        list
    }

    fn keyed(mut self, key: u64, widget: impl Widget + 'static) -> Self {
        self.children.push(ListItem {
            key: Some(key),
            widget: Box::new(widget),
        });
        self
    }
}

impl Default for List {
    fn default() -> Self {
        Self::new()
    }
}

impl List {
    /// A virtualized list: only the rows inside the viewport exist.
    ///
    /// See ADR-030 for why the spec lives in the tree instead of the app
    /// feeding a scroll offset back. `total` rows of `row_height` cost a
    /// viewport of nodes, not a data set.
    #[must_use]
    pub fn virtualized(
        total: usize,
        row_height: f32,
        gap: f32,
        build: impl Fn(usize) -> gost_core::Element + 'static,
    ) -> gost_core::Element {
        gost_core::Element::new("list")
            .width_full()
            .column()
            .virtual_rows(total, row_height, gap, build)
    }
}

impl Widget for List {
    fn build(&self, theme: &Theme) -> Element {
        let mut list = Element::new("list").width_full().column().gap(self.gap);
        for item in &self.children {
            let element = item.widget.build(theme);
            list = list.child(match item.key {
                Some(key) => element.key(key),
                None => element,
            });
        }
        list
    }
}
