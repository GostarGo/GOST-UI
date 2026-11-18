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

- Runtime отдаёт `DamageRect` (объединение изменившихся узлов).
- GPU: scissor + `LoadOp::Load` на persistent target; swapchain не хранит
  прошлый кадр.
- CPU: перерисовка прямоугольника в pixmap; softbuffer
  `present_with_damage`.
- Анимации, скролл и инерция помечают damage автоматически.

## 5. Текст

- P0–P1: ab_glyph, метрики/wrap, glyph cache.
- P4: HarfBuzz/swash — лигатуры, кернинг, bidi, сложные скрипты.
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
