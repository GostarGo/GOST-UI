//! Optional external CSS layer with a deliberately small subset.
//!
//! This is *not* a browser CSS engine: no combinators, pseudo-classes,
//! `@media`, inheritance or CSS variables. It exists so prototypes and
//! tooling can override a few typed props without recompiling, while the
//! typed widget API remains the primary way to build UI.

#![forbid(unsafe_code)]

use std::collections::HashMap;

use gost_core::{
    Align, Border, Color, Corners, Dimension, EdgeInsets, Element, FlexDirection, Justify, Paint,
    Position, Shadow, Style, TextAlign, Weight, style::GridTrack,
};

#[derive(Clone, Debug, Default)]
pub struct Stylesheet {
    rules: Vec<Rule>,
}

#[derive(Clone, Debug)]
struct Rule {
    selectors: Vec<Selector>,
    declarations: Declarations,
    media_min_width: Option<f32>,
    media_max_width: Option<f32>,
    order: usize,
}

#[derive(Clone, Debug, Default)]
struct Selector {
    parts: Vec<SimpleSelector>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Pseudo {
    FirstChild,
    LastChild,
    NthChild(usize),
    Disabled,
    Selected,
}

#[derive(Clone, Debug, Default)]
struct SimpleSelector {
    tag: Option<String>,
    classes: Vec<String>,
    pseudos: Vec<Pseudo>,
}

#[derive(Clone, Debug)]
struct AncestorInfo {
    tag: &'static str,
    classes: Vec<String>,
}

impl SimpleSelector {
    fn matches(
        &self,
        tag: &str,
        classes: &[String],
        disabled: bool,
        selected: bool,
        index: usize,
        siblings: usize,
    ) -> bool {
        if let Some(expected) = &self.tag
            && tag != expected.as_str()
        {
            return false;
        }
        if !self
            .classes
            .iter()
            .all(|class| classes.iter().any(|candidate| candidate == class))
        {
            return false;
        }
        self.pseudos.iter().all(|pseudo| match pseudo {
            Pseudo::FirstChild => index == 0,
            Pseudo::LastChild => index + 1 == siblings,
            Pseudo::NthChild(n) => (index + 1).is_multiple_of(*n),
            Pseudo::Disabled => disabled,
            Pseudo::Selected => selected,
        })
    }

    fn specificity(&self) -> u32 {
        u32::from(self.tag.is_some())
            + self.classes.len() as u32 * 10
            + self.pseudos.len() as u32 * 10
    }
}

impl Selector {
    fn specificity(&self) -> u32 {
        self.parts.iter().map(SimpleSelector::specificity).sum()
    }

    fn matches(
        &self,
        element: &Element,
        ancestors: &[AncestorInfo],
        index: usize,
        siblings: usize,
    ) -> bool {
        let Some((last, rest)) = self.parts.split_last() else {
            return false;
        };
        if !last.matches(
            element.tag,
            &element.classes,
            element.disabled,
            element.selected,
            index,
            siblings,
        ) {
            return false;
        }
        let mut ancestors = ancestors.iter().rev();
        for part in rest.iter().rev() {
            let mut found = false;
            for ancestor in ancestors.by_ref() {
                if part.matches(ancestor.tag, &ancestor.classes, false, false, 0, 1) {
                    found = true;
                    break;
                }
            }
            if !found {
                return false;
            }
        }
        true
    }
}

#[derive(Clone, Debug, Default)]
struct Declarations {
    display: Option<gost_core::Display>,
    direction: Option<FlexDirection>,
    flex_grow: Option<f32>,
    flex_shrink: Option<f32>,
    flex_basis: Option<Dimension>,
    aspect_ratio: Option<f32>,
    align: Option<Align>,
    justify: Option<Justify>,
    gap: Option<f32>,
    col_gap: Option<f32>,
    clip: Option<bool>,
    margin_top: Option<f32>,
    margin_right: Option<f32>,
    margin_bottom: Option<f32>,
    margin_left: Option<f32>,
    margin_left_auto: bool,
    margin_right_auto: bool,
    margin_top_auto: bool,
    margin_bottom_auto: bool,
    position: Option<Position>,
    top: Option<f32>,
    right: Option<f32>,
    bottom: Option<f32>,
    left: Option<f32>,
    grid_columns: Option<Vec<GridTrack>>,
    padding: Option<EdgeInsets>,
    margin: Option<EdgeInsets>,
    width: Option<Dimension>,
    height: Option<Dimension>,
    min_width: Option<Dimension>,
    min_height: Option<Dimension>,
    max_width: Option<Dimension>,
    max_height: Option<Dimension>,
    background: Option<Paint>,
    color: Option<Color>,
    radius: Option<Corners>,
    border: Option<Border>,
    shadows: Option<Vec<Shadow>>,
    opacity: Option<f32>,
    font_size: Option<f32>,
    font_weight: Option<Weight>,
    line_height: Option<f32>,
    letter_spacing: Option<f32>,
    nowrap: Option<bool>,
    text_align: Option<TextAlign>,
    text_transform: Option<TextTransform>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum TextTransform {
    Uppercase,
    Lowercase,
    Capitalize,
}

pub fn parse(input: &str) -> Result<Stylesheet, String> {
    parse_theme(input, false, false)
}

pub fn parse_light(input: &str) -> Result<Stylesheet, String> {
    parse_theme(input, true, false)
}

/// Best-effort parser for Proto stylesheets: skips pseudo/media rules that the
/// subset cannot express, but keeps supported tag/class/descendant rules.
pub fn parse_lenient(input: &str) -> Result<Stylesheet, String> {
    parse_theme(input, false, true)
}

fn parse_theme(input: &str, light: bool, lenient: bool) -> Result<Stylesheet, String> {
    let source = strip_unsupported_at_rules(&strip_comments(input));
    let mut variables = HashMap::new();
    let mut light_variables = HashMap::new();
    let mut scan = 0usize;
    while let Some(start) = source[scan..].find('{') {
        let selector_start = scan;
        let selector_text = source[selector_start..selector_start + start].trim();
        let body_start = selector_start + start + 1;
        let Some(end) = source[body_start..].find('}') else {
            break;
        };
        let body = &source[body_start..body_start + end];
        scan = body_start + end + 1;
        if selector_text.contains(":root") {
            let target = if selector_text.contains("data-theme=\"light\"") {
                &mut light_variables
            } else {
                &mut variables
            };
            for declaration in body.split(';') {
                if let Some((property, value)) = declaration.split_once(':') {
                    let property = property.trim();
                    if let Some(name) = property.strip_prefix("--") {
                        target.insert(name.trim().to_string(), value.trim().to_string());
                    }
                }
            }
        }
    }
    let variables = if light { light_variables } else { variables };
    let mut rules = Vec::new();
    let mut order = 0usize;
    parse_rules(
        &source, &variables, None, None, &mut rules, &mut order, lenient,
    )?;
    Ok(Stylesheet { rules })
}

fn strip_unsupported_at_rules(source: &str) -> String {
    let mut output = String::with_capacity(source.len());
    let mut index = 0usize;
    while index < source.len() {
        let rest = &source[index..];
        let Some(at) = rest.find('@') else {
            output.push_str(rest);
            break;
        };
        output.push_str(&rest[..at]);
        index += at;
        let name_end = source[index + 1..]
            .find(|c: char| c.is_whitespace() || c == '{' || c == ';')
            .map(|offset| index + 1 + offset)
            .unwrap_or(source.len());
        let name = &source[index + 1..name_end];
        if name == "media" {
            output.push('@');
            index += 1;
            continue;
        }
        let next = source[name_end..].find(['{', ';']);
        match next.map(|offset| name_end + offset) {
            Some(pos) if source.as_bytes()[pos] == b'{' => {
                if let Some(end) = find_block_end(source, pos + 1) {
                    index = end + 1;
                } else {
                    break;
                }
            }
            Some(pos) => index = pos + 1,
            None => break,
        }
    }
    output
}

fn find_block_end(source: &str, body_start: usize) -> Option<usize> {
    let mut depth = 1usize;
    for (offset, ch) in source[body_start..].char_indices() {
        match ch {
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    return Some(body_start + offset);
                }
            }
            _ => {}
        }
    }
    None
}

