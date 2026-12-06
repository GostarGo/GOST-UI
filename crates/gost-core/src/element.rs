//! Declarative widget description. The runtime rebuilds a retained node tree
//! from this description whenever state changes.

use std::rc::Rc;

use crate::color::Color;
use crate::geometry::{Corners, Dimension, EdgeInsets, Point, Rect};
use crate::paint::{Border, Paint, Shadow};
use crate::path::IconData;
use crate::style::{Align, FlexDirection, Justify, Position, Style, TextAlign, TextStyle, Weight};

/// Routed pointer handler: it decides whether ancestors still see the event.
pub type PointerDownHandler = Rc<dyn Fn(crate::event::PointerInfo) -> crate::event::EventFlow>;
pub type PointerUpHandler = Rc<dyn Fn(crate::event::PointerInfo) -> crate::event::EventFlow>;
pub type HoverHandler = Rc<dyn Fn() -> crate::event::EventFlow>;
pub type KeyDownHandler =
    Rc<dyn Fn(crate::event::Key, crate::event::Modifiers) -> crate::event::EventFlow>;
pub type WheelHandler = Rc<dyn Fn(f32, crate::event::Modifiers) -> crate::event::EventFlow>;
pub type ClickHandler = Rc<dyn Fn()>;
pub type InputHandler = Rc<dyn Fn(&str)>;
pub type ClickAtHandler = Rc<dyn Fn(Point, Rect)>;
pub type PointerMoveHandler = Rc<dyn Fn(Point, Rect)>;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Role {
    #[default]
    Generic,
    Button,
    Text,
    List,
    ListItem,
    Radio,
    CheckBox,
    Switch,
    TextInput,
    Dialog,
    Navigation,
    Image,
    Tab,
    TabList,
    TabPanel,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TextContent {
    pub text: String,
    pub style: TextStyle,
}

/// Something the runtime can ask "did you change since I last looked?".
///
/// Implemented by `gost_runtime::State<T>`. It lives here so an `Element` can
/// name its data dependency without gost-core depending on the runtime, and so
/// no `Any`/downcast dance is needed: the closure re-describes its own subtree
/// and reads the state it captured.
pub trait StateProbe {
    /// Stable identity of the underlying state.
    fn id(&self) -> u64;
    /// Non-consuming peek, used to decide whether a frame is needed at all.
    fn is_changed(&self) -> bool;
    /// Consumes the "changed" flag: true at most once per update.
    fn take_changed(&self) -> bool;
    /// Arms/disarms the re-entrancy guard while a region of this state is
    /// being re-described. Without it a closure that writes the very state
    /// driving it recurses until the stack dies.
    fn set_applying(&self, applying: bool);
}

/// A subtree that is re-described when its state changes.
#[derive(Clone)]
pub struct RegionBinding {
    pub probe: Rc<dyn StateProbe>,
    pub build: Rc<dyn Fn() -> Element>,
}

/// Everything needed to materialise the visible rows of a long list.
///
/// Lives here, next to `Element`, because it *is* description vocabulary:
/// `Element::virtual_rows` is its only constructor. It used to sit in its own
/// module, which the structural linter flagged as a cycle — the spec names
/// `Element` in its builder type and `Element` names the spec.
#[derive(Clone)]
pub struct VirtualSpec {
    /// Rows in the data set.
    pub total: usize,
    /// Height of one row in logical pixels; uniform on purpose — a list with
    /// per-row heights cannot be virtualised without measuring off-screen
    /// rows, which is the cost this feature exists to avoid.
    pub row_height: f32,
    /// Gap between rows; part of the stride so the scroll maths matches the
    /// painted positions exactly.
    pub gap: f32,
    /// Extra rows built above and below the viewport, so a fast scroll does not
    /// flash empty space for one frame.
    pub overscan: usize,
    /// Builds one row by index. Called only for the visible window.
    pub build: std::rc::Rc<dyn Fn(usize) -> Element>,
}

impl std::fmt::Debug for VirtualSpec {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("VirtualSpec")
            .field("total", &self.total)
            .field("row_height", &self.row_height)
            .field("gap", &self.gap)
            .field("overscan", &self.overscan)
            .finish_non_exhaustive()
    }
}

impl VirtualSpec {
    /// Distance from the start of one row to the start of the next.
    #[must_use]
    pub fn stride(&self) -> f32 {
        (self.row_height + self.gap).max(1.0)
    }

