# GOST UI

Текущая версия: **2.0.0-alpha.18** (см. [VERSION](VERSION), [CHANGELOG](CHANGELOG.md), [VERSIONING](docs/VERSIONING.md)).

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
scripts/ci/verify-local.sh   # статика, тесты, кросс-компиляции, размеры
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test --workspace
```

CI дополнительно открывает реальные окна (X11, Wayland, macOS, Windows) и
собирает под Android/iOS. Что именно доказывает каждый job и чего он не
доказывает: [docs/CI.md](docs/CI.md).

Документация: [docs/README.md](docs/README.md).

Приватные приложения в этот репозиторий не входят.