fn parse_rules(
    source: &str,
    variables: &HashMap<String, String>,
    media_min_width: Option<f32>,
    media_max_width: Option<f32>,
    rules: &mut Vec<Rule>,
    order: &mut usize,
    lenient: bool,
) -> Result<(), String> {
    let mut index = 0usize;
    while let Some(start) = source[index..].find('{') {
        let selector_start = index;
        let selector_text = source[selector_start..selector_start + start].trim();
        let body_start = selector_start + start + 1;
        if selector_text.starts_with('@') && !selector_text.starts_with("@media") {
            let Some(end) = find_block_end(source, body_start) else {
                return Err("unclosed at-rule".to_string());
            };
            index = end;
            continue;
        }
        if selector_text.starts_with("@media") {
            let Some(end) = find_block_end(source, body_start) else {
                return Err("unclosed @media block".to_string());
            };
            let condition = selector_text
                .strip_prefix("@media")
                .unwrap_or_default()
                .trim();
            let parse_threshold = |name: &str| -> Option<f32> {
                condition
                    .split(name)
                    .nth(1)
                    .and_then(|value| value.split([')', 'p']).next())
                    .and_then(|value| value.trim().parse::<f32>().ok())
            };
            let min_width = parse_threshold("min-width:").or(media_min_width);
            let max_width = parse_threshold("max-width:").or(media_max_width);
            parse_rules(
                &source[body_start..end],
                variables,
                min_width,
                max_width,
                rules,
                order,
                lenient,
            )?;
            index = end + 1;
            continue;
        }
        let Some(end) = source[body_start..].find('}') else {
            return Err("unclosed declaration block".to_string());
        };
        let body = &source[body_start..body_start + end];
        index = body_start + end + 1;
        if selector_text.is_empty() || selector_text.starts_with('@') {
            continue;
        }
        if selector_text.contains(":root") {
            continue;
        }
        let declarations = parse_declarations(body, variables, lenient)?;
        let mut selectors = Vec::new();
        for selector in selector_text.split(',') {
            match parse_selector(selector.trim()) {
                Ok(selector) => selectors.push(selector),
                Err(error) => {
                    if !lenient {
                        return Err(error);
                    }
                }
            }
        }
        if selectors.is_empty() {
            continue;
        }
        rules.push(Rule {
            selectors,
            declarations,
            media_min_width,
            media_max_width,
            order: *order,
        });
        *order += 1;
    }
    Ok(())
}

/// Applies a single inline declaration block to one element.
pub fn apply_inline(element: &mut Element, declarations: &str) -> Result<(), String> {
    let sheet = parse(&format!(" .inline {{ {declarations} }}"))?;
    element.classes.push("inline".to_string());
    apply(element, &sheet);
    Ok(())
}

/// Applies the stylesheet to an element tree, in place.
pub fn apply(root: &mut Element, sheet: &Stylesheet) {
    apply_with_width(root, sheet, f32::INFINITY);
}

pub fn apply_with_width(root: &mut Element, sheet: &Stylesheet, width: f32) {
    let mut ancestors = Vec::new();
    apply_element(root, sheet, &mut ancestors, width, 0, 1);
}

fn apply_element(
    element: &mut Element,
    sheet: &Stylesheet,
    ancestors: &mut Vec<AncestorInfo>,
    width: f32,
    index: usize,
    siblings: usize,
) {
    let mut matched: Vec<(u32, usize, &Rule)> = Vec::new();
    for rule in &sheet.rules {
        if let Some(min_width) = rule.media_min_width
            && width < min_width - 0.5
        {
            continue;
        }
        if let Some(max_width) = rule.media_max_width
            && width > max_width + 0.5
        {
            continue;
        }
        let specificity = rule
            .selectors
            .iter()
            .filter(|selector| selector.matches(element, ancestors, index, siblings))
            .map(Selector::specificity)
            .max();
        if let Some(specificity) = specificity {
            matched.push((specificity, rule.order, rule));
        }
    }
    matched.sort_by_key(|(specificity, order, _)| (*specificity, *order));
    for (_, _, rule) in matched {
        apply_declarations(element, &rule.declarations);
    }
    ancestors.push(AncestorInfo {
        tag: element.tag,
        classes: element.classes.clone(),
    });
    let sibling_count = element.children.len();
    for (child_index, child) in element.children.iter_mut().enumerate() {
        apply_element(child, sheet, ancestors, width, child_index, sibling_count);
    }
    ancestors.pop();
}