    /// Total painted height of the list, what the scrollbar range is derived
    /// from.
    #[must_use]
    pub fn content_height(&self) -> f32 {
        if self.total == 0 {
            return 0.0;
        }
        self.total as f32 * self.stride() - self.gap
    }

    /// The half-open row range that must exist for a viewport of
    /// `viewport_height` at `scroll`.
    ///
    /// Clamped to the data set, and never empty for a non-empty list: an
    /// unclamped range at the very bottom would be `total..total` and the
    /// viewport would render blank.
    #[must_use]
    pub fn visible_range(&self, scroll: f32, viewport_height: f32) -> (usize, usize) {
        if self.total == 0 || viewport_height <= 0.0 {
            return (0, 0);
        }
        let stride = self.stride();
        let first = (scroll.max(0.0) / stride).floor() as usize;
        let last = ((scroll.max(0.0) + viewport_height) / stride).ceil() as usize + 1;
        let start = first.saturating_sub(self.overscan).min(self.total);
        let end = last.saturating_add(self.overscan).min(self.total);
        (start, end.max(start))
    }

    /// Vertical offset of row `index` inside the content, for a spacer that
    /// keeps the scrollable height correct.
    #[must_use]
    pub fn offset_of(&self, index: usize) -> f32 {
        index as f32 * self.stride()
    }
}

#[derive(Clone)]
pub struct Element {
    pub tag: &'static str,
    pub classes: Vec<String>,
    pub key: Option<u64>,
    pub style: Style,
    pub text: Option<TextContent>,
    pub icon: Option<IconData>,
    /// Registered image drawn into this node's box; see `Element::image`.
    pub image: Option<(crate::image::ImageHandle, crate::image::ObjectFit)>,
    /// Pixels for a description-generated image (a QR matrix, a heat map).
    /// The runtime registers them before painting, so the app never has to
    /// track handles for images it did not load from disk.
    pub image_pixels: Option<std::rc::Rc<crate::image::ImageData>>,
    /// Row virtualization: children are materialised from this spec instead of
    /// `children`. See `VirtualSpec` and ADR-030.
    pub virtual_spec: Option<std::rc::Rc<VirtualSpec>>,
    pub aria_label: Option<String>,
    /// Paint-time translation applied to this node's descendants.
    ///
    /// This is deliberately *not* a style property and not a layout input:
    /// scrolling must not recompute geometry (see ADR-019 — a scroll step used
    /// to rewrite thousands of rects because it was modelled as negative
    /// padding). Layout places children as if `scroll` were zero; the scene
    /// pass shifts them by `-scroll` and hit-testing follows the same offset.
    pub scroll: Point,
    /// Paint-time translation of this node AND its subtree; see
    /// `Element::translate`.
    pub translate: Point,
    /// Paint-time uniform scale of this node and its subtree about this node's
    /// own top-left corner. 1.0 means "no scaling".
    pub scale: f32,
    pub children: Vec<Element>,
    pub on_click: Option<ClickHandler>,
    pub on_click_at: Option<ClickAtHandler>,
    pub on_pointer_move: Option<PointerMoveHandler>,
    pub on_input: Option<InputHandler>,
    /// Routed handlers (see `crate::event::EventFlow`). Kept apart from the
    /// legacy four above: those are "the control owns the click" handlers and
    /// cannot express bubbling or cancellation, and rewriting their signature
    /// would break every existing app for no gain.
    pub on_pointer_down: Option<PointerDownHandler>,
    pub on_pointer_up: Option<PointerUpHandler>,
    pub on_pointer_enter: Option<HoverHandler>,
    pub on_pointer_leave: Option<HoverHandler>,
    pub on_key_down: Option<KeyDownHandler>,
    pub on_wheel: Option<WheelHandler>,
    pub focusable: bool,
    pub disabled: bool,
    pub selected: bool,
    pub role: Role,
    /// Set by `State::region`: this node's subtree is owned by a state value.
    pub region: Option<RegionBinding>,
    /// Declared contents of an editable field, set by `Widget::text_input`.
    ///
    /// The runtime owns the *live* value once the user types; this seed is
    /// what lets it tell "the app set a new value" from "the user edited it".
    /// Without the distinction every re-describe would wipe the caret back to
    /// the app's stale string.
    pub input_seed: Option<String>,
    /// Keyboard scope root (a modal dialog): Tab cannot leave this subtree.
    pub focus_scope: bool,
}

