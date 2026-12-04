//! Small, dependency-free HTML DOM and DOM→Element bridge for Proto templates.

#![forbid(unsafe_code)]

pub mod aria;

pub use aria::{apply as apply_aria, aria_true, role_from_html};
use std::collections::HashMap;

use gost_core::{Element, IconData, IconShape, PathCommand, PathData, Point, Role, Size};

#[derive(Clone, Debug, Default)]
pub struct HtmlNode {
    pub tag: String,
    pub attrs: HashMap<String, String>,
    pub text: String,
    pub children: Vec<HtmlNode>,
    pub styles: Vec<String>,
}

impl HtmlNode {
    fn element(tag: &str) -> Self {
        Self {
            tag: tag.to_ascii_lowercase(),
            ..Self::default()
        }
    }

    fn class(&self) -> Option<&str> {
        self.attrs.get("class").map(String::as_str)
    }

    fn text_content(&self) -> String {
        let mut text = self.text.clone();
        for child in &self.children {
            let child_text = child.text_content();
            if !text.is_empty() && !text.ends_with(' ') && !child_text.is_empty() {
                text.push(' ');
            }
            text.push_str(&child_text);
        }
        text
    }
}

pub fn parse(input: &str) -> HtmlNode {
    let mut root = HtmlNode::element("#document");
    let mut stack: Vec<(String, Vec<usize>)> = vec![("#document".to_string(), Vec::new())];
    let bytes = input.as_bytes();
    let mut index = 0usize;
    while index < bytes.len() {
        if bytes[index] == b'<' {
            if input[index..].starts_with("<!--") {
                index = input[index + 4..]
                    .find("-->")
                    .map(|end| index + 4 + end + 3)
                    .unwrap_or(bytes.len());
                continue;
            }
            if input[index..].starts_with("</") {
                let Some(end) = input[index..].find('>') else {
                    break;
                };
                let name = input[index + 2..index + end].trim().to_ascii_lowercase();
                if let Some(position) = stack.iter().rposition(|(tag, _)| *tag == name) {
                    stack.truncate(position.max(1));
                }
                index += end + 1;
                continue;
            }
            let Some(end) = input[index..].find('>') else {
                break;
            };
            let raw = input[index + 1..index + end].trim();
            let self_closing = raw.ends_with('/');
            let raw = raw.trim_end_matches('/').trim();
            let (tag, attrs) = parse_tag(raw);
            if tag.is_empty() {
                index += end + 1;
                continue;
            }
            if tag == "script" || tag == "style" {
                let close = format!("</{tag}>");
                let body_start = index + end + 1;
                let close_offset = input[body_start..].to_ascii_lowercase().find(&close);
                if let Some(offset) = close_offset {
                    if tag == "style" {
                        root.styles
                            .push(input[body_start..body_start + offset].to_string());
                    }
                    index = body_start + offset + close.len();
                } else {
                    index = bytes.len();
                }
                continue;
            }
            let parent = stack
                .last()
                .map(|(_, path)| path.clone())
                .unwrap_or_default();
            let mut node = HtmlNode::element(&tag);
            node.attrs = attrs;
            let path = append(&mut root, &parent, node);
            if !self_closing && !is_void(&tag) {
                stack.push((tag, path));
            }
            index += end + 1;
            continue;
        }
        let end = input[index..]
            .find('<')
            .map(|offset| index + offset)
            .unwrap_or(bytes.len());
        let text = decode_entities(input[index..end].trim());
        if !text.is_empty() {
            let parent = stack
                .last()
                .map(|(_, path)| path.clone())
                .unwrap_or_default();
            let mut node = HtmlNode::element("#text");
            node.text = text;
            append(&mut root, &parent, node);
        }
        index = end;
    }
    root
}

fn node_mut<'a>(root: &'a mut HtmlNode, path: &[usize]) -> &'a mut HtmlNode {
    let mut current = root;
    for index in path {
        current = &mut current.children[*index];
    }
    current
}

fn append(root: &mut HtmlNode, parent: &[usize], node: HtmlNode) -> Vec<usize> {
    let parent_node = node_mut(root, parent);
    parent_node.children.push(node);
    let mut path = parent.to_vec();
    path.push(parent_node.children.len() - 1);
    path
}

fn is_void(tag: &str) -> bool {
    matches!(
        tag,
        "area"
            | "base"
            | "br"
            | "col"
            | "embed"
            | "hr"
            | "img"
            | "input"
            | "link"
            | "meta"
            | "param"
            | "source"
            | "track"
            | "wbr"
    )
}