fn apply_declarations(element: &mut Element, declarations: &Declarations) {
    let style: &mut Style = &mut element.style;
    if let Some(value) = declarations.display {
        style.display = value;
        // CSS flex defaults to row; our Element containers default to block column.
        if value == gost_core::Display::Flex && declarations.direction.is_none() {
            style.direction = FlexDirection::Row;
        }
    }
    if let Some(value) = declarations.direction {
        style.direction = value;
    }
    if let Some(value) = declarations.flex_grow {
        style.flex_grow = value;
    }
    if let Some(value) = declarations.flex_shrink {
        style.flex_shrink = value;
    }
    if let Some(value) = declarations.flex_basis {
        style.flex_basis = value;
    }
    if let Some(value) = declarations.aspect_ratio {
        style.aspect_ratio = Some(value);
    }
    if let Some(value) = declarations.align {
        style.align_items = value;
    }
    if let Some(value) = declarations.justify {
        style.justify_content = value;
    }
    if let Some(value) = declarations.gap {
        style.gap = value;
    }
    if let Some(value) = declarations.col_gap {
        style.gap = style.gap.max(value);
    }
    if let Some(value) = declarations.clip {
        style.clip = value;
    }
    if let Some(value) = declarations.margin_top {
        style.margin.top = value;
    }
    if let Some(value) = declarations.margin_right {
        style.margin.right = value;
    }
    if let Some(value) = declarations.margin_bottom {
        style.margin.bottom = value;
    }
    if let Some(value) = declarations.margin_left {
        style.margin.left = value;
    }
    style.margin_left_auto = declarations.margin_left_auto;
    style.margin_right_auto = declarations.margin_right_auto;
    style.margin_top_auto = declarations.margin_top_auto;
    style.margin_bottom_auto = declarations.margin_bottom_auto;
    if let Some(value) = declarations.position {
        style.position = value;
    }
    if let Some(value) = declarations.top {
        style.inset.top = value.into();
    }
    if let Some(value) = declarations.right {
        style.inset.right = value.into();
    }
    if let Some(value) = declarations.bottom {
        style.inset.bottom = value.into();
    }
    if let Some(value) = declarations.left {
        style.inset.left = value.into();
    }
    if let Some(value) = &declarations.grid_columns {
        style.grid_columns = value.clone();
    }
    if let Some(value) = declarations.padding {
        style.padding = value;
    }
    if let Some(value) = declarations.margin {
        style.margin = value;
    }
    if let Some(value) = declarations.width {
        style.width = value;
    }
    if let Some(value) = declarations.height {
        style.height = value;
    }
    if let Some(value) = declarations.min_width {
        style.min_width = value;
    }
    if let Some(value) = declarations.min_height {
        style.min_height = value;
    }
    if let Some(value) = declarations.max_width {
        style.max_width = value;
    }
    if let Some(value) = declarations.max_height {
        style.max_height = value;
    }
    if let Some(value) = &declarations.background {
        style.background = Some(value.clone());
    }
    if let Some(value) = declarations.color {
        style.color = Some(value);
        if let Some(text) = &mut element.text {
            text.style.color = Some(value);
        }
    }
    if let Some(value) = declarations.radius {
        style.radius = value;
    }
    if let Some(value) = declarations.border {
        style.border = Some(value);
    }
    if let Some(value) = &declarations.shadows {
        style.shadows = value.clone();
    }
    if let Some(value) = declarations.opacity {
        style.opacity = value.clamp(0.0, 1.0);
    }
    if let Some(value) = declarations.font_size {
        style.font.size = value;
        if let Some(text) = &mut element.text {
            text.style.size = value;
        }
    }
    if let Some(value) = declarations.line_height {
        style.font.line_height = Some(value);
        if let Some(text) = &mut element.text {
            text.style.line_height = Some(value);
        }
    }
    if let Some(value) = declarations.letter_spacing {
        style.font.letter_spacing = value;
        if let Some(text) = &mut element.text {
            text.style.letter_spacing = value;
        }
    }
    if let Some(value) = declarations.nowrap {
        style.font.nowrap = value;
        if let Some(text) = &mut element.text {
            text.style.nowrap = value;
        }
    }
    if let Some(value) = declarations.font_weight {
        style.font.weight = value;
        if let Some(text) = &mut element.text {
            text.style.weight = value;
        }
    }
    if let Some(value) = declarations.text_align {
        style.font.align = value;
        if let Some(text) = &mut element.text {
            text.style.align = value;
        }
    }
    if let Some(transform) = declarations.text_transform
        && let Some(text) = &mut element.text
    {
        text.text = match transform {
            TextTransform::Uppercase => text.text.to_uppercase(),
            TextTransform::Lowercase => text.text.to_lowercase(),
            TextTransform::Capitalize => text
                .text
                .split_inclusive(' ')
                .map(|word| {
                    let mut chars = word.chars();
                    match chars.next() {
                        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
                        None => String::new(),
                    }
                })
                .collect(),
        };
    }
}

fn strip_comments(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut chars = input.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '/' && chars.peek() == Some(&'*') {
            chars.next();
            let mut previous = '\0';
            for next in chars.by_ref() {
                if previous == '*' && next == '/' {
                    break;
                }
                previous = next;
            }
        } else {
            out.push(ch);
        }
    }
    out
}

fn resolve_variables(value: &str, variables: &HashMap<String, String>) -> String {
    let mut result = value.to_string();
    for _ in 0..8 {
        let Some(start) = result.find("var(") else {
            break;
        };
        let Some(relative_end) = result[start..].find(')') else {
            break;
        };
        let end = start + relative_end;
        let inside = &result[start + 4..end];
        let (name, fallback) = inside
            .split_once(',')
            .map(|(name, fallback)| (name.trim(), Some(fallback.trim())))
            .unwrap_or((inside.trim(), None));
        let name = name.strip_prefix("--").unwrap_or(name);
        let replacement = variables
            .get(name)
            .map(String::as_str)
            .or(fallback)
            .unwrap_or("0")
            .to_owned();
        result.replace_range(start..=end, &replacement);
    }
    result
}

fn parse_selector(text: &str) -> Result<Selector, String> {
    if text.is_empty() || text.contains(['>', '+', '~']) {
        return Err(format!("unsupported selector: {text}"));
    }
    let mut parts = Vec::new();
    for compound in text.split_whitespace() {
        let mut part = SimpleSelector::default();
        let mut chunks = compound.split(':');
        let base = chunks.next().unwrap_or_default();
        let mut pieces = base.split('.');
        let tag = pieces.next().unwrap_or_default();
        if !tag.is_empty() {
            part.tag = Some(tag.to_string());
        }
        for class in pieces {
            if class.is_empty() {
                return Err(format!("bad class selector: {text}"));
            }
            part.classes.push(class.to_string());
        }
        for pseudo in chunks {
            part.pseudos.push(match pseudo {
                "first-child" => Pseudo::FirstChild,
                "last-child" => Pseudo::LastChild,
                "disabled" => Pseudo::Disabled,
                "selected" | "checked" => Pseudo::Selected,
                other if other.starts_with("nth-child(") && other.ends_with(')') => {
                    let number = &other[10..other.len() - 1];
                    Pseudo::NthChild(
                        number
                            .parse::<usize>()
                            .map_err(|_| format!("unsupported pseudo: {other}"))?,
                    )
                }
                other => return Err(format!("unsupported pseudo: {other}")),
            });
        }
        if part.tag.is_none() && part.classes.is_empty() && part.pseudos.is_empty() {
            return Err(format!("empty selector: {text}"));
        }
        parts.push(part);
    }
    if parts.is_empty() {
        return Err("empty selector".to_string());
    }
    Ok(Selector { parts })
}

fn parse_declarations(
    body: &str,
    variables: &HashMap<String, String>,
    lenient: bool,
) -> Result<Declarations, String> {
    let mut declarations = Declarations::default();
    for declaration in body.split(';') {
        let declaration = declaration.trim();
        if declaration.is_empty() {
            continue;
        }
        let Some((property, value)) = declaration.split_once(':') else {
            continue;
        };
        let property = property.trim().to_ascii_lowercase();
        let value = resolve_variables(value.trim(), variables);
        let value = value.trim_end_matches("!important").trim_end().to_string();
        if let Err(error) = apply_declaration(&property, &value, &mut declarations)
            && !lenient
        {
            return Err(error);
        }
    }
    Ok(declarations)
}