impl std::fmt::Debug for Element {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Element")
            .field("tag", &self.tag)
            .field("classes", &self.classes)
            .field("key", &self.key)
            .field("text", &self.text.as_ref().map(|t| &t.text))
            .field("icon", &self.icon.is_some())
            .field("children", &self.children.len())
            .field("disabled", &self.disabled)
            .field("selected", &self.selected)
            .field("role", &self.role)
            .finish_non_exhaustive()
    }
}

impl Element {
    pub fn new(tag: &'static str) -> Self {
        Self {
            tag,
            classes: Vec::new(),
            key: None,
            style: Style::default(),
            text: None,
            icon: None,
            image: None,
            image_pixels: None,
            virtual_spec: None,
            aria_label: None,
            scroll: Point::ZERO,
            translate: Point::ZERO,
            scale: 1.0,
            children: Vec::new(),
            on_click: None,
            on_click_at: None,
            on_pointer_move: None,
            on_input: None,
            on_pointer_down: None,
            on_pointer_up: None,
            on_pointer_enter: None,
            on_pointer_leave: None,
            on_key_down: None,
            on_wheel: None,
            focusable: false,
            disabled: false,
            selected: false,
            role: Role::Generic,
            region: None,
            input_seed: None,
            focus_scope: false,
        }
    }

    /// Marks this node as an editable text field seeded with `value`.
    #[must_use]
    pub fn text_input(mut self, value: impl Into<String>) -> Self {
        self.input_seed = Some(value.into());
        self
    }

    #[must_use]
    pub fn focus_scope(mut self, scope: bool) -> Self {
        self.focus_scope = scope;
        self
    }

    /// Attaches a state region to this node.
    ///
    /// Use [`gost_runtime::State::region`] instead of this directly; this form
    /// exists so gost-core stays free of any reactive machinery.
    #[must_use]
    pub fn with_region(mut self, binding: RegionBinding) -> Self {
        self.region = Some(binding);
        self
    }

    pub fn text(text: impl Into<String>) -> Self {
        Self::new("text").label(text)
    }

    pub fn icon(mut self, icon: IconData) -> Self {
        self.icon = Some(icon);
        self
    }

    /// Draws a registered image into this node's box under `fit`.
    ///
    /// The handle is registered once (`UiRuntime::register_image`); the element
    /// stores the handle, not the pixels, so a re-described screen does not
    /// clone image data.
    pub fn image(
        mut self,
        handle: crate::image::ImageHandle,
        fit: crate::image::ObjectFit,
    ) -> Self {
        self.image = Some((handle, fit));
        self
    }

    /// Same as [`Element::image`], but the element also carries the pixels.
    /// Use it for images a widget generates itself.
    pub fn generated_image(
        mut self,
        handle: crate::image::ImageHandle,
        fit: crate::image::ObjectFit,
        pixels: crate::image::ImageData,
    ) -> Self {
        self.image = Some((handle, fit));
        self.image_pixels = Some(std::rc::Rc::new(pixels));
        self
    }

    /// Turns this node into a virtualized list: only the rows inside the
    /// viewport exist. `children` is ignored when a spec is present, so the
    /// caller never builds thousands of `Element`s just to have them dropped.
    #[must_use]
    pub fn virtual_rows(
        mut self,
        total: usize,
        row_height: f32,
        gap: f32,
        build: impl Fn(usize) -> Element + 'static,
    ) -> Self {
        self.virtual_spec = Some(std::rc::Rc::new(VirtualSpec {
            total,
            row_height,
            gap,
            overscan: 4,
            build: std::rc::Rc::new(build),
        }));
        self
    }

    pub fn label(mut self, text: impl Into<String>) -> Self {
        let mut style = self.style.font.clone();
        if let Some(color) = self.style.color {
            style = style.color(color);
        }
        self.text = Some(TextContent {
            text: text.into(),
            style,
        });
        self.role = Role::Text;
        self
    }

    pub fn aria_label(mut self, label: impl Into<String>) -> Self {
        self.aria_label = Some(label.into());
        self
    }

    /// Stable identity across frames. Without it siblings match by position,
    /// which silently moves scroll and focus when the list is reordered —
    /// see `UiTree::sync` for the exact rules.
    pub fn key(mut self, key: impl Into<crate::key::WidgetKey>) -> Self {
        self.key = Some(key.into().0);
        self
    }

    pub fn class(mut self, class: impl Into<String>) -> Self {
        self.classes.push(class.into());
        self
    }

