# Рендеринг GOST UI 2.0

## 1. Два рендерера, один Scene

```text
UiTree + layout
      │
      ▼
 SceneBuilder (переиспользуемый буфер)
      │
      ├── CpuRenderer  (tiny-skia → softbuffer/PNG)
      └── GpuRenderer  (wgpu → surface)
```

`Scene` — плоский список примитивов:
`Rect`, `RoundedRect`, `Path`, `TextRun`, `Image`, `Shadow`, `Clip`.
Сцена строится один раз за кадр; оба рендерера её только исполняют.

## 2. GPU: wgpu

- **Один бэкенд**, backend-фичи по цели:
  - macOS/iOS — `metal`;
  - Windows — `dx12` + `vulkan`;
  - Linux/Android — `vulkan` + `gles`;
  - web — `webgpu` (после CPU-версии).
- Один pipeline на категорию: rounded-rect/gradient, glyph, image.
- Инстансы в одном вершинном буфере; атлас глифов R8 1024² (рост до 2048²).
- Клип — scissor; вложенные скругления — маска/SDF после P2.
- Никаких per-node GPU-буферов; никакого readback.
- `AutoVsync`, 2 swapchain image; кадры только по событию/анимации.

### Почему не OpenGL+Metal руками

- Metal уже покрывается wgpu; отдельный backend = ×2 кода и тестов.
- OpenGL на macOS deprecated (4.1 max), iOS GLES тоже deprecated.
- Нет DX12/Vulkan/WebGPU путей.
- Ручные шейдеры дублируются; риск расхождений визуала.

Если понадобится сверхлёгкий GLES-путь для POS — добавим `glow` как
**третий** backend по результатам замеров, не вместо wgpu.

## 3. CPU

- tiny-skia + ab_glyph (P0–P1), позже общий glyph atlas.
- Partial redraw: только damage-регион.
- CPU — default для POS/embedded и fallback, если GPU-адаптера нет.
- Whole-frame fallback: если сцена содержит неподдержанный GPU-эффект,
  CPU рисует весь кадр (без смешивания).

## 4. Damage

- Runtime отдаёт регион повреждения, **сопоставленный по узлам**: `Scene`
  хранит `node_ranges` — какой отрезок display list принадлежит какому узлу.
  Сравнение по позициям в списке ушло, потому что любое изменение длины
  списка (строке добавили тень) означало бы полный перекрас.
- CPU: перед отрисовкой регион **обнуляется** (`CpuRenderer::begin_damage` →
  `clear_pixels`), затем рисуются только примитивы, чьи `bounds()` его
  пересекают. Без обнуления ушедший контент оставался призраком, а новый
  композился поверх старого — см. поправку к ADR-014.
- GPU: scissor + `LoadOp::Load` на persistent target; swapchain не хранит
  прошлый кадр.
- Примитив без bounds (push/pop клипа) не отбраковывается никогда: он сам
  пикселей не рисует, но его потеря ломает стек клипов у всего после него.
- Допуск: кадр под маской отличается от полного перекраса не более чем на
  2 уровня на AA-крае (проверяется `tests/culling.rs`).
- Измерено: частичный redraw на grid 10 000 — 0.44 мс вместо 31.8 мс;
  отбраковано 9998 из 10 002 примитивов.

## 5. Текст

- Сейчас: ab_glyph (ttf-parser), 5 вендоренных веса Inter, glyph cache в
  растеризаторе, layout-кэш по `(text, style, max_width)`.
- Перенос по ширине работает: лист внутри `Column` переизмеряется с
  известной шириной и растёт по строкам (проверено двусторонним тестом
  `text_wraps_to_the_available_width`: 58 символов при 18 px в колонке
  393 px дают 48 px — две строки; короткая строка остаётся одной).
- P4/A5: HarfBuzz/rustybuzz + skrifa — лигатуры, кернинг, bidi, кластеры,
  системный fallback, а также `max_lines`/`ellipsis` по-настоящему
  (сегодня они зависят от того же measure-пути и требуют кластерного
  break-анализа для CJK/RTL).
- Атлас: R8, LRU, upload только новых sub-rect.
- Цветной emoji и SDF — после 2.0.

## 6. Эффекты

| Эффект | GPU | CPU |
|---|---|---|
| solid/rounded rect | да | да |
| linear/radial gradient | да | да |
| box-shadow (слои) | да (P2) | да |
| image/object-fit | да (P2) | да |
| clip rect/rounded | scissor/SDF | mask |
| transform translate/scale | да (P2) | да |
| conic-gradient | позже | аппроксимация |
| mask-image | позже | да |
| backdrop blur | позже | да |

Неподдержанное → CPU whole-frame.

## 7. Бюджеты

| Метрика | Цель |
|---|---|
| GPU full frame 480×720 | ≤ 2 мс |
| GPU full 1080p | ≤ 4 мс |
| CPU partial | ≤ 1 мс |
| CPU full 480×720 | ≤ 8 мс |
| Idle кадры | 0 |
| RAM атласа | 1 МБ (1024²) |
| Бинарник GPU | ≤ 7 МБ |
| Бинарник CPU | ≤ 4 МБ |

## 8. Тесты

- unit: SceneBuilder, батчи, clip, damage.
- headless GPU: рендер в texture + readback **только в тесте**.
- snapshot: PNG на 3 размера × light/dark; diff с эталоном.
- layout JSON: rect'ы узлов для проверки без картинки.

## 9. Ошибки

- потеря адаптера/surface → лог и переход на CPU;
- ошибка шейдера → fallback CPU, не паника;
- OOM текстуры → уменьшить атлас/отказать в эффекте, но не терять кадр.