fn apply_declaration(
    property: &str,
    value: &str,
    declarations: &mut Declarations,
) -> Result<(), String> {
    match property {
        "display" => {
            declarations.display = Some(match value {
                "none" => gost_core::Display::None,
                "grid" => gost_core::Display::Grid,
                _ => gost_core::Display::Flex,
            });
        }
        "flex" => {
            let parts: Vec<&str> = value.split_whitespace().collect();
            let grow = parts
                .first()
                .and_then(|value| value.parse().ok())
                .unwrap_or(0.0);
            declarations.flex_grow = Some(grow);
            if let Some(shrink) = parts.get(1) {
                if let Ok(shrink) = shrink.parse() {
                    declarations.flex_shrink = Some(shrink);
                }
            } else {
                declarations.flex_basis = Some(Dimension::Px(0.0));
            }
            if let Some(basis) = parts.get(2)
                && *basis != "auto"
            {
                declarations.flex_basis = Some(dimension(basis)?);
            }
        }
        "flex-grow" => {
            declarations.flex_grow = Some(value.parse().map_err(|_| "bad flex-grow")?);
        }
        "flex-shrink" => {
            declarations.flex_shrink = Some(value.parse().map_err(|_| "bad flex-shrink")?);
        }
        "flex-basis" => {
            declarations.flex_basis = Some(dimension(value)?);
        }
        "aspect-ratio" => {
            let ratio = if let Some((w, h)) = value.split_once('/') {
                let w: f32 = w.trim().parse().map_err(|_| "bad aspect-ratio")?;
                let h: f32 = h.trim().parse().map_err(|_| "bad aspect-ratio")?;
                w / h
            } else {
                value.parse().map_err(|_| "bad aspect-ratio")?
            };
            declarations.aspect_ratio = Some(ratio);
        }
        "flex-direction" => {
            declarations.direction = Some(if value.starts_with("column") {
                FlexDirection::Column
            } else {
                FlexDirection::Row
            });
        }
        "align-items" => {
            declarations.align = Some(match value {
                "center" => Align::Center,
                "flex-end" | "end" => Align::End,
                "flex-start" | "start" => Align::Start,
                _ => Align::Stretch,
            });
        }
        "justify-content" => {
            declarations.justify = Some(match value {
                "center" => Justify::Center,
                "flex-end" | "end" => Justify::End,
                "space-between" => Justify::Between,
                "space-around" => Justify::Around,
                "space-evenly" => Justify::Evenly,
                _ => Justify::Start,
            });
        }
        "gap" => {
            let parts: Vec<&str> = value.split_whitespace().collect();
            declarations.gap = Some(length(parts[0])?);
            if let Some(column) = parts.get(1) {
                declarations.col_gap = Some(length(column)?);
            }
        }
        "overflow" | "overflow-x" | "overflow-y" => {
            declarations.clip = Some(value == "hidden" || value == "clip");
        }
        "position" => {
            declarations.position = Some(match value {
                "absolute" | "fixed" => Position::Absolute,
                _ => Position::Relative,
            });
        }
        "top" => declarations.top = Some(length(value)?),
        "right" => declarations.right = Some(length(value)?),
        "bottom" => declarations.bottom = Some(length(value)?),
        "left" => declarations.left = Some(length(value)?),
        "grid-template-columns" => {
            declarations.grid_columns = Some(parse_grid_tracks(value)?);
        }
        "padding" => declarations.padding = Some(parse_insets(value)?),
        "padding-top" => {
            declarations.padding.get_or_insert(EdgeInsets::ZERO).top = length(value)?;
        }
        "padding-right" => {
            declarations.padding.get_or_insert(EdgeInsets::ZERO).right = length(value)?;
        }
        "padding-bottom" => {
            declarations.padding.get_or_insert(EdgeInsets::ZERO).bottom = length(value)?;
        }
        "padding-left" => {
            declarations.padding.get_or_insert(EdgeInsets::ZERO).left = length(value)?;
        }
        "margin" => declarations.margin = Some(parse_insets(value)?),
        "margin-top" => {
            if value == "auto" {
                declarations.margin_top_auto = true
            } else {
                declarations.margin_top = Some(length(value)?)
            }
        }
        "margin-right" => {
            if value == "auto" {
                declarations.margin_right_auto = true
            } else {
                declarations.margin_right = Some(length(value)?)
            }
        }
        "margin-bottom" => {
            if value == "auto" {
                declarations.margin_bottom_auto = true
            } else {
                declarations.margin_bottom = Some(length(value)?)
            }
        }
        "margin-left" => {
            if value == "auto" {
                declarations.margin_left_auto = true
            } else {
                declarations.margin_left = Some(length(value)?)
            }
        }
        "width" => declarations.width = Some(dimension(value)?),
        "height" => declarations.height = Some(dimension(value)?),
        "min-width" => declarations.min_width = Some(dimension(value)?),
        "min-height" => declarations.min_height = Some(dimension(value)?),
        "max-width" => declarations.max_width = Some(dimension(value)?),
        "max-height" => declarations.max_height = Some(dimension(value)?),
        "background" | "background-color" => {
            if let Some(gradient) = linear_gradient(value) {
                declarations.background = Some(gradient);
            } else {
                declarations.background = Some(Paint::Solid(color(value)?));
            }
        }
        "color" => declarations.color = Some(color(value)?),
        "border-radius" => declarations.radius = Some(parse_radius(value)?),
        "border" => declarations.border = Some(border(value)?),
        "border-width" => {
            declarations
                .border
                .get_or_insert(Border::new(0.0, Color::TRANSPARENT))
                .width = length(value)?;
        }
        "border-color" => {
            declarations
                .border
                .get_or_insert(Border::new(0.0, Color::TRANSPARENT))
                .color = color(value)?;
        }
        "opacity" => declarations.opacity = Some(value.parse().map_err(|_| "bad opacity")?),
        "font-size" => declarations.font_size = Some(length(value)?),
        "line-height" => {
            declarations.line_height = Some(if value.ends_with("px") {
                length(value)?
            } else {
                value.parse::<f32>().map_err(|_| "bad line-height")? * 13.0
            });
        }
        "letter-spacing" => declarations.letter_spacing = Some(length(value)?),
        "white-space" => declarations.nowrap = Some(value == "nowrap"),
        "font-weight" => {
            declarations.font_weight = Some(Weight::from_number(
                value.parse().map_err(|_| "bad font-weight")?,
            ));
        }
        "text-align" => {
            declarations.text_align = Some(match value {
                "center" => TextAlign::Center,
                "right" => TextAlign::Right,
                _ => TextAlign::Left,
            });
        }
        "text-transform" => {
            declarations.text_transform = Some(match value {
                "uppercase" => TextTransform::Uppercase,
                "lowercase" => TextTransform::Lowercase,
                "capitalize" => TextTransform::Capitalize,
                _ => return Ok(()),
            });
        }
        "box-shadow" => {
            let mut shadows = Vec::new();
            for part in split_top_level(value, ',') {
                shadows.push(parse_shadow(part.trim())?);
            }
            declarations.shadows = Some(shadows);
        }
        _ => {}
    }
    Ok(())
}

fn eval_calc(expression: &str) -> Result<f32, String> {
    // Tiny calculator for px/number terms used by Proto (no %/vw here).
    let expression = expression.replace(' ', "");
    let mut sum = 0.0f32;
    let mut sign = 1.0f32;
    let mut term = String::new();
    for ch in expression.chars().chain(std::iter::once('+')) {
        match ch {
            '+' | '-' => {
                if !term.is_empty() {
                    sum += sign * eval_term(&term)?;
                    term.clear();
                }
                sign = if ch == '-' { -1.0 } else { 1.0 };
            }
            ch => term.push(ch),
        }
    }
    Ok(sum)
}

fn eval_term(term: &str) -> Result<f32, String> {
    let mut value = 1.0f32;
    for factor in term.split('*') {
        let factor = factor.trim();
        let number = factor.trim_end_matches("px");
        let parsed: f32 = number.parse().map_err(|_| format!("bad calc: {term}"))?;
        value *= parsed;
    }
    Ok(value)
}

