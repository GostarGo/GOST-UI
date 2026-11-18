use gost_core::{Size, Theme};
use gost_html::render_html_at;
use gost_runtime::UiRuntime;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let html = r#"
        <main class="app">
          <h1 class="title">GOST UI</h1>
          <p class="sub">HTML + CSS → Element</p>
          <button class="cta">Connect</button>
          <div class="cards"><div class="card">One</div><div class="card">Two</div></div>
        </main>
    "#;
    let css = r#"
        :root { --accent: #c5a1ff; --bg: #252330; }
        .app {
          width: 320px;
          padding: 20px;
          gap: 10px;
          background: var(--bg);
          border-radius: 18px;
        }
        .app .title { color: var(--accent); font-size: 28px; }
        .app .sub { color: #c3c0ce; }
        .cta { background: #12866d; color: #ffffff; padding: 10px; border-radius: 10px; }
        .cards { display: grid; grid-template-columns: repeat(2, 1fr); gap: 8px; }
        .card { background: #3b3a4a; color: #f5f9f8; padding: 8px; border-radius: 8px; }
    "#;
    let sheet = gost_css::parse(css)?;
    let mut runtime = UiRuntime::new(Size::new(360.0, 260.0), Theme::dark());
    runtime.set_view(render_html_at(html, Some(&sheet), 360.0))?;
    runtime.snapshot("target/html-demo.png")?;
    println!("html demo: target/html-demo.png");
    Ok(())
}
