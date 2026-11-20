# Архитектура GOST UI 2.0

## 1. Слои

```text
Application
   │  widgets (typed API, state)
   ▼
gost-widgets  ──►  gost-runtime (rebuild, damage, focus, IME)
   │                     │
   ▼                     ▼
gost-core (Node tree, Style, Taffy, events, a11y snapshot)
   │
   ├── gost-text (shape + glyph atlas)
   ├── gost-render (Scene/Painter contract)
   │       ├── gost-render-cpu  (tiny-skia, softbuffer)
   │       └── gost-render-gpu  (wgpu surface)
   └── gost-platform(-web) (winit, input, surface, DPI)
```

`gost-ui` — фасад, реэкспортирует widgets/runtime/theme/platform.

## 2. Дерево

- `Node`: id, tag (для отладки), children, style (typed), rect, flags,
  focus/disabled/selected, generation.
- Дерево **retained**: `UiTree::sync(element)` сверяет описание с живым деревом
  и пишет поля совпавших узлов на месте. Неизменённый узел сохраняет `NodeId`,
  изменённый — нет; слоты освобождаются в arena-лист и переиспользуются, поэтому
  фильтруемый список не растит память бесконечно.
- Идентичность: `WidgetKey` — явный ключ из данных (`List::rows(data, key, row)`)
  либо позиция. Правила:
  1. несовпадение `tag` или ключа = другой виджет: старшее поддерево сбрасывается,
     новое строится (переделать `Text` в `RichText` на том же месте — потерять
     фокус и скролл, и это осознанно);
  2. явные ключи сопоставляются сквозь перестановку — порядок данных может
     меняться, состояние остаётся;
  3. без ключей — совпадение по позиции: перестановка строк переносит их
     скролл/фокус вместе с содержимым.
- Состояние, не входящее в описание (`NodeState`: scroll, hover, pressed,
  capture), живёт в таблице рядом с деревом и сбрасывается по `generation`,
  когда слот перешёл другому узлу.
- Чего в дереве **ещё нет**: собственного состояния ввода/курсора (A4) и
  инкрементального обхода — `sync` сегодня посещает все узлы, хотя изменились
  пять (A2).

## 3. Состояние

```rust
let count = State::new(0);

Button::primary("+")
    .on_click({
        let count = count.clone();
        move || count.update(|value| *value += 1)
    });

Text::bind(&count, |value| format!("Нажатий: {value}"))
```

- **Статус: не реализовано.** `State<T>` и `bind` — пакет A3; сегодня приложение
  перестраивает `Element`-дерево целиком в `view()` и отдаёт его `prepare()`.
- После A3: `State<T>` — `Rc<RefCell<T>>` + слабые подписчики; `Text::bind`
  помечает ближайший узел грязным; runtime перестраивает только грязные
  поддеревья, а не весь экран.
- Никакого глобального diff всего дерева: явные подписки.

## 4. Кадр

Целевой поток (статус каждого шага — правее):

```text
event → mutate State              # A3, нет
      → mark dirty nodes          # A2 частично: флаги есть, обход ещё полный
      → rebuild dirty subtrees    # A1 сделано: sync пишет поля на месте
      → layout (Taffy, только изменившиеся)   # A2, нет: дерево пересоздаётся
      → scene build (display list)             # A2, нет: строится целиком
      → renderer.paint(scene, damage)          # регион считается, но не
                                               # используется для отбраковки
      → present                                  # есть
```

Измеренная цена одного нажатия клавиши сегодня — в
[PERFORMANCE](PERFORMANCE.md) §8: 0 новых узлов, 125 посещённых, 519
переизмеренных листов текста, 100 перерисованных примитивов при регионе
повреждения в 5.5% экрана.

- В простое кадров нет: `ControlFlow::Wait`.
- Анимации/инерция скролла ставят deadline, а не постоянный RAF.
- Damage: `UiRuntime` отдаёт прямоугольник; GPU — scissor + `LoadOp::Load`
  на persistent target; CPU — перерисовка региона.

## 5. Рендер-контракт

```rust
pub trait Renderer {
    fn begin(&mut self, target: &mut FrameTarget, size: Size, scale: f32);
    fn draw_rect(&mut self, rect: Rect, paint: RectPaint);
    fn draw_path(&mut self, path: &Path, paint: &Paint);
    fn draw_text(&mut self, run: &TextRun, paint: &TextPaint);
    fn draw_image(&mut self, rect: Rect, image: &Image, fit: ImageFit);
    fn end(&mut self);
}
```

- `Scene` — переиспользуемый буфер примитивов, не аллоцируется на кадр.
- GPU-рендерер батчит примитивы; CPU — рисует сразу (tiny-skia).
- Если сцена содержит эффект, не поддержанный GPU (например, сложная маска),
  **весь кадр** уходит на CPU; смешивания в одном кадре нет.

## 6. GPU

- **Один бэкенд `wgpu`**, backend-фичи по платформе:
  Metal (macOS/iOS), DX12+Vulkan (Windows), Vulkan+GLES (Linux/Android),
  WebGPU (web, позже).
- Один pipeline на категорию: rounded-rect/gradient, image, glyph.
- Инстансы в одном вершинном буфере; атлас глифов R8 1024².
- Никаких per-node буферов, никакого readback.
- Surface: `wgpu::Surface`, `AutoVsync`; idle — без кадров.

Почему не OpenGL+Metal руками: см. [DECISIONS](DECISIONS.md).

## 7. Текст

- `gost-text`: HarfBuzz-шейпинг через `swash`/`harfrust`, glyph atlas.
- Fontdue остаётся fallback-растеризатором на старте (этап P0–P1).
- Атлас LRU, рост 1024→2048, upload только грязных sub-rect.
- Сложные скрипты/bidi — P4; цветные emoji — после 2.0.

## 8. Платформы

| Платформа | Рендер | Ввод |
|---|---|---|
| Windows | wgpu DX12/Vulkan | winit |
| macOS/iOS | wgpu Metal | winit / UIKit |
| Linux | wgpu Vulkan/GLES | winit X11/Wayland |
| Android | wgpu Vulkan/GLES | winit + JNI, IME |
| Web | CPU Canvas 2D (v2.0), WebGPU позже | pointer/keyboard/IME |
| POS Linux | CPU или GLES | evdev/DRM, scaner |

Safe-area, DPI, reduced-motion и color-scheme — часть `gost-platform`.

## 9. Доступность

- `AccessKit` adapter на native; ARIA-снимок на web.
- Роли, имена, состояния (`disabled/checked/selected`) — в `Node`.
- Фокус-порядок из дерева, `focus-visible` — из платформы.

## 10. Ошибки и запреты

- Нет CSS, классов, `.css`-файлов.
- Нет `unsafe` в публичных крейтах без явного ADR.
- Нет фоновых потоков рендера в v2.0: один UI-поток, как во Flutter.
- Нет чтения пикселей из GPU (readback) в обычном кадре.