fn length(value: &str) -> Result<f32, String> {
    let value = value.trim();
    if let Some(inner) = value
        .strip_prefix("calc(")
        .and_then(|value| value.strip_suffix(')'))
    {
        return eval_calc(inner);
    }
    if let Some(inner) = value
        .strip_prefix("clamp(")
        .and_then(|value| value.strip_suffix(')'))
    {
        let parts: Vec<&str> = inner.split(',').collect();
        let middle = parts.get(1).unwrap_or(&inner).trim();
        return length(middle).or_else(|_| length(parts.first().copied().unwrap_or(inner)));
    }
    if let Some(inner) = value
        .strip_prefix("min(")
        .and_then(|value| value.strip_suffix(')'))
    {
        return length(inner.split(',').next().unwrap_or(inner).trim());
    }
    if let Some(inner) = value
        .strip_prefix("max(")
        .and_then(|value| value.strip_suffix(')'))
    {
        return inner
            .split(',')
            .filter_map(|part| length(part.trim()).ok())
            .fold(None, |best: Option<f32>, value| {
                Some(best.map_or(value, |best| best.max(value)))
            })
            .ok_or_else(|| format!("bad max(): {value}"));
    }
    let value = value.strip_suffix("px").unwrap_or(value);
    value.parse().map_err(|_| format!("bad length: {value}"))
}

fn dimension(value: &str) -> Result<Dimension, String> {
    let value = value.trim();
    if let Some(inner) = value
        .strip_prefix("min(")
        .and_then(|value| value.strip_suffix(')'))
    {
        let first = inner.split(',').next().unwrap_or(inner).trim();
        return dimension(first);
    }
    if let Some(inner) = value
        .strip_prefix("clamp(")
        .and_then(|value| value.strip_suffix(')'))
    {
        let parts: Vec<&str> = inner.split(',').collect();
        let middle = parts.get(1).unwrap_or(&inner).trim();
        return dimension(middle).or_else(|_| dimension(parts.first().copied().unwrap_or(inner)));
    }
    if value == "auto" {
        return Ok(Dimension::Auto);
    }
    if let Some(percent) = value.strip_suffix('%') {
        return percent
            .parse()
            .map(Dimension::Percent)
            .map_err(|_| format!("bad percent: {value}"));
    }
    if value.ends_with("vw") || value.ends_with("vh") {
        let number: f32 = value
            .trim_end_matches(['v', 'w', 'h'])
            .trim()
            .parse()
            .map_err(|_| format!("bad viewport unit: {value}"))?;
        return Ok(Dimension::Percent((number / 100.0).clamp(0.0, 1.0)));
    }
    Ok(Dimension::Px(length(value)?))
}

fn color(value: &str) -> Result<Color, String> {
    let value = value.trim().to_ascii_lowercase();
    match value.as_str() {
        "transparent" => return Ok(Color::TRANSPARENT),
        "white" => return Ok(Color::WHITE),
        "black" => return Ok(Color::BLACK),
        "red" => return Ok(Color::rgb(255, 0, 0)),
        "green" => return Ok(Color::rgb(0, 128, 0)),
        "blue" => return Ok(Color::rgb(0, 0, 255)),
        _ => {}
    }
    if let Some(hex) = value.strip_prefix('#') {
        return match hex.len() {
            3 => {
                let r = u8::from_str_radix(&hex[0..1].repeat(2), 16).map_err(|_| "bad color")?;
                let g = u8::from_str_radix(&hex[1..2].repeat(2), 16).map_err(|_| "bad color")?;
                let b = u8::from_str_radix(&hex[2..3].repeat(2), 16).map_err(|_| "bad color")?;
                Ok(Color::rgb(r, g, b))
            }
            6 => {
                let r = u8::from_str_radix(&hex[0..2], 16).map_err(|_| "bad color")?;
                let g = u8::from_str_radix(&hex[2..4], 16).map_err(|_| "bad color")?;
                let b = u8::from_str_radix(&hex[4..6], 16).map_err(|_| "bad color")?;
                Ok(Color::rgb(r, g, b))
            }
            8 => {
                let r = u8::from_str_radix(&hex[0..2], 16).map_err(|_| "bad color")?;
                let g = u8::from_str_radix(&hex[2..4], 16).map_err(|_| "bad color")?;
                let b = u8::from_str_radix(&hex[4..6], 16).map_err(|_| "bad color")?;
                let a = u8::from_str_radix(&hex[6..8], 16).map_err(|_| "bad color")?;
                Ok(Color::rgba(r, g, b, a))
            }
            _ => Err(format!("bad color: #{hex}")),
        };
    }
    if let Some(inner) = value
        .strip_prefix("rgb(")
        .and_then(|value| value.strip_suffix(')'))
    {
        let parts: Vec<&str> = inner.split(',').map(str::trim).collect();
        if parts.len() == 3 {
            let parse = |part: &str| part.parse::<u8>().map_err(|_| "bad rgb");
            return Ok(Color::rgb(
                parse(parts[0])?,
                parse(parts[1])?,
                parse(parts[2])?,
            ));
        }
    }
    if let Some(inner) = value
        .strip_prefix("rgba(")
        .and_then(|value| value.strip_suffix(')'))
    {
        let parts: Vec<&str> = inner.split(',').map(str::trim).collect();
        if parts.len() == 4 {
            let parse = |part: &str| part.parse::<u8>().map_err(|_| "bad rgba");
            let alpha = parts[3].parse::<f32>().map_err(|_| "bad alpha")?;
            return Ok(Color::rgba(
                parse(parts[0])?,
                parse(parts[1])?,
                parse(parts[2])?,
                (alpha.clamp(0.0, 1.0) * 255.0).round() as u8,
            ));
        }
    }
    Err(format!("unsupported color: {value}"))
}

fn border(value: &str) -> Result<Border, String> {
    let mut width = 0.0;
    let mut border_color = Color::BLACK;
    for part in value.split_whitespace() {
        if part == "solid" || part == "none" {
            continue;
        }
        if let Ok(value) = length(part) {
            width = value;
        } else if let Ok(value) = color(part) {
            border_color = value;
        }
    }
    Ok(Border::new(width, border_color))
}

fn linear_gradient(value: &str) -> Option<Paint> {
    let inner = value.strip_prefix("linear-gradient(")?.strip_suffix(')')?;
    let mut parts = inner.split(',');
    let first = parts.next()?.trim();
    let (start, end) = if first.ends_with("deg") {
        let angle: f32 = first.trim_end_matches("deg").parse().ok()?;
        if (135.0..225.0).contains(&angle) {
            (
                gost_core::Point::new(0.0, 0.0),
                gost_core::Point::new(0.0, 1.0),
            )
        } else {
            (
                gost_core::Point::new(0.0, 0.0),
                gost_core::Point::new(1.0, 0.0),
            )
        }
    } else {
        (
            gost_core::Point::new(0.0, 0.0),
            gost_core::Point::new(0.0, 1.0),
        )
    };
    let mut stops = Vec::new();
    let colors: Vec<&str> = if first.ends_with("deg") {
        parts.collect()
    } else {
        std::iter::once(first).chain(parts).collect()
    };
    for (index, item) in colors.iter().enumerate() {
        let part = item.trim();
        let raw = part.split_whitespace().next().unwrap_or(part);
        let Ok(stop_color) = color(raw) else {
            continue;
        };
        let offset = if colors.len() <= 1 {
            0.0
        } else {
            index as f32 / (colors.len() - 1) as f32
        };
        stops.push(gost_core::GradientStop::new(offset, stop_color));
    }
    if stops.len() < 2 {
        return None;
    }
    Some(Paint::linear(start, end, stops))
}

