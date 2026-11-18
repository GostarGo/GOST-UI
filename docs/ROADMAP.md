# Дорожная карта GOST UI 2.0

Оценки — для одного разработчика/агента, без учёта отпусков. Пересекаются:
GPU-примитивы начинаются уже в P0; P2 — доведение до production.

## P0 — каркас + GPU baseline (3 недели)

- [ ] workspace, крейты, CI;
- [ ] `gost-core`: Node, typed Style, Taffy layout, события;
- [ ] `gost-render-gpu`: wgpu surface, pipeline rounded-rect + glyph;
- [ ] `gost-render-cpu`: tiny-skia, RoundedRect/Text (snapshot + fallback);
- [ ] `gost-widgets`: Row, Column, Stack, Text, Button, Card;
- [ ] `gost-runtime`: build → layout → paint, damage;
- [ ] `gost-platform`: winit окно + wgpu surface;
- [ ] snapshot PNG + layout JSON;
- [ ] demo `hello` на GPU, fallback CPU.

**Приёмка:** экран «карточка с кнопкой» без CSS на GPU; тот же кадр на CPU;
snapshot 480×720; тест раскладки; idle 0 кадров.

## P1 — layout, контролы, GPU-примитивы (3–4 недели)

- [ ] flex/grid пропсы: gap, padding, align, justify, grow, wrap, columns;
- [ ] ScrollView + инерция;
- [ ] TextField, Toggle, Checkbox, RadioGroup, Segmented, Slider;
- [ ] List/ListRow, AppBar, BottomNav, Tabs, Dialog, Toast, Progress, Spinner;
- [ ] тема light/dark, токены;
- [ ] клавиатурный фокус и Tab-порядок;
- [ ] GPU: linear/radial gradients, image/object-fit, box-shadow,
      translate/scale.

**Приёмка:** интерактивный демо-экран на GPU (60 FPS); фокус с клавиатуры;
snapshot-тесты.

## P2 — GPU production (4–6 недель)

- [ ] батчи, glyph atlas, scissor, persistent target + damage;
- [ ] выбор backend по платформе (feature-флаги);
- [ ] CPU whole-frame fallback для неподдержанного;
- [ ] headless GPU тест + визуальный паритет;
- [ ] замеры RSS/бинарника.

**Приёмка:** GPU-кадр 480×720 ≤ 2 мс; паритет с CPU на golden-сценах;
бинарник ≤ 7 МБ; RSS 1× ≤ 35 МБ.

## P3 — состояние и формы (3 недели)

- [ ] `State<T>`, `bind`, подписки;
- [ ] rebuild только грязных поддеревьев;
- [ ] валидация форм, ошибки полей;
- [ ] DataGrid v1: виртуализация строк, выбор, сортировка;
- [ ] IME/ввод на десктопе.

**Приёмка:** форма «шапка + табличная часть» на 10 000 строк, кадр ≤ 8 мс.

## P4 — текст и доступность (4 недели)

- [ ] swash/harfrust: лигатуры, кернинг, bidi;
- [ ] CJK, арабский (без цветных emoji);
- [ ] AccessKit native, ARIA web;
- [ ] screen reader проверка ролей/фокуса.

**Приёмка:** смешанный текст RU/EN/AR; VoiceOver/NVDA/Orca читают роли.

## P5 — мобильные и POS (6–10 недель)

- [ ] Android: winit + wgpu (Vulkan/GLES), IME, back;
- [ ] iOS: Metal surface, safe-area;
- [ ] POS: Linux fbdev/DRM + CPU/GLES, evdev, сканер ШК;
- [ ] киоск-режим;
- [ ] замеры RSS на ARM.

**Приёмка:** сборка под 4 цели; демо-экран на телефоне; POS на ARM ≤ 30 МБ.

## После 2.0

- WebGPU/web-рендер;
- цветные emoji, SDF-текст;
- маски/conic/backdrop на GPU;
- WebGL2-бэкенд для старых браузеров;
- редактор/инспектор;
- анимации high-level (implicit animations).

## Майлстоуны

| Версия | Содержимое |
|---|---|
| 2.0.0-alpha.1 | P0: hello на GPU + CPU fallback, snapshot |
| 2.0.0-alpha.2 | P1: контролы, тема |
| 2.0.0-beta.1 | P2: GPU, damage |
| 2.0.0-beta.2 | P3: state, формы |
| 2.0.0-rc.1 | P4: текст, a11y |
| 2.0.0 | P5: mobile/POS, стабильный API |
