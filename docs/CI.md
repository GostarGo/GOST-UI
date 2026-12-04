# CI/CD: что именно доказывает каждый прогон

CI здесь — не галочка, а способ не врать себе о поддержке платформ. Каждый job
формулирует, **что он проверяет** и **чего он проверить не может**.

## 1. Уровни проверки

| Уровень | Что проверяется | Как выглядит в CI |
|---|---|---|
| L0 compile | код собирается под цель | `cargo check --workspace --target …` |
| L1 headless render | GPU/CPU реально рисуют пиксели по координатам сцены | тесты `gost-render-gpu` / `gost-render-cpu` |
| L2 window present | открыто окно, выбран бэкенд, кадры презентованы, чистый выход | job'ы `Smoke · …` |
| L3 input | указатель доходит до хендлера | X11 + `xdotool click` |
| L4 lifecycle | suspend/resume, surface lost, IME, safe-area | **не покрыто** (нужны APK/IPA) |
| L5 a11y e2e | AT-клиент видит роли и вызывает действия | **не покрыто** |

Порог «всё работает» сегодня = L1+L2 на трёх десктопах и L0 на мобильных.
Всё остальное помечено как неготовое, а не как «зелёное».

## 2. Матрица job'ов

| Job | Runner | Уровень | Чего не доказывает |
|---|---|---|---|
| `Static · fmt/clippy/deny` | ubuntu | — | рендеринга нет, только статика и лицензии |
| `Test · ubuntu / macos / windows` | три ОС | L1 | окно, ввод, DPI, present |
| `Smoke · X11 + xdotool click` | ubuntu + Xvfb | L2+L3 | Wayland, реальный DE, touch |
| `Smoke · Wayland (Weston headless)` | ubuntu | L2 | GNOME/KDE, decorations, fractional scale |
| `Smoke · macOS window (Metal)` | macos | L2 | второй монитор, occlusion-политики |
| `Smoke · Windows window (DX12)` | windows | L2 | интерактивной сессии на раннере нет |
| `Android · arm64 / armv7 / x86_64` | ubuntu | L0 | запуск, IME, lifecycle surface |
| `iOS · device + simulator` | macos | L0 | запуск в симуляторе |
| `Locality · счётчики на ввод` | ubuntu | метрика | время кадра и RSS — только счётчики |
| `Size budget · 3 ОС` | три ОС | метрика | RSS и время кадра в CI не измеряются |

### Почему `GOST_REQUIRE_GPU=1` стоит глобально

Раньше GPU-тесты делали `skip`, когда адаптера нет: suite оставался зелёным,
не отрендерив ни пикселя. Теперь отсутствие адаптера в CI валит job. Локально
переменная не выставлена, поэтому по-прежнему безопасно skip'нуть на машине без
Vulkan/Metal/DX12.

### Почему smoke сам сообщает бэкенд

`BackendInfo.window_backend` берётся из raw-window-handle, а не из
`$DISPLAY`/`$WAYLAND_DISPLAY`. Winit при двух сокетах выбирает Wayland, так что
без этой проверки «Wayland-джоб» мог тихо превратиться в X11-джоб. Аналогично с
`presenter`: если GPU не поднялся и окно рисует CPU, GPU-прогон обязан упасть, а
не тихо получить CPU.

## 3. Что пришлось исправить в коде, чтобы CI имел смысл

Конфиг сам по себе ничего бы не доказал:

- **X11 не собирался.** `winit`/`softbuffer` были подключены без `x11`, то есть
  под X11 окно не открывалось, хотя ARCHITECTURE обещала «winit X11/Wayland».
- **Metal и DX12 не собирались.** `wgpu` шёл с `features = ["vulkan"]`; на
  macOS/iOS GPU-путь отсутствовал, на Windows был только Vulkan. Бэкенды
  перенесены в target-specific зависимости
  ([gost-render-gpu/Cargo.toml](../crates/gost-render-gpu/Cargo.toml)).
- **`PlatformApp` не мог ничего сообщить о себе**: добавлены
  `on_ready(&BackendInfo)` и `should_exit()`.
- `GpuSurface::backend_name()` — прогон печатает `vulkan/metal/dx12/gles`.
- Проверка лицензий идёт прямым бинарём `cargo-deny`: docker-action
  `EmbarkStudios/cargo-deny-action@v2` упал без читаемого лога (ран 44473149371),
  что делает такой гейт бесполезным.
- Новый assert `rendered_pixels_match_scene_geometry`: «GPU что-то нарисовал»
  больше не засчитывается вместо «GPU нарисовал сцену в своих координатах».
