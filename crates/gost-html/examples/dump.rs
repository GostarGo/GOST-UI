use gost_html::parse;

fn walk(node: &gost_html::HtmlNode, depth: usize) {
    let class = node
        .attrs
        .get("class")
        .map(|c| format!(".{c}"))
        .unwrap_or_default();
    if depth < 9 && node.tag != "#text" {
        println!("{}{}{}", "  ".repeat(depth), node.tag, class);
    }
    for child in &node.children {
        walk(child, depth + 1);
    }
}

fn main() {
    let path = std::env::args().nth(1).expect("html path");
    let html = std::fs::read_to_string(path).expect("read");
    walk(&parse(&html), 0);
}