fn parse_tag(raw: &str) -> (String, HashMap<String, String>) {
    let mut pieces = raw.splitn(2, char::is_whitespace);
    let tag = pieces.next().unwrap_or_default().to_ascii_lowercase();
    let mut attrs = HashMap::new();
    let rest = pieces.next().unwrap_or_default();
    let mut index = 0usize;
    let bytes = rest.as_bytes();
    while index < bytes.len() {
        while index < bytes.len() && bytes[index].is_ascii_whitespace() {
            index += 1;
        }
        let start = index;
        while index < bytes.len() && !bytes[index].is_ascii_whitespace() && bytes[index] != b'=' {
            index += 1;
        }
        if start == index {
            break;
        }
        let name = rest[start..index].to_ascii_lowercase();
        while index < bytes.len() && bytes[index].is_ascii_whitespace() {
            index += 1;
        }
        let mut value = String::new();
        if index < bytes.len() && bytes[index] == b'=' {
            index += 1;
            while index < bytes.len() && bytes[index].is_ascii_whitespace() {
                index += 1;
            }
            if index < bytes.len() && (bytes[index] == b'"' || bytes[index] == b'\'') {
                let quote = bytes[index];
                index += 1;
                let value_start = index;
                while index < bytes.len() && bytes[index] != quote {
                    index += 1;
                }
                value = rest[value_start..index].to_string();
                if index < bytes.len() {
                    index += 1;
                }
            } else {
                let value_start = index;
                while index < bytes.len() && !bytes[index].is_ascii_whitespace() {
                    index += 1;
                }
                value = rest[value_start..index].to_string();
            }
        }
        attrs.insert(name, decode_entities(&value));
    }
    (tag, attrs)
}

fn decode_entities(text: &str) -> String {
    text.replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&nbsp;", " ")
}

pub fn render_html(input: &str, sheet: Option<&gost_css::Stylesheet>) -> Element {
    render_html_at(input, sheet, f32::INFINITY)
}

pub fn render_html_at(
    input: &str,
    sheet: Option<&gost_css::Stylesheet>,
    viewport_width: f32,
) -> Element {
    let document = parse(input);
    render_node_at(&document, sheet, viewport_width)
}

/// Convert an already-parsed (and possibly mutated) DOM.
pub fn render_node_at(
    document: &HtmlNode,
    sheet: Option<&gost_css::Stylesheet>,
    viewport_width: f32,
) -> Element {
    let mut root = Element::new("html").column().width_full();
    for child in &document.children {
        if let Some(element) = convert(child) {
            root = root.child(element);
        }
    }
    if let Some(sheet) = sheet {
        gost_css::apply_with_width(&mut root, sheet, viewport_width);
    }
    for style in &document.styles {
        if let Ok(sheet) = gost_css::parse_lenient(style) {
            gost_css::apply_with_width(&mut root, &sheet, viewport_width);
        }
    }
    root
}

fn convert_svg(node: &HtmlNode) -> Element {
    let view = node
        .attrs
        .get("viewbox")
        .or_else(|| node.attrs.get("viewBox"))
        .map(String::as_str)
        .unwrap_or("0 0 24 24");
    let values: Vec<f32> = view
        .split_whitespace()
        .filter_map(|value| value.parse().ok())
        .collect();
    let view_width = values.get(2).copied().unwrap_or(24.0).max(1.0);
    let view_height = values.get(3).copied().unwrap_or(24.0).max(1.0);
    let mut shapes = Vec::new();
    for child in &node.children {
        let Some(path) = svg_shape_path(child) else {
            continue;
        };
        let fill = child.attrs.get("fill").is_none_or(|value| value != "none");
        let stroke = child
            .attrs
            .get("stroke-width")
            .and_then(|value| value.parse().ok())
            .or_else(|| {
                child
                    .attrs
                    .get("stroke")
                    .filter(|value| *value != "none")
                    .map(|_| 1.0)
            });
        shapes.push(IconShape { path, fill, stroke });
    }
    let width = node
        .attrs
        .get("width")
        .and_then(|value| value.trim_end_matches("px").parse().ok())
        .unwrap_or(view_width);
    let height = node
        .attrs
        .get("height")
        .and_then(|value| value.trim_end_matches("px").parse().ok())
        .unwrap_or(view_height);
    let mut element = Element::new("icon")
        .icon(IconData {
            view_box: Size::new(view_width, view_height),
            shapes,
        })
        .size(width, height)
        .role(Role::Image);
    for class in node.class().unwrap_or_default().split_whitespace() {
        element = element.class(class);
    }
    if let Some(style) = node.attrs.get("style") {
        let _ = gost_css::apply_inline(&mut element, style);
    }
    element
}

