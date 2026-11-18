use gost_core::{Size, Theme};
use gost_html::{HtmlNode, parse, render_node_at};
use gost_runtime::UiRuntime;

fn text_nodes(node: &mut HtmlNode) -> Vec<&mut String> {
    let mut result = Vec::new();
    if node.tag == "#text" {
        result.push(&mut node.text);
    }
    for child in &mut node.children {
        result.extend(text_nodes(child));
    }
    result
}

fn set_active(node: &mut HtmlNode, target: &str, index: &mut usize) {
    let class = node.attrs.get("class").cloned().unwrap_or_default();
    if class.split_whitespace().any(|c| c == "nav-item") {
        let wanted = match target {
            "groups" => 1,
            "settings" => 2,
            _ => 0,
        };
        let mut classes: Vec<&str> = class
            .split_whitespace()
            .filter(|c| *c != "active")
            .collect();
        if *index == wanted {
            classes.push("active");
        }
        node.attrs.insert("class".to_string(), classes.join(" "));
        *index += 1;
    }
    for child in &mut node.children {
        set_active(child, target, index);
    }
}

fn set_text(node: &mut HtmlNode, class_name: &str, value: &str) {
    let class = node.attrs.get("class").cloned().unwrap_or_default();
    if class.split_whitespace().any(|c| c == class_name) {
        for text in text_nodes(node) {
            *text = value.to_string();
        }
    }
    for child in &mut node.children {
        set_text(child, class_name, value);
    }
}

fn set_hidden(node: &mut HtmlNode, target: &str) {
    let class = node.attrs.get("class").cloned().unwrap_or_default();
    if class.split_whitespace().any(|c| c == "page") {
        let mut classes: Vec<&str> = class
            .split_whitespace()
            .filter(|c| *c != "hidden")
            .collect();
        let matches = classes.iter().any(|c| c.contains(target));
        if !matches {
            classes.push("hidden");
        }
        node.attrs.insert("class".to_string(), classes.join(" "));
    }
    for child in &mut node.children {
        set_hidden(child, target);
    }
}

fn main() {
    let mut args = std::env::args().skip(1);
    let html = std::fs::read_to_string(args.next().expect("html")).unwrap();
    let css = std::fs::read_to_string(args.next().expect("css")).unwrap();
    let out = args.next().expect("out");
    let width: f32 = args
        .next()
        .unwrap_or_else(|| "1440".into())
        .parse()
        .unwrap();
    let height: f32 = args.next().unwrap_or_else(|| "900".into()).parse().unwrap();
    let screen = args.next().unwrap_or_else(|| "groups".into());
    let sheet = gost_css::parse_lenient(&css).unwrap();
    let mut document = parse(&html);
    set_hidden(&mut document, &screen);
    let mut index = 0usize;
    set_active(&mut document, &screen, &mut index);
    let title = match screen.as_str() {
        "groups" => "Группы",
        "settings" => "Настройки",
        _ => "Подключение",
    };
    set_text(&mut document, "tb-current", title);
    let mut runtime = UiRuntime::new(Size::new(width, height), Theme::dark());
    runtime
        .set_view(render_node_at(&document, Some(&sheet), width))
        .unwrap();
    runtime.snapshot(&out).unwrap();
    println!("proto screen {screen}: {out}");
}
