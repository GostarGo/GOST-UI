# GOST UI

Текущая версия: **2.0.0-alpha.2** (см. [VERSION](VERSION), [CHANGELOG](CHANGELOG.md), [VERSIONING](docs/VERSIONING.md)).

Лёгкий кроссплатформенный UI-framework на Rust: типизированные виджеты,
flex/grid layout через Taffy, программный CPU/GPU-рендеринг, CSS-subset,
HTML-интерпретатор, accessibility-семантика и runtime с damage-region.

## Крейты

- `gost-core` — Element/Style/Taffy layout;
- `gost-text` — шрифты/глифы;
- `gost-render`, `gost-render-cpu`, `gost-render-gpu` — Scene и рендеринг;
- `gost-runtime` — UiTree, события, focus, accessibility;
- `gost-platform` — winit/softbuffer/wgpu;
- `gost-widgets`, `gost-ui` — виджеты и prelude;
- `gost-css`, `gost-html` — opt-in CSS/HTML-слой.

## Проверки

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

Документация: [docs/README.md](docs/README.md).

Приватные приложения в этот репозиторий не входят.