fn svg_shape_path(node: &HtmlNode) -> Option<PathData> {
    match node.tag.as_str() {
        "path" => PathData::parse_svg(node.attrs.get("d")?),
        "rect" => {
            let value = |name: &str| -> f32 {
                node.attrs
                    .get(name)
                    .and_then(|value| value.trim_end_matches("px").parse().ok())
                    .unwrap_or(0.0)
            };
            Some(PathData::from_rect(
                value("x"),
                value("y"),
                value("width"),
                value("height"),
                value("rx").max(value("ry")),
            ))
        }
        "circle" => {
            let cx = node
                .attrs
                .get("cx")
                .and_then(|value| value.parse().ok())
                .unwrap_or(0.0);
            let cy = node
                .attrs
                .get("cy")
                .and_then(|value| value.parse().ok())
                .unwrap_or(0.0);
            let radius = node
                .attrs
                .get("r")
                .and_then(|value| value.parse().ok())
                .unwrap_or(0.0);
            Some(PathData::from_circle(cx, cy, radius))
        }
        "line" => {
            let value = |name: &str| -> f32 {
                node.attrs
                    .get(name)
                    .and_then(|value| value.parse().ok())
                    .unwrap_or(0.0)
            };
            Some(PathData {
                commands: vec![
                    PathCommand::MoveTo(Point::new(value("x1"), value("y1"))),
                    PathCommand::LineTo(Point::new(value("x2"), value("y2"))),
                ],
            })
        }
        _ => None,
    }
}

fn convert(node: &HtmlNode) -> Option<Element> {
    if node.tag == "#text" {
        return (!node.text.trim().is_empty())
            .then(|| Element::new("text").label(node.text.trim()));
    }
    if node.tag == "svg" {
        return Some(convert_svg(node));
    }
    let mut element = Element::new(match node.tag.as_str() {
        "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => "text",
        "p" | "span" | "label" | "li" => "text",
        "button" => "button",
        "input" => "input",
        "img" => "img",
        "br" => "br",
        "body" => "body",
        "main" => "main",
        "section" => "section",
        "aside" => "aside",
        "nav" => "nav",
        "header" => "header",
        "footer" => "footer",
        _ => "div",
    });
    for class in node.class().unwrap_or_default().split_whitespace() {
        element = element.class(class);
    }
    match node.tag.as_str() {
        "h1" => {
            element = element.font(gost_core::TextStyle::new(30.0).weight(gost_core::Weight::Bold))
        }
        "h2" => {
            element = element.font(gost_core::TextStyle::new(24.0).weight(gost_core::Weight::Bold))
        }
        "h3" => {
            element = element.font(gost_core::TextStyle::new(20.0).weight(gost_core::Weight::Bold))
        }
        "p" | "span" | "label" | "li" => element = element.font(gost_core::TextStyle::new(14.0)),
        "button" => {
            element = element
                .role(Role::Button)
                .focusable(true)
                .height(36.0)
                .padding_xy(12.0, 0.0);
        }
        "input" => {
            element = element.role(Role::TextInput).focusable(true).height(36.0);
        }
        "br" => return Some(Element::new("spacer").height(8.0)),
        _ => {
            if matches!(
                node.tag.as_str(),
                "body" | "main" | "section" | "aside" | "nav" | "header" | "footer" | "div"
            ) {
                element = element.column();
            }
        }
    }
    let text = node.text_content();
    if !text.trim().is_empty()
        && matches!(
            node.tag.as_str(),
            "h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "p" | "span" | "label" | "li" | "button"
        )
    {
        element = element.label(text.trim());
    } else {
        for child in &node.children {
            if let Some(child) = convert(child) {
                element = element.child(child);
            }
        }
    }
    if node.tag == "button" {
        element = element.role(Role::Button).focusable(true);
    } else if node.tag == "input" {
        element = element.role(Role::TextInput).focusable(true);
    }
    if let Some(style) = node.attrs.get("style") {
        let _ = gost_css::apply_inline(&mut element, style);
    }
    // ARIA last: an explicit role wins over the tag, and a hidden node drops
    // the subtree entirely.
    aria::apply(&node.attrs, element)
}

#[cfg(test)]
mod tests {
    use super::*;
    use gost_core::{Color, Paint};