fn parse_grid_tracks(value: &str) -> Result<Vec<GridTrack>, String> {
    let mut tracks = Vec::new();
    let mut tokens = value.split_whitespace().peekable();
    while let Some(token) = tokens.next() {
        if let Some(rest) = token.strip_prefix("repeat(") {
            let mut body = rest.to_string();
            while !body.ends_with(')') {
                let Some(next) = tokens.next() else {
                    break;
                };
                body.push_str(next);
            }
            let body = body.trim_end_matches(')');
            let (count, track) = body.split_once(',').ok_or("bad repeat()")?;
            let count: usize = count.trim().parse().map_err(|_| "bad repeat count")?;
            let track = parse_track(track.trim())?;
            for _ in 0..count.min(64) {
                tracks.push(track);
            }
        } else {
            let mut token = token.to_string();
            while token.starts_with("minmax(") && !token.ends_with(')') {
                let Some(next) = tokens.next() else {
                    break;
                };
                token.push_str(next);
            }
            tracks.push(parse_track(&token)?);
        }
    }
    Ok(tracks)
}

fn parse_track(value: &str) -> Result<GridTrack, String> {
    if let Some(inner) = value
        .strip_prefix("minmax(")
        .and_then(|value| value.strip_suffix(')'))
    {
        let parts = split_top_level(inner, ',');
        let min = parts.first().copied().unwrap_or("0").trim();
        let max = parts.get(1).copied().unwrap_or(min).trim();
        if max == "auto" {
            return parse_track(min);
        }
        return parse_track(max);
    }
    if value == "auto" {
        return Ok(GridTrack::Fr(1.0));
    }
    if let Some(fr) = value.strip_suffix("fr") {
        return Ok(GridTrack::Fr(
            fr.trim().parse::<f32>().map_err(|_| "bad fr track")?,
        ));
    }
    Ok(GridTrack::Px(length(value)?))
}

fn split_top_level(value: &str, separator: char) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut depth = 0usize;
    let mut start = 0usize;
    for (index, ch) in value.char_indices() {
        match ch {
            '(' => depth += 1,
            ')' => depth = depth.saturating_sub(1),
            ch if ch == separator && depth == 0 => {
                parts.push(&value[start..index]);
                start = index + ch.len_utf8();
            }
            _ => {}
        }
    }
    parts.push(&value[start..]);
    parts
}

fn parse_insets(value: &str) -> Result<EdgeInsets, String> {
    let values: Vec<f32> = value
        .split_whitespace()
        .map(length)
        .collect::<Result<_, _>>()?;
    Ok(match values.as_slice() {
        [all] => EdgeInsets::all(*all),
        [vertical, horizontal] => EdgeInsets {
            top: *vertical,
            right: *horizontal,
            bottom: *vertical,
            left: *horizontal,
        },
        [top, horizontal, bottom] => EdgeInsets {
            top: *top,
            right: *horizontal,
            bottom: *bottom,
            left: *horizontal,
        },
        [top, right, bottom, left, ..] => EdgeInsets {
            top: *top,
            right: *right,
            bottom: *bottom,
            left: *left,
        },
        _ => EdgeInsets::ZERO,
    })
}

fn parse_radius(value: &str) -> Result<Corners, String> {
    let tokens: Vec<&str> = value.split_whitespace().collect();
    if tokens.is_empty() {
        return Err("empty border-radius".to_string());
    }
    let radius = |token: &str| -> Result<f32, String> {
        if token.ends_with('%') {
            let percent: f32 = token
                .trim_end_matches('%')
                .parse()
                .map_err(|_| "bad radius percent")?;
            return Ok((percent / 100.0 * 200.0).min(999.0));
        }
        length(token)
    };
    let values: Vec<f32> = tokens
        .iter()
        .map(|token| radius(token))
        .collect::<Result<_, _>>()?;
    Ok(match values.as_slice() {
        [all] => Corners::all(*all),
        [vertical, horizontal] => Corners {
            top_left: *vertical,
            top_right: *horizontal,
            bottom_right: *vertical,
            bottom_left: *horizontal,
        },
        [top, horizontal, bottom] => Corners {
            top_left: *top,
            top_right: *horizontal,
            bottom_right: *bottom,
            bottom_left: *horizontal,
        },
        [tl, tr, br, bl, ..] => Corners {
            top_left: *tl,
            top_right: *tr,
            bottom_right: *br,
            bottom_left: *bl,
        },
        _ => Corners::all(values[0]),
    })
}

fn parse_shadow(value: &str) -> Result<Shadow, String> {
    let parts: Vec<&str> = value.split_whitespace().collect();
    if parts.len() < 4 {
        return Err("box-shadow needs x y blur color".to_string());
    }
    let color_index = parts
        .iter()
        .position(|part| part.starts_with('#') || part.starts_with("rgb"))
        .ok_or("box-shadow needs color")?;
    let x = length(parts[0])?;
    let y = length(parts[1])?;
    let blur = length(parts[2])?;
    let mut shadow = Shadow::new(x, y, blur, color(parts[color_index])?);
    if color_index > 3 {
        shadow.spread = length(parts[3])?;
    }
    Ok(shadow)
}

#[cfg(test)]
mod tests {
    use super::*;
    use gost_core::Element;

    #[test]
    fn parses_and_applies_tag_rule() {
        let sheet =
            parse("card { background: #112233; border-radius: 12px; padding: 8px; }").unwrap();
        let mut element = Element::new("card");
        apply(&mut element, &sheet);
        assert_eq!(
            element.style.background,
            Some(Paint::Solid(Color::hex(0x112233)))
        );
        assert_eq!(element.style.radius, Corners::all(12.0));
        assert_eq!(element.style.padding, EdgeInsets::all(8.0));
    }

    #[test]
    fn specificity_and_order() {
        let sheet =
            parse("card { color: #ffffff; } .accent { color: #ff0000; } .accent { opacity: 0.5; }")
                .unwrap();
        let mut element = Element::new("card").class("accent");
        apply(&mut element, &sheet);
        assert_eq!(element.style.color, Some(Color::rgb(255, 0, 0)));
        assert_eq!(element.style.opacity, 0.5);
    }

    #[test]
    fn skips_unknown_properties() {
        let sheet = parse("card { backdrop-filter: blur(2px); gap: 4px; }").unwrap();
        let mut element = Element::new("card");
        apply(&mut element, &sheet);
        assert_eq!(element.style.gap, 4.0);
    }
}

#[cfg(test)]
mod variable_tests {
    use super::*;
    use gost_core::Element;

