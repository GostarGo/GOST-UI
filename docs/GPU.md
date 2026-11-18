# GPU-бэкенд (wgpu 30)

Статус: v1 работает. CPU-путь остаётся default и визуальным эталоном.

## Сборка и запуск

```bash
cargo test -p gost-render-gpu
cargo build --release -p gost-render-gpu
```

Сборка без feature `gpu` отвечает понятной ошибкой на `--gpu`.

## Что поддерживает v1

- инстансный SDF rounded-rect: solid fill, border/stroke (кольца, иконки, nav);
- текст через R8 glyph atlas 1024²;
- surface: `wgpu::Surface` + winit, `AutoVsync`, resize, обработка
  `Success/Suboptimal/Outdated/Lost/Timeout/Occluded`;
- headless render в `Rgba8UnormSrgb` + readback + PNG;
- CPU-fallback: если adapter/surface/pipeline не создались, платформа
  логирует ошибку и продолжает на softbuffer.

## Деградации v1 (осознанно)

| Эффект | GPU v1 |
|---|---|
| linear/radial/sweep gradient | последний stop (solid) |
| box-shadow | пропускается |
| clip (scissor/rounded) | пропускается |
| mask/filter | пропускается |
| SVG-path иконки | alpha-атлас, цвет инстансом |

Поэтому GPU-кадр функционален, но не пиксель-в-пиксель равен CPU.
CPU остаётся эталоном для golden/reference; GPU-паритет — следующий этап.

## Бюджеты (release)

| GPU snapshot 393×852 | работает на llvmpipe | — |

Для размера GPU включены только Vulkan+GLES, `opt-level="z"` для wgpu/naga
и `opt-level="z"` для `gost-render-gpu`/`gost-platform`; CPU-сборка не тянет wgpu.

## Ограничения замеров

Локальный Vulkan-адаптер — `llvmpipe` (software); GPU-окно живёт, headless
snapshot корректен, но 2 мс/RSS 35 МБ проверяются на целевом железе.
`gost-render-gpu` тесты проходят и на `AMD TURKS` (GL) при включённом GLES.

## Дальше

1. Gradients/shadows в SDF-шейдере.
2. Scissor/clip и батчи по clip-регионам.
3. GPU parity на golden-сценах и perf-замеры на dGPU.

## Постоянный glyph/icon atlas

`GpuRenderer` хранит атлас между кадрами:

- glyph key `(char, weight, size_bits)`, icon key `(icon_hash, width, height)`;
- UV/offset кэшируются, маска растеризуется только на miss;
- texture upload выполняется только при `atlas_dirty`;
- при переполнении атлас сбрасывается на следующем кадре.

Раньше `fonts.rasterize`/`rasterize_icon` и заливка 1024² атласа выполнялись
каждый кадр; теперь это только cache miss/изменение сцены.