    pub fn classes(mut self, classes: impl IntoIterator<Item = impl Into<String>>) -> Self {
        self.classes.extend(classes.into_iter().map(Into::into));
        self
    }

    pub fn has_class(&self, class: &str) -> bool {
        self.classes.iter().any(|value| value == class)
    }

    pub fn style(mut self, style: Style) -> Self {
        self.style = style;
        self
    }

    pub fn child(mut self, child: impl Into<Element>) -> Self {
        self.children.push(child.into());
        self
    }

    /// Scales this node and its subtree at paint time, about this node's own
    /// top-left corner, without touching layout.
    ///
    /// The factor multiplies the painted rectangle, the corner radii, the
    /// border widths and the font size of everything below, so a scaled subtree
    /// is *drawn* at another size rather than relaid out at another size. Text
    /// is therefore rasterized at the scaled size: line breaks were already
    /// decided at layout size, which is exactly what a transform does.
    ///
    /// Same three-consumer contract as [`Element::translate`] (ADR-031): the
    /// scene, hit-testing and the accessibility rects all apply it, or the app
    /// "shows one thing and hits another".
    ///
    /// A non-positive factor is ignored (treated as 1.0): zero-scale would make
    /// hit-testing divide by zero and a negative one mirrors the subtree, which
    /// is a different feature.
    #[must_use]
    pub fn scale(mut self, factor: f32) -> Self {
        self.scale = if factor > 0.0 { factor } else { 1.0 };
        self
    }

    /// Shifts this node and its subtree at paint time, without touching
    /// layout.
    ///
    /// Same family as [`Element::scroll`] and for the same reason (ADR-019): a
    /// sliding panel must not relayout every row it contains. Layout places the
    /// subtree as if the translation were zero; the scene, hit-testing and the
    /// accessibility rects all apply it by the same amount, which is what keeps
    /// "what is drawn" and "what is clicked" together.
    #[must_use]
    pub fn translate(mut self, dx: f32, dy: f32) -> Self {
        self.translate = Point::new(dx, dy);
        self
    }

    /// Sets the paint-time scroll offset of this node's content.
    pub fn scroll(mut self, x: f32, y: f32) -> Self {
        self.scroll = Point::new(x, y);
        self
    }

    pub fn children<I, C>(mut self, children: I) -> Self
    where
        I: IntoIterator<Item = C>,
        C: Into<Element>,
    {
        self.children.extend(children.into_iter().map(Into::into));
        self
    }

    /// Attaches a click handler.
    ///
    /// This deliberately does NOT set `focusable`. It used to, which made
    /// every clickable node — including decorative children inside a control —
    /// a tab stop, and kept disabled controls reachable because nothing could
    /// undo the implicit flag. Keyboard reachability is now decided
    /// explicitly by the widget that owns the interaction: exactly one tab
    /// stop per control (see `gost_widgets::interactive`).
    pub fn on_click(mut self, handler: impl Fn() + 'static) -> Self {
        self.on_click = Some(Rc::new(handler));
        self
    }

    pub fn on_click_at(mut self, handler: impl Fn(Point, Rect) + 'static) -> Self {
        self.on_click_at = Some(Rc::new(handler));
        self
    }

    pub fn on_pointer_move(mut self, handler: impl Fn(Point, Rect) + 'static) -> Self {
        self.on_pointer_move = Some(Rc::new(handler));
        self
    }

    pub fn on_input(mut self, handler: impl Fn(&str) + 'static) -> Self {
        self.on_input = Some(Rc::new(handler));
        self
    }

    /// Routed press handler; return `EventFlow::Stop` to consume the press.
    #[must_use]
    pub fn on_pointer_down(
        mut self,
        handler: impl Fn(crate::event::PointerInfo) -> crate::event::EventFlow + 'static,
    ) -> Self {
        self.on_pointer_down = Some(Rc::new(handler));
        self
    }

    #[must_use]
    pub fn on_pointer_up(
        mut self,
        handler: impl Fn(crate::event::PointerInfo) -> crate::event::EventFlow + 'static,
    ) -> Self {
        self.on_pointer_up = Some(Rc::new(handler));
        self
    }

    #[must_use]
    pub fn on_pointer_enter(
        mut self,
        handler: impl Fn() -> crate::event::EventFlow + 'static,
    ) -> Self {
        self.on_pointer_enter = Some(Rc::new(handler));
        self
    }

