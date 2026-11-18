//! Build → layout → scene → paint pipeline shared by native, web and snapshots.

#![forbid(unsafe_code)]

use std::path::Path;
use std::rc::Rc;

use gost_core::geometry::{Point, Size};
use gost_core::node::UiTree;
use gost_core::{Element, LayoutEngine, NodeId, Theme};
use gost_render::{Damage, Renderer, Scene, build_scene};
use gost_render_cpu::{CpuRenderer, RenderError};
use gost_text::FontRegistry;

#[derive(Debug)]
pub enum RuntimeError {
    Layout(gost_core::LayoutError),
    Render(RenderError),
}

impl std::fmt::Display for RuntimeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Layout(error) => write!(f, "layout: {error}"),
            Self::Render(error) => write!(f, "render: {error}"),
        }
    }
}

impl std::error::Error for RuntimeError {}

impl From<gost_core::LayoutError> for RuntimeError {
    fn from(error: gost_core::LayoutError) -> Self {
        Self::Layout(error)
    }
}

impl From<RenderError> for RuntimeError {
    fn from(error: RenderError) -> Self {
        Self::Render(error)
    }
}

pub struct UiRuntime {
    fonts: Rc<FontRegistry>,
    theme: Theme,
    tree: UiTree,
    layout: LayoutEngine,
    renderer: CpuRenderer,
    viewport: Size,
    scale: f32,
    scene: Scene,
    previous_scene: Option<Scene>,
    pending_damage: Damage,
    focus: Option<NodeId>,
}

impl UiRuntime {
    pub fn new(viewport: Size, theme: Theme) -> Self {
        let fonts = Rc::new(FontRegistry::embedded());
        let renderer = CpuRenderer::new(
            viewport.width.max(1.0) as u32,
            viewport.height.max(1.0) as u32,
            Rc::clone(&fonts),
        );
        Self {
            fonts,
            theme,
            tree: UiTree::default(),
            layout: LayoutEngine::new(),
            renderer,
            viewport,
            scale: 1.0,
            scene: Scene::default(),
            previous_scene: None,
            pending_damage: Damage::Full,
            focus: None,
        }
    }

    pub fn viewport(&self) -> Size {
        self.viewport
    }

    pub fn theme(&self) -> &Theme {
        &self.theme
    }

    pub fn tree(&self) -> &UiTree {
        &self.tree
    }

    pub fn set_theme(&mut self, theme: Theme) {
        self.theme = theme;
    }

    pub fn set_viewport(&mut self, viewport: Size) {
        self.viewport = viewport;
    }

    pub fn set_scale(&mut self, scale: f32) {
        self.scale = scale.max(0.1);
    }

    pub fn scale(&self) -> f32 {
        self.scale
    }

    /// Rebuilds tree/layout/scene without painting. Used by GPU presenters.
    pub fn prepare(&mut self, element: Element) -> Result<(), RuntimeError> {
        let previous = self.previous_scene.take();
        self.tree = UiTree::from_element(element);
        self.layout
            .layout(&mut self.tree, self.viewport, self.fonts.as_ref())?;
        if let Some(id) = self.focus {
            let valid = self
                .tree
                .get(id)
                .is_some_and(|node| node.focusable && !node.disabled);
            if !valid {
                self.focus = None;
            }
        }
        self.scene = build_scene(&self.tree, &self.theme);
        if let Some(rect) = self.focus_rect() {
            let ring = gost_core::Rect::new(
                rect.x - 3.0,
                rect.y - 3.0,
                rect.width + 6.0,
                rect.height + 6.0,
            );
            self.scene.push(gost_render::Primitive::Stroke {
                rect: ring,
                radius: gost_core::Corners {
                    top_left: 7.0,
                    top_right: 7.0,
                    bottom_right: 7.0,
                    bottom_left: 7.0,
                },
                border: gost_core::paint::Border::new(2.0, self.theme.colors.accent),
                opacity: 1.0,
            });
        }
        self.pending_damage = previous
            .map(|previous| self.scene.damage_from(&previous))
            .unwrap_or(Damage::Full);
        Ok(())
    }