- `decorations` (CSD Wayland) вынесены в opt-in feature: 0,44 MiB за titlebar
  киоску не нужны.

Подробности и цены — [ADR-015](DECISIONS.md), бюджеты —
[PERFORMANCE](PERFORMANCE.md).

## 4. Локальный повтор

```bash
scripts/ci/verify-local.sh            # статика, тесты, кросс-компиляции, размеры
scripts/ci/verify-local.sh --display  # + окно на текущем display server
```

Точечно:

```bash
# Wayland, не трогая свой DE:
scripts/ci/wayland-headless.sh cpu
scripts/ci/wayland-headless.sh gpu

# X11 + настоящий клик:
xvfb-run -a --server-args="-screen 0 1280x900x24" scripts/ci/x11-click.sh

# GPU-тесты на software Vulkan, когда дискретной карты нет:
VK_ICD_FILENAMES=/usr/share/vulkan/icd.d/lvp_icd.x86_64.json GOST_REQUIRE_GPU=1 \
  scripts/cargo.sh test -p gost-render-gpu --features gles

# Что стоит как «открытые критерии» (сегодня падает — это список задач A1/A2):
cargo test -p gost-runtime --test locality -- --ignored

# Локальность обновления (счётчики вместо таймингов):
./scripts/ci/locality-check.sh

# Android: NDK обязателен — build-скрипт android-activity компилирует C++ glue.
#   Без ANDROID_NDK_HOME ошибка звучит как "failed to find tool
#   aarch64-linux-android-clang++", то есть совсем не про NDK.
# Feature game-activity/native-activity тоже обязателен: без него android-activity
#   падает на "Either "game-activity" or "native-activity" must be enabled",
#   и выглядит это как поломка цели, а не как незакрытый feature.
export ANDROID_NDK_HOME="$HOME/Android/Sdk/ndk/<version>"
PATH="$ANDROID_NDK_HOME/toolchains/llvm/prebuilt/linux-x86_64/bin:$PATH" \
  scripts/cargo.sh check --workspace --target aarch64-linux-android \
  --features gost-platform/gpu,gost-platform/gles,gost-platform/game-activity,gost-platform/accessibility
```

Флаги smoke: `GOST_SMOKE_FRAMES`, `GOST_SMOKE_TIMEOUT`, `GOST_SMOKE_GPU`,
`GOST_SMOKE_CLICK`, `GOST_SMOKE_EXPECT_BACKEND`, `GOST_SMOKE_BACKENDS`,
`GOST_SMOKE_WALL_TIMEOUT`.

## 5. Что валит сборку

- GPU-адаптер отсутствует при `GOST_REQUIRE_GPU=1`;
- GPU-прогон упал на CPU-презентер (`GOST_SMOKE_GPU=1`);
- `window_backend` не совпал с ожидаемым;
- клик не дошёл до хендлера (X11);
- любой счётчик локальности выше `gate_max` из
  [bench/locality-baseline.json](bench/locality-baseline.json) — например, если
  правка добавила пересборку дерева там, где раньше хватало трёх узлов
  ([PERFORMANCE](PERFORMANCE.md) §8);
- размер: CPU base > 5,00 MiB, GPU base > 8,50 MiB, desktop-конфиг
  (`gpu,gles,decorations`) > 10,00 MiB, сборка со всеми фичами > 12,00 MiB
  (всё — на Linux; macOS/Windows отчитываются без гейта);
- `VERSION` не совпадает с тегом;
- fmt/clippy `-D warnings`, rustdoc, `cargo deny`, licenses/advisories.

Не валит (пока): регрессии времени кадра и RSS — замеров в CI нет.

## 6. Чего здесь сознательно нет

| Не покрыто | Причина | Что для этого нужно |
|---|---|---|
| Android-эмулятор | APK-каркаса нет: `run_android` есть, упаковки нет | `platform/android/`: Gradle + GameActivity + `cargo-ndk`, затем `adb`/screenshot-ассерты |
| Android-артефакт в релизе | `gost-ui` — rlib: `.so` не производится; пустые архивы публиковались до alpha.15, job убран | cdylib-крейт с JNI-точками входа, затем вернуть job в release.yml |
| iOS Simulator | нет `.xcodeproj` и UIKit-обёртки surface | scaffold + `xcodebuild -destination "platform=iOS Simulator"` |
| POS / DRM / fbdev | бэкенд не реализован | self-hosted раннер с железом |
| Web/wasm в браузере | сборка и артефакт проверяются джобом `WASM · wasm32-unknown-unknown`, но headless-браузера нет | добавить прогон wasm-bindgen-test в headless Chrome/Firefox |
| a11y e2e (L5) | AccessKit-дерево строится, но AT-клиент не подключается | AT-SPI тест на Linux-раннере |
| frame time / RSS | харнес есть (`examples/perf`, baseline в `docs/bench/`), гейта нет | несколько прогонов `perf --json` как артефакт, потом медиана и порог (§6–7 PERFORMANCE.md) |

