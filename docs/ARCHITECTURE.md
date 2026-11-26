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

Реализованный механизм (A3) — регионы, а не поля-писатели:

```rust
let count = State::new(0);

Button::primary("+")
    .on_click({
        let count = count.clone();
        move || { count.update(|value| *value += 1); }
    });

// Поддерево описывается заново, когда count изменился.
Column::new().child(count.region({
    let count = count.clone();
    move || Column::new()
        .child(Text::new(format!("Нажатий: {}", count.get())))
        .build(&Theme::dark())
}))
```

- `State<T>` — `Rc<StateCell<T>>` + `RefCell<T>`. Кто владеет значением —
  установлено замером, а не намерением: **дерево владеет тем, что рисует**.
  Пока регион жив, в дереве две сильные ссылки на состояние (probe на узле и
  захват внутри замыкания), поэтому `drop(handle)` у приложения значение **не
  освобождает** — зато оно больше не может быть изменено извне, и регион
  перестаёт перезапускаться. Освобождение происходит, когда узел уходит из
  дерева: освобождённый слот арены обнуляется целиком (style/text/region/
  замыкания), иначе мёртвый слот держал бы чужое состояние до случайного
  переиспользования — утечка, видимая только в долгой сессии.
- `apply_regions()` перезапускает замыкания только тех регионов, чей state
  менялся; `restage()` делает layout+scene один раз.
- Запись того же значения — не изменение (`set` возвращает false); запись из
  собственного региона — паника с объяснением, а не stack overflow.
- Приложения без `State` идут прежним путём (`view()` на каждое событие):
  внедрение инкрементальное, а не «переписывай экран».

Чего сознательно **нет**: `Text::bind(&state, |&T| String)` из раннего плана.
Причина измерена, а не идеологическая: `apply_regions` стоит 0.00 мс на кадр
(PERFORMANCE §8), то есть value-only путь экономил бы работу, которой уже нет,
ценой второго механизма с собственными правилами подписки. Если решалка
контейнера станет дешёвой (виртуализация, Этап B) и profile покажет, что
перебор замыканий заметен — value-only вернётся отдельным ADR.

### Ключи

Идентичность узла: `tag` + явный `WidgetKey` (`List::rows(data, key, row)`).
Без ключа дети сопоставляются позиционно — и тогда перестановка данных
переносит скролл/фокус вместе с содержимым (задокументировано в ADR-016).

## 4. Кадр

Целевой поток (статус каждого шага — правее):

```text
event → route (chain/capture/hover)  # A4 срез 2: UiRuntime::dispatch
      → mutate State                 # A3 сделано: регион, а не весь экран
      → mark dirty nodes             # A2 сделано: флаги стадий
      → rebuild dirty subtrees       # A1 сделано: sync пишет поля на месте
      → layout (Taffy, только изменившиеся)   # A2 сделано: TaffyTree живёт
                                    # между кадрами; перешивание всё ещё O(детей
                                    # грязного контейнера) — см. PERFORMANCE §8
      → measure text (shaped)        # A5 сделано: rustybuzz, кластеры; метрика
                                    # исправлена 0.826x -> 1.0 (ADR-026)
      → scene build (display list)   # строится целиком, но damage считается
                                    # по узлам (A2c)
      → renderer.paint(scene, damage)# отбраковка по региону работает (A2a/A2c),
                                    # сверка damage — по кандидатам (ADR-025)
      → present                      # есть; режим без блокировки (ADR-023),
                                    # композитинг в кодированном sRGB (ADR-028)
```

Измеренная цена одного нажатия клавиши — в [PERFORMANCE](PERFORMANCE.md) §8:
0 новых узлов, 1 обновлённый, 9 переизмеренных листов, 4 перерисованных
примитива. Цена одного события ввода (20 000 строк): 0.25 мс — столько же,
сколько стоил и прежний одиночный hit-test; маршрутизация сверху ничего не
добавила.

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
- Surface: `wgpu::Surface`; режим present выбирается `choose_present_mode` —
  Mailbox, если поддерживается, иначе AutoVsync/Fifo. Причина в ADR-023:
  vsync-режим умудрялся остановить событийный цикл целиком.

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

- AccessKit-мост на native (`feature = "accessibility"`), ARIA-снимок на web.
- Роли, имена, состояния (`disabled/checked/selected/focused`) читаются из
  `Node`; координаты отдаются в **написанном** пространстве
  (`UiTree::painted_rect`), иначе screen reader указывает на место, где виджет
  уже не рисуется после скролла.
- Клавиатурная достижимость (A4, первый срез): один таб-стоп на контрол, стоп
  на элементе-владельце обработчика, отключённый контрол недостижим — см.
  ADR-021. Правило закреплено тестами `disabled_controls_are_not_reachable` и
  `each_control_contributes_exactly_one_tab_stop`.
- Срез 2 (A4): маршрут событий — цепочка, capture между press и release,
  enter/leave как разность цепочек, всплытие с `EventFlow::Stop`, роли
  отключённых узлов пропускаются (ADR-022).
- Чего ещё нет: focus scopes и trap для модалок, `tabindex`-порядок
  (обход = порядок арены), IME-preedit и курсорные операции по кластерам,
  AT-клиентский e2e в CI (docs/CI.md §6).

## 10. Ошибки и запреты

- Нет CSS, классов, `.css`-файлов.
- Нет `unsafe` в публичных крейтах без явного ADR.
- Нет фоновых потоков рендера в v2.0: один UI-поток, как во Flutter.
- Нет чтения пикселей из GPU (readback) в обычном кадре.