    /// Paints the current scene with the CPU renderer.
    pub fn paint_cpu(&mut self) -> Result<(), RuntimeError> {
        let damage = self.pending_damage;
        if damage == Damage::None {
            self.previous_scene = Some(self.scene.clone());
            return Ok(());
        }
        let physical = Size::new(
            self.viewport.width * self.scale,
            self.viewport.height * self.scale,
        );
        let scaled_scene = if (self.scale - 1.0).abs() >= f32::EPSILON {
            Some(self.scene.scaled(self.scale))
        } else {
            None
        };
        let scene = scaled_scene.as_ref().unwrap_or(&self.scene);
        let partial = match damage {
            Damage::Rect(rect) => {
                // A full-size clip mask is only cheaper on small phone pixmaps.
                // Large windows (iPad/desktop/4K) stay on full repaint.
                let pixels = physical.width * physical.height;
                let damage_area = (rect.width + 16.0) * (rect.height + 16.0);
                if pixels > 800_000.0 || damage_area > pixels * 0.5 {
                    self.renderer.begin(physical);
                    for primitive in &scene.primitives {
                        self.renderer.draw(primitive);
                    }
                    self.renderer.end();
                    self.previous_scene = Some(self.scene.clone());
                    return Ok(());
                }
                // Keep antialiased edges/shadows away from the clip boundary.
                let margin = 8.0;
                let rect = gost_core::Rect::new(
                    (rect.x - margin) * self.scale,
                    (rect.y - margin) * self.scale,
                    (rect.width + margin * 2.0) * self.scale,
                    (rect.height + margin * 2.0) * self.scale,
                );
                self.renderer.begin_damage(physical, rect)
            }
            _ => {
                self.renderer.begin(physical);
                false
            }
        };
        let _ = partial;
        for primitive in &scene.primitives {
            self.renderer.draw(primitive);
        }
        self.renderer.end();
        self.previous_scene = Some(self.scene.clone());
        Ok(())
    }

    /// Rebuilds the retained tree, lays it out and repaints on the CPU.
    pub fn set_view(&mut self, element: Element) -> Result<(), RuntimeError> {
        self.prepare(element)?;
        self.paint_cpu()
    }

    pub fn fonts(&self) -> &FontRegistry {
        self.fonts.as_ref()
    }

    /// Rebuilds the scene and repaints after a theme change without touching state.
    pub fn repaint(&mut self) -> Result<(), RuntimeError> {
        self.scene = build_scene(&self.tree, &self.theme);
        self.previous_scene = None;
        self.pending_damage = Damage::Full;
        self.paint_cpu()
    }

    pub fn snapshot(&self, path: impl AsRef<Path>) -> Result<(), RuntimeError> {
        self.renderer.save_png(path).map_err(Into::into)
    }

    /// Semantic nodes for an OS accessibility bridge.
    pub fn accessibility_nodes(&self) -> Vec<AccessibilityNode> {
        let focus = self.focus;
        self.tree
            .iter()
            .filter(|node| {
                node.role != gost_core::Role::Generic || node.text.is_some() || node.focusable
            })
            .map(|node| AccessibilityNode {
                id: node.id.0,
                role: node.role,
                label: node
                    .aria_label
                    .clone()
                    .or_else(|| node.text.as_ref().map(|text| text.text.clone()))
                    .unwrap_or_default(),
                rect: node.rect,
                focusable: node.focusable,
                focused: focus == Some(node.id),
                disabled: node.disabled,
                selected: node.selected,
                clickable: node.on_click.is_some() || node.on_click_at.is_some(),
            })
            .collect()
    }

    /// Semantic tree for a future AccessKit/AT-SPI bridge.
    pub fn accessibility_json(&self) -> String {
        let mut out = String::from("{\"nodes\":[");
        for (index, node) in self.accessibility_nodes().iter().enumerate() {
            if index > 0 {
                out.push(',');
            }
            out.push_str(&format!(
                "{{\"id\":{},\"role\":\"{}\",\"label\":\"{}\",\"x\":{:.1},\"y\":{:.1},\"w\":{:.1},\"h\":{:.1},\"focusable\":{},\"focused\":{},\"disabled\":{},\"selected\":{}}}",
                node.id,
                format!("{:?}", node.role).to_lowercase(),
                json_escape(&node.label),
                node.rect.x,
                node.rect.y,
                node.rect.width,
                node.rect.height,
                node.focusable,
                node.focused,
                node.disabled,
                node.selected
            ));
        }
        out.push_str("]}");
        out
    }

