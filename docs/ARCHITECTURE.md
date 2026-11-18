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
  focus/disabled/selected, scroll state, text input state.
- Дерево **retained**: живёт между кадрами; виджеты не аллоцируют его заново
  каждый кадр, а обновляют при изменении состояния.
- Идентичность: `WidgetKey` (стабильный ключ из приложения или позиции) для
  сохранения фокуса и скролла при перестройке.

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

- `State<T>` — `Rc<RefCell<T>>` + список подписчиков (слабые ссылки).
- `Text::bind`/`Widget::bind` подписываются на состояние и помечают
  ближайший узел грязным.
- Runtime в начале кадра перестраивает только грязные поддеревья,
  затем layout (если геометрия изменилась) и paint.
- Никакого глобального diff всего дерева: явные подписки.

## 4. Кадр

```text
event → mutate State
      → mark dirty nodes
      → rebuild dirty subtrees (widget build)
      → layout (Taffy, только изменившиеся)
      → scene build (display list)
      → renderer.paint(scene, damage)
      → present
```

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