    #[must_use]
    pub fn on_pointer_leave(
        mut self,
        handler: impl Fn() -> crate::event::EventFlow + 'static,
    ) -> Self {
        self.on_pointer_leave = Some(Rc::new(handler));
        self
    }

    /// Keyboard handler. Focus scope rules keep it to the focused chain, so a
    /// container that stops propagation is genuinely stopping the bubble and
    /// not merely being in the way.
    #[must_use]
    pub fn on_key_down(
        mut self,
        handler: impl Fn(crate::event::Key, crate::event::Modifiers) -> crate::event::EventFlow
        + 'static,
    ) -> Self {
        self.on_key_down = Some(Rc::new(handler));
        self
    }

    #[must_use]
    pub fn on_wheel(
        mut self,
        handler: impl Fn(f32, crate::event::Modifiers) -> crate::event::EventFlow + 'static,
    ) -> Self {
        self.on_wheel = Some(Rc::new(handler));
        self
    }

    pub fn role(mut self, role: Role) -> Self {
        self.role = role;
        self
    }

    pub fn focusable(mut self, focusable: bool) -> Self {
        self.focusable = focusable;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn selected(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }

    pub fn tag(mut self, tag: &'static str) -> Self {
        self.tag = tag;
        self
    }

    pub fn gap(mut self, gap: f32) -> Self {
        self.style.gap = gap;
        self
    }

    pub fn padding(mut self, padding: impl Into<EdgeInsets>) -> Self {
        self.style.padding = padding.into();
        self
    }

    pub fn padding_xy(mut self, x: f32, y: f32) -> Self {
        self.style.padding = EdgeInsets::xy(x, y);
        self
    }

    pub fn margin(mut self, margin: impl Into<EdgeInsets>) -> Self {
        self.style.margin = margin.into();
        self
    }

    pub fn padding_top(mut self, value: f32) -> Self {
        self.style.padding.top = value;
        self
    }

    pub fn padding_bottom(mut self, value: f32) -> Self {
        self.style.padding.bottom = value;
        self
    }

    pub fn padding_left(mut self, value: f32) -> Self {
        self.style.padding.left = value;
        self
    }

    pub fn padding_right(mut self, value: f32) -> Self {
        self.style.padding.right = value;
        self
    }

    pub fn width(mut self, width: impl Into<Dimension>) -> Self {
        self.style.width = width.into();
        self
    }

    pub fn width_full(mut self) -> Self {
        self.style.width = Dimension::Percent(100.0);
        self
    }

    pub fn height(mut self, height: impl Into<Dimension>) -> Self {
        self.style.height = height.into();
        self
    }

    pub fn size(mut self, width: impl Into<Dimension>, height: impl Into<Dimension>) -> Self {
        self.style.width = width.into();
        self.style.height = height.into();
        self
    }

    /// Flex base size: with `0.0`, `grow` alone decides the width, exactly
    /// like CSS `flex: <grow> 1 0`. Without it a row of labels splits the free
    /// space in proportion to their TEXT, which is why a table's header and
    /// its body used to disagree about column widths.
    pub fn flex_basis(mut self, basis: impl Into<Dimension>) -> Self {
        self.style.flex_basis = basis.into();
        self
    }

    pub fn grow(mut self, grow: f32) -> Self {
        self.style.flex_grow = grow;
        self
    }

    pub fn min_width(mut self, width: impl Into<Dimension>) -> Self {
        self.style.min_width = width.into();
        self
    }

    pub fn min_height(mut self, height: impl Into<Dimension>) -> Self {
        self.style.min_height = height.into();
        self
    }

    pub fn max_width(mut self, width: impl Into<Dimension>) -> Self {
        self.style.max_width = width.into();
        self
    }

    pub fn max_height(mut self, height: impl Into<Dimension>) -> Self {
        self.style.max_height = height.into();
        self
    }

    pub fn align(mut self, align: Align) -> Self {
        self.style.align_items = align;
        self
    }

    pub fn justify(mut self, justify: Justify) -> Self {
        self.style.justify_content = justify;
        self
    }

    pub fn row(mut self) -> Self {
        self.style.direction = FlexDirection::Row;
        self
    }

    pub fn column(mut self) -> Self {
        self.style.direction = FlexDirection::Column;
        self
    }

    pub fn background(mut self, paint: impl Into<Paint>) -> Self {
        self.style.background = Some(paint.into());
        self
    }

    pub fn color(mut self, color: Color) -> Self {
        self.style.color = Some(color);
        if let Some(text) = &mut self.text {
            text.style = text.style.clone().color(color);
        }
        self
    }

    pub fn radius(mut self, radius: impl Into<Corners>) -> Self {
        self.style.radius = radius.into();
        self
    }

    pub fn border(mut self, border: Border) -> Self {
        self.style.border = Some(border);
        self
    }

    pub fn shadow(mut self, shadow: Shadow) -> Self {
        self.style.shadows.push(shadow);
        self
    }

    pub fn opacity(mut self, opacity: f32) -> Self {
        self.style.opacity = opacity.clamp(0.0, 1.0);
        self
    }

    pub fn clip(mut self) -> Self {
        self.style.clip = true;
        self
    }

    pub fn absolute(mut self) -> Self {
        self.style.position = Position::Absolute;
        self
    }

    pub fn left(mut self, value: f32) -> Self {
        self.style.inset.left = crate::geometry::LengthPercentageAuto::Px(value);
        self
    }

    pub fn top(mut self, value: f32) -> Self {
        self.style.inset.top = crate::geometry::LengthPercentageAuto::Px(value);
        self
    }

    pub fn right(mut self, value: f32) -> Self {
        self.style.inset.right = crate::geometry::LengthPercentageAuto::Px(value);
        self
    }

    pub fn bottom(mut self, value: f32) -> Self {
        self.style.inset.bottom = crate::geometry::LengthPercentageAuto::Px(value);
        self
    }

    pub fn left_pct(mut self, value: f32) -> Self {
        self.style.inset.left = crate::geometry::LengthPercentageAuto::Percent(value);
        self
    }

    pub fn top_pct(mut self, value: f32) -> Self {
        self.style.inset.top = crate::geometry::LengthPercentageAuto::Percent(value);
        self
    }

    pub fn font(mut self, font: TextStyle) -> Self {
        self.style.font = font.clone();
        if let Some(text) = &mut self.text {
            text.style = font;
        }
        self
    }

    pub fn size_text(mut self, size: f32) -> Self {
        // Both font stores go through the type's own builder: element knows
        // its text, not how TextStyle lays out its fields.
        self.style.font = self.style.font.clone().size(size);
        if let Some(text) = &mut self.text {
            text.style = text.style.clone().size(size);
        }
        self
    }

    pub fn weight(mut self, weight: Weight) -> Self {
        self.style.font = self.style.font.clone().weight(weight);
        if let Some(text) = &mut self.text {
            text.style = text.style.clone().weight(weight);
        }
        self
    }

    pub fn text_align(mut self, align: TextAlign) -> Self {
        self.style.font = self.style.font.clone().align(align);
        if let Some(text) = &mut self.text {
            text.style = text.style.clone().align(align);
        }
        self
    }

    pub fn nowrap(mut self) -> Self {
        self.style.font = self.style.font.clone().nowrap(true);
        if let Some(text) = &mut self.text {
            text.style = text.style.clone().nowrap(true);
        }
        // A label that cannot wrap must not shrink either, or the two
        // guarantees cancel: taffy clips the run at whatever width the row
        // had left, and the text silently loses its tail. This was invisible
        // until text metrics were corrected (ADR-027): `list-row-meta` needed
        // 39.8 px in a 39.0 px box, and with the old 0.826x metric it looked
        // like it had 6 px of slack it never had.
        self.style.flex_shrink = 0.0;
        self
    }

    pub fn max_lines(mut self, lines: usize) -> Self {
        self.style.font = self.style.font.clone().max_lines(lines);
        if let Some(text) = &mut self.text {
            text.style = text.style.clone().max_lines(lines);
        }
        self
    }

    pub fn ellipsis(mut self) -> Self {
        self.style.font = self.style.font.clone().ellipsis(true);
        if let Some(text) = &mut self.text {
            text.style = text.style.clone().ellipsis(true);
        }
        self
    }

    pub fn letter_spacing(mut self, spacing: f32) -> Self {
        self.style.font = self.style.font.clone().letter_spacing(spacing);
        if let Some(text) = &mut self.text {
            text.style = text.style.clone().letter_spacing(spacing);
        }
        self
    }
}

impl From<&str> for Element {
    fn from(text: &str) -> Self {
        Self::text(text)
    }
}

impl From<String> for Element {
    fn from(text: String) -> Self {
        Self::text(text)
    }
}