Именно этот список превращает L0/L1/L2 в «работает». Он идёт следующим шагом
по общему плану ([ROADMAP](ROADMAP.md)).

## 7. Правила сопровождения

1. **Новая платформа = новый job с явным уровнем.** В таблице обязана появиться
   колонка «чего не доказывает» — без неё job декоративен.
2. **Не переводить упавший smoke в `continue-on-error`.** Флак чинится
   (timeout, детерминизм, корректное условие пропуска) либо заводится issue,
   блокирующая релиз.
3. **Required checks:** `static`, `test` (три ОС), `smoke-x11`, `smoke-wayland`.
   Мобильные compile-gates и size становятся required после первого зелёного
   прогона, чтобы дрейф окружения не блокировал merge.
4. **Тег обязан быть зелёным**: `release.yml` вызывает `ci.yml` через
   `workflow_call` и не публикует артефакты поверх падающего suite.
5. **Первая серия прогонов на GitHub — baseline.** Красный job означает
   найденный дефект: чинится код, а не YAML.

## 7. Известная ловушка: GPU-smoke и режим present

Раньше оконный GPU-smoke иногда «висел»: процесс жив, кадров нет. Причина не в
коде теста — `AutoVsync` разрешается в Fifo, а Fifo ждёт v-blank от
композитора; если сессия простаивает (DPMS, затемнённое окно), v-blank не
наступает и событийный цикл стоит вместе с ним. Замерено на одном адаптере:
Mailbox — `ok` за 1.2 с, Fifo — не заканчивает и один кадр (0.26 с CPU за
минуту).

Выбор режима — в `choose_present_mode` (ADR-023), поэтому CI не зависит от
состояния desktop-сессии. Если такой симптом появится снова, сначала
проверяйте `caps.present_modes` адаптера, а не тайминги: лечится режимом, не
`continue-on-error`.

## 8. Паритет CPU/GPU: что он доказывает и чего не доказывает

`cargo test -p gost-render-gpu` включает корпус из 14 сцен (`tests/parity.rs`)
и печатает измерение каждого кейса, а не только падения. Гейт двухуровневый:
расхождение «глубоко внутри / глубоко снаружи» (5×5 блок) не допускается ни у
одного кейса, кроме тени, где различаются алгоритмы размытия и это описано
бюджетом; AA-различия ограничены числами, снятыми с llvmpipe.

Чего это **не** доказывает, и не притворяется:

- пороги сняты на llvmpipe (Vulkan) в CI на `ubuntu-latest`. Тот же корпус
  при этом реально выполняется и на других бэкендах: `Test · macos/windows`
  гоняют `cargo test --workspace --all-features` с `GOST_REQUIRE_GPU=1`, то
  есть паритет на Metal и DX12 — часть зелёного гейта, а не открытая работа
  (зелёные прогоны с alpha.11). Пороги по-прежнему сняты на llvmpipe, поэтому
  красный результат на другом бэкенде читается как «насколько» (числа в логе),
  а не как «код сломан»;
- тест проверяет **сцену**, а не окно: swapchain, present и композитинг
  рабочего стола остаются на smoke (`smoke-macos`, `smoke-windows`,
  `smoke-wayland`/`smoke-x11`), и в частности потому, что present-режим
  способен остановить цикл целиком (ADR-023);
- он не проверяет цвета в цветовом пространстве рабочего стола: известная
  систематическая разница — CPU смешивает в кодированных байтах, GPU в
  линейном свете — воспроизводится `cargo run --release -p gost-render-gpu
  --example gamma_probe` и будет закрыта переводом CPU-пути в линейное
  композитирование (ADR-028).

Если паритет краснеет локально без адаптера: `GOST_REQUIRE_GPU=1` означает
«не пропускать молча». Без него тест печатает skip и проходит, и это
осознанно не зелёный результат, а отсутствие измерения — так же, как с
любым другим уровнем L0–L5 из таблицы выше.