    #[test]
    fn parses_nested_dom_and_entities() {
        let document = parse("<main><h1>A &amp; B</h1><p>one <b>two</b></p></main>");
        let main = &document.children[0];
        assert_eq!(main.tag, "main");
        assert_eq!(main.children[0].text_content(), "A & B");
        assert_eq!(main.children[1].text_content(), "one two");
    }

    #[test]
    fn style_block_is_applied() {
        let html = r#"<style>.card { gap: 11px; }</style><div class="card">X</div>"#;
        let root = render_html(html, None);
        assert_eq!(root.children[0].style.gap, 11.0);
    }

    #[test]
    fn inline_style_and_svg_path_are_interpreted() {
        let html = r##"<div class="row" style="padding: 9px;"><svg viewBox="0 0 10 10" width="16" height="16"><path d="M1 1L9 9" stroke="#fff" stroke-width="2" fill="none"/></svg></div>"##;
        let root = render_html(html, None);
        let row = &root.children[0];
        assert_eq!(row.style.padding, gost_core::EdgeInsets::all(9.0));
        let svg = &row.children[0];
        let icon = svg.icon.as_ref().expect("svg icon");
        assert_eq!(icon.view_box, gost_core::Size::new(10.0, 10.0));
        assert_eq!(icon.shapes.len(), 1);
        assert!(!icon.shapes[0].fill);
        assert_eq!(icon.shapes[0].stroke, Some(2.0));
    }

    #[test]
    fn css_pseudo_classes_apply_to_html() {
        let html = r#"<div class="list"><div>One</div><div>Two</div></div>"#;
        let css = ".list div:last-child { opacity: 0.4; }";
        let root = render_html(html, Some(&gost_css::parse(css).unwrap()));
        let list = &root.children[0];
        assert_eq!(list.children[1].style.opacity, 0.4);
        assert_ne!(list.children[0].style.opacity, 0.4);
    }

    #[test]
    fn grid_template_columns_reach_style() {
        let html = r#"<main class="grid"><span>A</span><span>B</span></main>"#;
        let css = ".grid { display: grid; grid-template-columns: repeat(2, 1fr); gap: 8px; }";
        let sheet = gost_css::parse(css).unwrap();
        let root = render_html(html, Some(&sheet));
        let grid = &root.children[0];
        assert_eq!(grid.style.display, gost_core::Display::Grid);
        assert_eq!(grid.style.grid_columns.len(), 2);
        assert_eq!(grid.style.gap, 8.0);
    }

    #[test]
    fn media_query_changes_rendered_gap() {
        let html = r#"<main class="app"><h1>GOST UI</h1></main>"#;
        let css = ".app { gap: 4px; } @media (max-width: 640px) { .app { gap: 16px; } }";
        let sheet = gost_css::parse(css).unwrap();
        let wide = render_html_at(html, Some(&sheet), 900.0);
        let narrow = render_html_at(html, Some(&sheet), 393.0);
        assert_eq!(wide.children[0].style.gap, 4.0);
        assert_eq!(narrow.children[0].style.gap, 16.0);
    }

    #[test]
    fn svg_supports_rect_circle_and_line() {
        let html = r##"<svg viewBox="0 0 20 20"><rect x="2" y="3" width="8" height="6" rx="2"/><circle cx="15" cy="5" r="3"/><line x1="0" y1="18" x2="20" y2="18" stroke="#fff"/></svg>"##;
        let root = render_html(html, None);
        let icon = root.children[0].icon.as_ref().expect("icon");
        assert_eq!(icon.shapes.len(), 3);
        assert_eq!(icon.shapes[2].stroke, Some(1.0));
    }

    #[test]
    fn renders_html_with_css_classes() {
        let html = r#"<main class="app"><h1 class="title">GOST UI &amp; Co</h1><button class="cta">Connect</button></main>"#;
        let css = ":root { --accent: #7e24fd; } .app { gap: 12px; } .app .title { color: var(--accent); font-size: 30px; } .cta { background: #12866d; padding: 10px; }";
        let root = render_html(html, Some(&gost_css::parse(css).unwrap()));
        let main = &root.children[0];
        assert_eq!(main.tag, "main");
        assert!(main.has_class("app"));
        assert_eq!(main.style.gap, 12.0);
        let title = &main.children[0];
        assert_eq!(title.style.color, Some(Color::hex(0x7e24fd)));
        assert_eq!(title.text.as_ref().unwrap().text, "GOST UI & Co");
        let button = &main.children[1];
        assert_eq!(button.role, Role::Button);
        assert!(button.focusable);
        assert_eq!(
            button.style.background,
            Some(Paint::Solid(Color::hex(0x12866d)))
        );
    }
}
