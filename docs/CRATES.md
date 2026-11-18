# Крейты и workspace

Кода пока нет; ниже — целевая структура (P0 создаёт первые 5 крейтов).

```text
Cargo.toml                 workspace, resolver = "3"
crates/
  gost-core/               дерево, стиль, layout (Taffy), события, a11y
  gost-text/               шейпинг, метрики, glyph atlas
  gost-render/             Scene, Painter/Renderer contract, damage
  gost-render-cpu/         tiny-skia + softbuffer
  gost-render-gpu/         wgpu surface, пайплайны, батчи
  gost-widgets/            Row/Column/Text/Button/… (typed API)
  gost-runtime/            State<T>, rebuild, focus, IME, damage
  gost-platform/           winit native, window/surface, input
  gost-platform-web/       Canvas 2D + DOM input
  gost-ui/                 фасад: prelude, run(), Theme
examples/
  hello/                   минимум: текст + кнопка
  perf/                    GPU/CPU benchmarks
docs/
```

## Зависимости

```text
gost-ui
 ├── gost-widgets ──► gost-core
 ├── gost-runtime ──► gost-core, gost-render, gost-text
 ├── gost-platform ──► gost-render-gpu? gost-render-cpu
 └── gost-render-gpu ──► wgpu (optional feature)
```

Правила:
- `gost-core` не знает о рендере и платформе;
- `gost-widgets` не знает о wgpu/softbuffer;
- `gost-ui` — единственный крейт, который видит всё;
- default-сборка не тянет wgpu.

## Feature-флаги

| Флаг | Что включает | Default |
|---|---|---|
| `gpu` | `gost-render-gpu`, wgpu 30 surface | off (включается приложением) |
| `gpu-metal` | wgpu metal backend | по цели |
| `gpu-vulkan` | wgpu vulkan backend | по цели |
| `gpu-gles` | wgpu gles backend | по цели |
| `gpu-dx12` | wgpu dx12 backend | по цели |
| `svg` | растеризация SVG в `gost-render` | off |
| `accesskit` | AccessKit adapter | off |
| `web` | `gost-platform-web` | по цели |

Приложение выбирает рендер в runtime:

```rust
let options = RuntimeOptions {
    renderer: RendererKind::Auto, // Gpu, если адаптер есть; иначе Cpu
    ..Default::default()
};
```

## Версии и MSRV

- Rust 1.100.0, edition 2024.
- Версия workspace: `2.0.0-alpha.N` на время rewrite.
- Публичные крейты следуют semver; alpha допускает ломающие изменения.

## CI (P0)

- `fmt --check`, `clippy -D warnings` на native и wasm;
- `test --workspace` (unit + layout JSON);
- snapshot-тесты: 3 размера × 2 темы;
- release build CPU/GPU для Linux;
- wasm check `gost-platform-web`.

## Лицензии зависимостей

MIT/Apache-2.0 only. `wgpu/naga`, `taffy`, `tiny-skia`, `swash`, `winit`
проходят. Шрифты — OFL/Apache, отдельными файлами.
