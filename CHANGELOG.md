# Changelog

All notable changes to GOST UI are documented here.
Format: [Keep a Changelog](https://keepachangelog.com/), versioning: [SemVer](https://semver.org/).

## [Unreleased]

### Added

- Пакет A0 — измеримость локальности обновления (база для этапа «ядро»):
  - `gost_core::FrameStats` — счётчики одного кадра (`built_nodes`,
    `new_nodes`/`dropped_nodes`, `taffy_rebuilds`, `measured_leaves`,
    `layout_nodes_written`/`_changed`, `primitives_built`/`_painted`, damage);
  - `gost_core::NodeFlags` (`BUILD`/`LAYOUT`/`PAINT`/`A11Y`) на узле — разные
    стадии работы больше не одно и то же «грязно»;
  - `LayoutEngine::counts()` — сколько листьев переизмерено и сколько rect'ов
    реально изменилось;
  - `UiRuntime::stats()`;
  - `examples/perf --assert-locality [--json]` — сценарий «один символ в поле
    на экране с 24 строк»;
  - гейт `scripts/ci/locality-check.sh` + `docs/bench/locality-baseline.json`
    и CI-job `Locality`: падает, если счётчик перерос `gate_max`, и подсказывает
    затянуть baseline, когда число уже достигло цели A2;
  - `crates/gost-runtime/tests/locality.rs` — активные инварианты (пустой кадр
    не красит ничего; сегодня ввод пересобирает весь экран) плюс четыре
    критерия A1/A2 под `#[ignore]`, которые сегодня падают.
- Замерено, сколько стоит один ввод с клавиатуры: 125 пересобранных узлов,
  519 переизмеренных листов текста, 125 сброшенных и 125 созданных NodeId,
  100 отрисованных примитивов при damage-регионе в 5.5% экрана. Цель A1/A2 —
  ≤3 / ≤8 / 0 / ≤20 (PERFORMANCE §8).

### Changed

- `perf`-харнес больше не зависит от порядка стадий ручного сравнения: у
  `TextField`-сценария общий код с примерами, чтобы счётчики и тайминги
  измеряли одно и то же дерево.

### Fixed

- Тест `reordered_rows_keep_their_node_ids` проходил вакуумно — сравнивались
  два пустых списка, потому что ключи в дереве не выставляет ни один виджет.
  Добавлен assert на непустоту: тест падает по правильной причине, а не
  имитирует зелёный.

### Added

- CI/CD по всем целевым платформам: тесты с реальным GPU-рендерингом
  (Linux/macOS/Windows), smoke-прогоны настоящих окон (X11, Wayland через
  headless Weston, macOS, Windows), compile-гейты Android (arm64/armv7/x86_64)
  и iOS (device + simulator), гейт размеров бинарников. Описание уровней
  проверки и того, чего каждый job не доказывает: [docs/CI.md](docs/CI.md).
- Release-workflow: артефакты для трёх десктопов + Android/iOS библиотеки,
  публикация только поверх зелёного CI (`workflow_call`).
- `crates/gost-platform/examples/smoke.rs`: открывает окно, сообщает выбранный
  winit/wgpu бэкенд, требует заданное число кадров и (опционально) реальный
  клик, выходит с ненулевым кодом при откате на CPU или неверном бэкенде.
- `PlatformApp::on_ready(&BackendInfo)` и `PlatformApp::should_exit()`.
- `BackendInfo` с полями `presenter`, `backend`, `adapter`, `window_backend`.
- `GpuSurface::backend_name()`.
- Feature `gost-platform/decorations` (Wayland CSD, +0,44 MiB) — opt-in.
- `GOST_REQUIRE_GPU=1`: отсутствие GPU-адаптера валит тесты вместо тихого
  `skip`; локально поведение пропуска сохранено.
- Скрипты `scripts/ci/{smoke,wayland-headless,x11-click,size-report,verify-local}.sh`.

### Fixed

- **X11 не поддерживался**: `winit`/`softbuffer` собирались без feature `x11`,
  поэтому под X11 нельзя было открыть окно (ARCHITECTURE обещала X11/Wayland).
- **Metal и DX12 не собирались**: `wgpu` шёл только с Vulkan, поэтому на
  macOS/iOS/Windows GPU-путь отсутствовал и молча падал на CPU. Бэкенды
  теперь выбираются целевой платформой.
- GPU-тесты засчитывали «нарисованы какие-то пиксели»; добавлен assert
  `rendered_pixels_match_scene_geometry` на координаты сцены.
- Проверка лицензий запускалась docker-action'ом без читаемого лога (ран
  44473149371) — теперь прямым бинарём `cargo-deny`.

### Changed

- Бюджеты размера пересняты по замерам (ADR-015): CPU base ≤ 5,00 MiB,
  GPU base ≤ 8,50 MiB, desktop-конфиг (`gpu,gles,decorations`) ≤ 10,00 MiB,
  сборка со всеми фичами накрыта потолком 12,00 MiB (замерено 11,20 —
  `accessibility` стоит +2,5 MiB и не режется фичами). Стоимость
  `decorations` (+0,44) и `gles` (+0,49) вынесена в отдельные измеренные
  строки [PERFORMANCE](docs/PERFORMANCE.md); `scripts/ci/size-report.sh`
  гейтит все четыре конфигурации.

## [2.0.0-alpha.2] - 2026-11-18

### Changed

- Introduce SemVer versioning, VERSION and release tooling.