    #[test]
    fn root_variables_and_fallback() {
        let sheet = parse(
            ":root { --accent: #7e24fd; --space: 12px; } .card { background: var(--accent); padding: var(--space); gap: var(--missing, 4px); }",
        )
        .unwrap();
        let mut card = Element::new("div").class("card");
        apply(&mut card, &sheet);
        assert_eq!(
            card.style.background,
            Some(Paint::Solid(Color::hex(0x7e24fd)))
        );
        assert_eq!(card.style.padding, EdgeInsets::all(12.0));
        assert_eq!(card.style.gap, 4.0);
    }

    #[test]
    fn descendant_and_multiple_classes() {
        let sheet = parse(".card .title { color: #ff0000; } .card.active .title { opacity: 0.4; }")
            .unwrap();
        let mut card = Element::new("div").class("card").class("active");
        let mut title = Element::new("span").class("title");
        title.children.push(Element::new("b"));
        card.children.push(title);
        apply(&mut card, &sheet);
        let title = &card.children[0];
        assert_eq!(title.style.color, Some(Color::rgb(255, 0, 0)));
        assert_eq!(title.style.opacity, 0.4);
    }

    #[test]
    fn inline_declarations_apply_to_one_element() {
        let mut element = Element::new("div");
        apply_inline(&mut element, "padding: 7px; background: #010203;").unwrap();
        assert_eq!(element.style.padding, EdgeInsets::all(7.0));
        assert_eq!(
            element.style.background,
            Some(Paint::Solid(Color::hex(0x010203)))
        );
    }

    #[test]
    fn lenient_skips_unsupported_declarations() {
        let sheet = parse_lenient(".card { background: url(foo.png); gap: 6px; }").unwrap();
        let mut element = Element::new("div").class("card");
        apply(&mut element, &sheet);
        assert_eq!(element.style.gap, 6.0);
        assert_eq!(element.style.background, None);
    }

    #[test]
    fn lenient_parser_skips_pseudo_but_keeps_rules() {
        let sheet = parse_lenient(
            ".card:hover { opacity: 0.1; } .card { gap: 9px; } .a > .b { gap: 3px; }",
        )
        .unwrap();
        let mut card = Element::new("div").class("card");
        apply(&mut card, &sheet);
        assert_eq!(card.style.gap, 9.0);
        assert_ne!(card.style.opacity, 0.1);
    }

    #[test]
    fn container_does_not_override_desktop_grid() {
        let css = ".wg-cols { display: grid; grid-template-columns: minmax(0,1.7fr) minmax(0,1fr) minmax(70px,.6fr) 104px; } @container (max-width:400px) { .wg-cols { grid-template-columns: minmax(0,1fr) 92px; } }";
        let sheet = parse(css).unwrap();
        let mut cols = Element::new("div").class("wg-cols");
        apply_with_width(&mut cols, &sheet, 1440.0);
        assert_eq!(cols.style.grid_columns.len(), 4);
    }

    #[test]
    fn container_rules_do_not_leak() {
        let css = ".wg-cols { grid-template-columns: 1fr 2fr 3fr 4fr; } @container (max-width:400px) { .wg-cols span:nth-child(3){display:none} .wg-cols { grid-template-columns: 1fr 92px; } }";
        let sheet = parse(css).unwrap();
        let mut cols = Element::new("div").class("wg-cols");
        apply_with_width(&mut cols, &sheet, 1440.0);
        assert_eq!(cols.style.grid_columns.len(), 4);
    }

    #[test]
    fn unknown_at_rules_are_skipped() {
        let sheet =
            parse(".card { gap: 4px; } @container (max-width: 400px) { .card { gap: 99px; } }")
                .unwrap();
        let mut card = Element::new("div").class("card");
        apply_with_width(&mut card, &sheet, 1440.0);
        assert_eq!(card.style.gap, 4.0);
    }

    #[test]
    fn aspect_ratio_fraction() {
        let sheet = parse(".avatar { aspect-ratio: 16 / 9; }").unwrap();
        let mut avatar = Element::new("div").class("avatar");
        apply(&mut avatar, &sheet);
        assert!((avatar.style.aspect_ratio.unwrap() - 16.0 / 9.0).abs() < 0.001);
    }

    #[test]
    fn auto_margin_flags() {
        let sheet = parse(".pill { margin-left: auto; }").unwrap();
        let mut pill = Element::new("span").class("pill");
        apply(&mut pill, &sheet);
        assert!(pill.style.margin_left_auto);
    }

    #[test]
    fn multi_value_padding_margin_and_clip() {
        let sheet = parse(
            ".card { padding: 10px 20px; margin-top: 4px; overflow: hidden; gap: 8px 12px; }",
        )
        .unwrap();
        let mut card = Element::new("div").class("card");
        apply(&mut card, &sheet);
        assert_eq!(
            card.style.padding,
            EdgeInsets {
                top: 10.0,
                right: 20.0,
                bottom: 10.0,
                left: 20.0
            }
        );
        assert_eq!(card.style.margin.top, 4.0);
        assert!(card.style.clip);
        assert_eq!(card.style.gap, 12.0);
    }

    #[test]
    fn calc_px_expression() {
        let sheet =
            parse(".card { margin-bottom: calc(-1 * 24px); padding-left: calc(4px + 3 * 2px); }")
                .unwrap();
        let mut card = Element::new("div").class("card");
        apply(&mut card, &sheet);
        assert_eq!(card.style.margin.bottom, -24.0);
        assert_eq!(card.style.padding.left, 10.0);
    }

    #[test]
    fn text_transform_uppercase() {
        let sheet = parse(".label { text-transform: uppercase; }").unwrap();
        let mut label = Element::new("span").class("label").label("Side label");
        apply(&mut label, &sheet);
        assert_eq!(label.text.unwrap().text, "SIDE LABEL");
    }

    #[test]
    fn text_spacing_and_nowrap() {
        let sheet =
            parse(".label { letter-spacing: 1.5px; line-height: 20px; white-space: nowrap; }")
                .unwrap();
        let mut label = Element::new("span").class("label").label("Label");
        apply(&mut label, &sheet);
        assert_eq!(label.style.font.letter_spacing, 1.5);
        assert_eq!(label.style.font.line_height, Some(20.0));
        assert!(label.style.font.nowrap);
        assert_eq!(label.text.unwrap().style.letter_spacing, 1.5);
    }

    #[test]
    fn border_radius_percent_and_corners() {
        let sheet =
            parse(".avatar { border-radius: 50%; } .card { border-radius: 12px 12px 0 0; }")
                .unwrap();
        let mut avatar = Element::new("div").class("avatar");
        apply(&mut avatar, &sheet);
        assert_eq!(avatar.style.radius, Corners::all(100.0));
        let mut card = Element::new("div").class("card");
        apply(&mut card, &sheet);
        assert_eq!(card.style.radius.top_left, 12.0);
        assert_eq!(card.style.radius.bottom_right, 0.0);
    }

    #[test]
    fn multiple_box_shadows() {
        let sheet =
            parse(".card { box-shadow: 0 4px 12px rgba(0,0,0,.4), 0 0 0 1px #fff; }").unwrap();
        let mut card = Element::new("div").class("card");
        apply(&mut card, &sheet);
        assert_eq!(card.style.shadows.len(), 2);
    }

