# P0 backlog: каркас 2.0 (детально)

Цель P0: экран «карточка + кнопка» **на GPU** без CSS, CPU-fallback,
snapshot + layout JSON, CI зелёный. Оценка: 3 недели.

## 1. Workspace

- [ ] `Cargo.toml`: resolver 3, Rust 1.100.0, workspace-зависимости;
- [ ] крейты: `gost-core`, `gost-text`, `gost-render`,
      `gost-render-cpu`, `gost-widgets`, `gost-runtime`,
      `gost-platform`, `gost-ui`;
- [ ] `rust-toolchain.toml`, `.gitignore`, CI;
- [ ] `#![forbid(unsafe_code)]` в публичных крейтах.

## 2. gost-core

- [ ] `NodeId`, арена узлов, parent/children, удаление;
- [ ] `Style`: `Display`, `FlexDirection`, `Align`, `Justify`, `gap`,
      `padding`, `margin`, `width/height`, `background`, `color`,
      `radius`, `border`, `shadow`, `opacity`, `font`;
- [ ] `Node`: rect, clip, focus/hover/active/disabled, scroll, text input;
- [ ] события: pointer, keyboard, focus, hover, click;
- [ ] Taffy: flex/grid, `layout(viewport, measurer)`;
- [ ] accessibility snapshot (роль/имя/состояние);
- [ ] тесты: стиль, layout, фокус, клик.

## 3. gost-text

- [ ] `FontRegistry` (семейство/вес), fallback;
- [ ] метрики, wrap, line-height, letter-spacing;
- [ ] glyph raster (ab_glyph на P0);
- [ ] trait `TextMeasurer` для Taffy;
- [ ] тесты: кириллица, перенос, nowrap.

## 4. gost-render

- [ ] `Scene`, `SceneBuilder`, примитивы `Rect/RoundedRect/TextRun`;
- [ ] `DamageRect`, объединение;
- [ ] `Renderer` trait;
- [ ] unit: батчи/scene без рендера.

## 5. gost-render-gpu (P0)

- [ ] wgpu Instance/Adapter/Device/Surface, backend-фичи по цели;
- [ ] pipeline rounded-rect + glyph atlas R8;
- [ ] surface resize/configure, present;
- [ ] clip rect (scissor), clear;
- [ ] headless texture render + readback **только в тесте**;
- [ ] fallback на CPU при ошибке init.

## 5b. gost-render-cpu

- [ ] tiny-skia pixmap, clear, rounded rect, text;
- [ ] clip (rect + rounded mask);
- [ ] PNG-вывод для snapshot;
- [ ] partial redraw;
- [ ] тесты: цвет пикселя, clip, damage.

## 6. gost-widgets

- [ ] `Widget` trait (`build(&self, ctx) -> Node`);
- [ ] `Row`, `Column`, `Stack`, `SizedBox`, `Spacer`, `Card`;
- [ ] `Text` (`size/weight/color/align/max_lines/ellipsis`);
- [ ] `Button` (`variant`, `size`, `disabled`, `on_click`);
- [ ] `Style`-пропсы без CSS;
- [ ] тесты: дерево/классы отсутствуют, layout.

## 7. gost-runtime

- [ ] `UiRuntime::new`, `build`, `layout`, `paint`;
- [ ] `State<T>` (P0 — заглушка, P3 — подписки);
- [ ] damage-агрегация;
- [ ] focus/IME-заглушки;
- [ ] snapshot PNG + layout JSON (`--snapshot`).

## 8. gost-platform

- [ ] winit 0.30, окно 480×720, DPI;
- [ ] wgpu surface (feature `gpu`), softbuffer fallback;
- [ ] resize, damage present;
- [ ] pointer/keyboard/scroll;
- [ ] idle `ControlFlow::Wait`;
- [ ] `run(app)`.

## 9. gost-ui

- [ ] prelude (widgets/theme/runtime/platform);
- [ ] `Theme::light/dark` (P0 — минимум токенов);
- [ ] `run`.

## 10. Демо и приёмка

- [ ] `examples/hello`: Card + Text + Button, клик меняет текст;
- [ ] hello работает на GPU, при отсутствии адаптера — CPU;
- [ ] snapshot 480×720 PNG + JSON;
- [ ] `cargo test` (unit+layout) зелёный;
- [ ] idle: 0 кадров за 1 с;
- [ ] бинарник: GPU ≤ 7 МБ, CPU-fallback ≤ 4 МБ; RSS 1× ≤ 35/25 МБ.

## 11. Definition of Done

- fmt/clippy `-D warnings` native + wasm-check;
- документация API (rustdoc) без warning;
- README P0 обновлён (как запустить);
- тег `2.0.0-alpha.1`.