    /// Focuses a semantic node by its stable runtime id.
    pub fn focus_node(&mut self, id: usize) -> bool {
        let node_id = NodeId(id);
        if self
            .tree
            .get(node_id)
            .is_some_and(|node| node.focusable && !node.disabled)
        {
            self.focus = Some(node_id);
            true
        } else {
            false
        }
    }

    /// Activates the click handler of a semantic node.
    pub fn activate_node(&mut self, id: usize) -> bool {
        let Some(node) = self.tree.get(NodeId(id)) else {
            return false;
        };
        if node.disabled {
            return false;
        }
        if let Some(handler) = &node.on_click_at {
            handler(
                gost_core::Point::new(
                    node.rect.x + node.rect.width * 0.5,
                    node.rect.y + node.rect.height * 0.5,
                ),
                node.rect,
            );
            true
        } else if let Some(handler) = &node.on_click {
            handler();
            true
        } else {
            false
        }
    }

    pub fn layout_json(&self) -> String {
        self.tree.layout_json()
    }

    pub fn hit_test(&self, point: Point) -> Option<gost_core::NodeId> {
        self.tree.hit_test(point)
    }

    /// Invokes the click handler of the top-most node at `point`.
    /// Returns `true` when the view should be rebuilt by the caller.
    pub fn click(&self, point: Point) -> bool {
        let Some(id) = self.tree.hit_test(point) else {
            return false;
        };
        let Some(node) = self.tree.get(id) else {
            return false;
        };
        if node.disabled {
            return false;
        }
        if let Some(handler) = &node.on_click_at {
            handler(
                Point::new(point.x - node.rect.x, point.y - node.rect.y),
                node.rect,
            );
            true
        } else if let Some(handler) = &node.on_click {
            handler();
            true
        } else {
            false
        }
    }

    pub fn pointer_move(&self, point: Point) -> bool {
        let Some(id) = self.tree.hit_test(point) else {
            return false;
        };
        let Some(node) = self.tree.get(id) else {
            return false;
        };
        if node.disabled {
            return false;
        }
        if let Some(handler) = &node.on_pointer_move {
            handler(
                Point::new(point.x - node.rect.x, point.y - node.rect.y),
                node.rect,
            );
            true
        } else {
            false
        }
    }

    /// Moves keyboard focus to the next focusable node. Returns true when it changed.
    pub fn focus_next(&mut self, forward: bool) -> bool {
        let ids: Vec<NodeId> = self
            .tree
            .iter()
            .filter(|node| node.focusable && !node.disabled)
            .map(|node| node.id)
            .collect();
        if ids.is_empty() {
            return false;
        }
        let index = self
            .focus
            .and_then(|id| ids.iter().position(|candidate| *candidate == id))
            .map(|index| {
                if forward {
                    (index + 1) % ids.len()
                } else {
                    (index + ids.len() - 1) % ids.len()
                }
            })
            .unwrap_or(0);
        self.focus = Some(ids[index]);
        true
    }

    /// Activates the focused node's click handler.
    pub fn activate_focus(&self) -> bool {
        let Some(node) = self.focus.and_then(|id| self.tree.get(id)) else {
            return false;
        };
        if node.disabled {
            return false;
        }
        if let Some(handler) = &node.on_click_at {
            handler(
                gost_core::Point::new(
                    node.rect.x + node.rect.width * 0.5,
                    node.rect.y + node.rect.height * 0.5,
                ),
                node.rect,
            );
            true
        } else if let Some(handler) = &node.on_click {
            handler();
            true
        } else {
            false
        }
    }

    pub fn focus_rect(&self) -> Option<gost_core::Rect> {
        self.focus
            .and_then(|id| self.tree.get(id))
            .filter(|node| node.focusable && !node.disabled)
            .map(|node| node.rect)
    }

    pub fn scene(&self) -> &Scene {
        &self.scene
    }

    /// Straight RGBA pixels of the last painted frame.
    pub fn rgba(&self) -> &[u8] {
        self.renderer.pixmap().data()
    }
}

#[derive(Clone, Debug)]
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