    #[test]
    fn absolute_position_and_inset() {
        let sheet = parse(".badge { position: absolute; top: 8px; right: 12px; }").unwrap();
        let mut badge = Element::new("div").class("badge");
        apply(&mut badge, &sheet);
        assert_eq!(badge.style.position, Position::Absolute);
        assert_eq!(
            badge.style.inset.top,
            gost_core::LengthPercentageAuto::px(8.0)
        );
        assert_eq!(
            badge.style.inset.right,
            gost_core::LengthPercentageAuto::px(12.0)
        );
    }

    #[test]
    fn linear_gradient_becomes_paint() {
        let sheet =
            parse(".cta { background: linear-gradient(180deg, #12866d 0%, #7e24fd 100%); }")
                .unwrap();
        let mut cta = Element::new("button").class("cta");
        apply(&mut cta, &sheet);
        assert!(matches!(cta.style.background, Some(Paint::Gradient(_))));
    }

    #[test]
    fn css_flex_defaults_to_row() {
        let sheet =
            parse(".window { display: flex; } .page { display: flex; flex-direction: column; }")
                .unwrap();
        let mut window = Element::new("div").class("window").column();
        apply(&mut window, &sheet);
        assert_eq!(window.style.direction, FlexDirection::Row);
        let mut page = Element::new("div").class("page").column();
        apply(&mut page, &sheet);
        assert_eq!(page.style.direction, FlexDirection::Column);
    }

    #[test]
    fn important_flag_is_stripped() {
        let sheet = parse(".hidden { display: none !important; }").unwrap();
        let mut element = Element::new("div").class("hidden");
        apply(&mut element, &sheet);
        assert_eq!(element.style.display, gost_core::Display::None);
    }

    #[test]
    fn clamp_and_max_math() {
        let sheet = parse(".title { font-size: clamp(12px, 14px, 16px); width: clamp(300px, 400px, 500px); } .wide { font-size: max(10px, 18px, 14px); }").unwrap();
        let mut title = Element::new("div").class("title");
        apply(&mut title, &sheet);
        assert_eq!(title.style.font.size, 14.0);
        assert_eq!(title.style.width, Dimension::px(400.0));
        let mut wide = Element::new("div").class("wide");
        apply(&mut wide, &sheet);
        assert_eq!(wide.style.font.size, 18.0);
    }

    #[test]
    fn min_dimension_uses_first_px_argument() {
        let sheet =
            parse(".window { width: min(1280px, 100vw); height: min(900px, 100vh); }").unwrap();
        let mut window = Element::new("div").class("window");
        apply(&mut window, &sheet);
        assert_eq!(window.style.width, Dimension::px(1280.0));
        assert_eq!(window.style.height, Dimension::px(900.0));
    }

    #[test]
    fn flex_shorthand_sets_grow() {
        let sheet = parse(".main { flex: 1; } .fixed { flex: 0 0 auto; }").unwrap();
        let mut main = Element::new("div").class("main");
        apply(&mut main, &sheet);
        assert_eq!(main.style.flex_grow, 1.0);
        assert_eq!(main.style.flex_basis, Dimension::Px(0.0));
        let mut fixed = Element::new("div").class("fixed");
        apply(&mut fixed, &sheet);
        assert_eq!(fixed.style.flex_grow, 0.0);
        assert_eq!(fixed.style.flex_shrink, 0.0);
    }

    #[test]
    fn light_theme_variables() {
        let css = ":root { --bg: #252330; } :root[data-theme=\"light\"] { --bg: #edecea; } .card { background: var(--bg); }";
        let mut dark = Element::new("div").class("card");
        apply(&mut dark, &parse(css).unwrap());
        assert_eq!(
            dark.style.background,
            Some(Paint::Solid(Color::hex(0x252330)))
        );
        let mut light = Element::new("div").class("card");
        apply(&mut light, &parse_light(css).unwrap());
        assert_eq!(
            light.style.background,
            Some(Paint::Solid(Color::hex(0xedecea)))
        );
    }

    #[test]
    fn nested_variable_reference() {
        let sheet =
            parse(":root { --a: #112233; --b: var(--a); } .x { color: var(--b); }").unwrap();
        let mut element = Element::new("div").class("x");
        apply(&mut element, &sheet);
        assert_eq!(element.style.color, Some(Color::hex(0x112233)));
    }
}

#[cfg(test)]
mod media_tests {
    use super::*;
    use gost_core::Element;

    #[test]
    fn media_min_width_applies_above_breakpoint() {
        let sheet = parse(".card { gap: 2px; } @media (min-width: 700px) { .card { gap: 14px; } }")
            .unwrap();
        let mut wide = Element::new("div").class("card");
        apply_with_width(&mut wide, &sheet, 900.0);
        assert_eq!(wide.style.gap, 14.0);
        let mut narrow = Element::new("div").class("card");
        apply_with_width(&mut narrow, &sheet, 393.0);
        assert_eq!(narrow.style.gap, 2.0);
    }

    #[test]
    fn grid_minmax_tracks() {
        let sheet = parse(
            ".table { display: grid; grid-template-columns: minmax(0, 1.7fr) minmax(70px, auto); }",
        )
        .unwrap();
        let mut table = Element::new("div").class("table");
        apply(&mut table, &sheet);
        assert_eq!(table.style.grid_columns.len(), 2);
        assert_eq!(table.style.grid_columns[0], GridTrack::Fr(1.7));
        assert_eq!(table.style.grid_columns[1], GridTrack::Px(70.0));
    }

    #[test]
    fn grid_template_columns_fr_and_repeat() {
        let sheet = parse(".grid { display: grid; grid-template-columns: 1fr 2fr; } .repeat { grid-template-columns: repeat(3, 1fr); }").unwrap();
        let mut grid = Element::new("div").class("grid");
        apply(&mut grid, &sheet);
        assert_eq!(
            grid.style.grid_columns,
            vec![GridTrack::Fr(1.0), GridTrack::Fr(2.0)]
        );
        let mut repeat = Element::new("div").class("repeat");
        apply(&mut repeat, &sheet);
        assert_eq!(repeat.style.grid_columns.len(), 3);
    }

    #[test]
    fn pseudo_classes_first_last_nth_disabled() {
        let sheet = parse(
            ".row div { color: #ffffff; } .row :first-child { color: #ff0000; } .row :last-child { color: #00ff00; } .row :nth-child(2) { opacity: 0.5; } .row :disabled { opacity: 0.2; }",
        )
        .unwrap();
        let mut row = Element::new("div").class("row");
        let mut second = Element::new("div");
        let third = Element::new("div").disabled(true);
        second.children.push(Element::new("span"));
        row.children = vec![Element::new("div"), second, third];
        apply(&mut row, &sheet);
        assert_eq!(row.children[0].style.color, Some(Color::rgb(255, 0, 0)));
        assert_eq!(row.children[1].style.opacity, 0.5);
        assert_eq!(row.children[2].style.opacity, 0.2);
    }

    #[test]
    fn media_query_applies_below_breakpoint() {
        let sheet = parse(".card { gap: 4px; } @media (max-width: 640px) { .card { gap: 12px; } }")
            .unwrap();
        let mut wide = Element::new("div").class("card");
        apply_with_width(&mut wide, &sheet, 900.0);
        assert_eq!(wide.style.gap, 4.0);
        let mut narrow = Element::new("div").class("card");
        apply_with_width(&mut narrow, &sheet, 393.0);
        assert_eq!(narrow.style.gap, 12.0);
    }
}
