# План GOST UI 2.0

Дата: 2026-11-16. Обновлено: 2026-11-27.

Статус: **реализовано и измерено**, текущий выпуск `2.0.0-alpha.3`. Разделы
ниже — первоначальный план и остаются как есть; фактическое состояние пунктов
и приёмок ведётся в [ROADMAP](ROADMAP.md), а решения — в [DECISIONS](DECISIONS.md).
Где цель не достигнута, там это сказано числом, а не умолчанием.

## 1. Зачем переписывать

GOST UI 0.5 доказал:
- CPU-рендер на tiny-skia даёт 3 МБ бинарник и ~18 МБ RSS;
- partial redraw 0,1–0,2 мс против 5–6 мс полного кадра;
- event-driven цикл — 0% CPU в простое;
- flex/grid на Taffy, шрифты, доступность и платформы работают.

Но выявил предел:
- **CSS-профиль** (узкие селекторы, без combinators/`:where`/`space-y`)
  несовместим с Tailwind/DaisyUI;
- **агент (и человек) не может вслепую писать CSS**: ошибки не фатальны,
  нет визуальной обратной связи, каскад непредсказуем;
- **GPU-путь** был композитором/ограниченным (нет картинок, градиентов,
  transform), а не полноценным рендером;
- API из классов строк не даёт compile-time проверок.

Вывод: 2.0 — **виджет-ориентированный API**, GPU-рендер как основной,
CPU — fallback. CSS-совместимость не является целью.

## 2. Цели

1. **Widget-first**: экран собирается из типизированных виджетов и пропсов;
   ошибка вёрстки — ошибка компиляции, а не «молча без стиля».
2. **GPU по умолчанию** там, где он есть: wgpu, Metal/Vulkan/DX12/GLES;
   CPU-fallback whole-frame без readback.
3. **Лёгкость**: GPU-бинарник ≤ 7 МБ, CPU ≤ 4 МБ; RSS GPU ≤ 35 МБ,
   CPU ≤ 25 МБ на 1×.
4. **60 FPS UI**: полный GPU-кадр ≤ 2 мс на эталонной сцене;
   CPU partial ≤ 1 мс.
5. **Кроссплатформенность**: Windows/macOS/Linux/Android/iOS/Web/POS.
6. **Доступность**: AccessKit (native) и ARIA (web) из коробки.
7. **Предсказуемость для агента**: каталог компонентов, layout dump,
   snapshot-тесты, строгие ошибки.

Состояние целей на `2.0.0-alpha.3` (все числа — из `scripts/ci/size-report.sh`
и `example perf`, Linux x86_64):

| Цель | План | Факт | Итог |
|---|---|---|---|
| CPU-бинарник | ≤ 4 МБ | 5.54 MiB (с шейпингом), база без него была 4.87 | **не выполнена**, бюджет поднят по замеру до 5.60 (ADR-027) |
| GPU-бинарник | ≤ 7 МБ | 8.99 MiB | **не выполнена**; 1.6 MiB из этого — данные шрифтов, подсет дал бы −1.19 MiB ценой ~700 глифов (ADR-027, решение не принято) |
| CPU partial paint | ≤ 1 мс | 0.217 мс на 2000 строк | выполнена |
| GPU-кадр 480×720 ≤ 2 мс | ≤ 2 мс | не измерялся: доступен только llvmpipe | **не проверена** |
| RSS GPU ≤ 35 МБ, CPU ≤ 25 МБ (1×) | — | измерен 46 МБ на сценарии 10 000 строк, а не на 1× idle | **не проверена по требуемому сценарию** |
| Кроссплатформенность | 7 целей | компиляция под Linux/macOS/Windows/Android/iOS; Web и POS нет | частично |
| Доступность | AccessKit + ARIA | AccessKit есть, ARIA web нет, AT не проверялся | частично |
| Предсказуемость | dump, snapshot, строгие ошибки | layout JSON, PNG-snapshot, паритет-корпус, `-D warnings` | выполнена |

## 3. Non-goals (сознательно не делаем)

- CSS-парсер, селекторы, каскад, CSS hot reload;
- совместимость с Tailwind/DaisyUI/веб-CSS;
- HTML/DOM-эмуляция и WebView;
- 3D, видео, WebGL-спецэффекты в v2.0;
- полноценный редактор/дизайнер (только инспектор и snapshot);
- собственный язык бизнес-логики (это уровень приложения).

## 4. Ключевые решения (кратко)

| Решение | Выбор |
|---|---|
| Стили | типизированные пропсы + токены темы, без CSS |
| Layout | Taffy (flex/grid), обёртки Row/Column/Grid/Stack |
| GPU | один бэкенд `wgpu`, backend-features по платформе |
| CPU | tiny-skia, fallback и POS/embedded default |
| Текст | HarfBuzz-шейпинг (swash) + glyph atlas |
| Состояние | `State<T>` + перестройка грязных поддеревьев |
| Платформы | winit 0.30, wgpu surface, Android/iOS; web — Canvas 2D сначала |
| Тесты | unit + layout JSON + PNG snapshots |

Подробно: [DECISIONS](DECISIONS.md).

## 5. Этапы

### P0 — каркас + GPU baseline (3 недели)
- workspace и крейты ([CRATES](CRATES.md));
- `gost-core`: дерево, типизированный стиль, Taffy, события;
- `Row/Column/Stack/Text/Button/Card`;
- **`gost-render-gpu` на wgpu с первого дня**: surface, rounded rect, текст,
  выбор backend по платформе;
- CPU-рендер (tiny-skia) — для snapshot и fallback;
- snapshot PNG + layout JSON;
- приёмка: экран «карточка + кнопка» на GPU, тест раскладки, CPU-fallback
  рисует тот же кадр.

### P1 — layout, контролы, GPU-примитивы (3–4 недели)
- flex/grid пропсы (`gap`, `align`, `justify`, `grow`), ScrollView;
- TextField, Toggle, Checkbox, Radio, Slider, Segmented;
- List/ListRow, AppBar, BottomNav, Tabs, Dialog, Toast;
- тема light/dark токенами;
- GPU: линейные/радиальные градиенты, images, box-shadow, translate/scale;
- приёмка: интерактивный демо-экран на GPU, 60 FPS.

### P2 — GPU production (4–6 недель)
- батчи, glyph atlas, damage/scissor, persistent target;
- CPU whole-frame fallback для неподдержанных эффектов;
- выбор backend по платформе, замеры RSS;
- приёмка: GPU-кадр ≤ 2 мс, паритет CPU/GPU, бинарник ≤ 7 МБ.

### P3 — состояние и формы (3 недели)
- `State<T>`, `bind`, dirty-subtree rebuild;
- валидация, фокус-порядок, клавиатура, IME;
- DataGrid v1 (виртуализация строк);
- приёмка: форма с табличной частью.

### P4 — текст и доступность (4 недели)
- HarfBuzz/swash, лигатуры, bidi, emoji (цветной — позже);
- AccessKit native, ARIA web;
- приёмка: CJK/арабский, screen reader видит роли.

### P5 — мобильные и POS (6–10 недель)
- Android (winit + wgpu), iOS (Metal);
- POS: Linux fbdev/DRM + GLES/CPU, киоск, сканер ШК;
- приёмка: сборка под 4 цели, RSS в бюджете.

## 6. Критерии успеха 2.0

- демо-экран собирается **без единой строки CSS**;
- агент делает экран за 1 итерацию: собрал → snapshot → поправил;
- GPU-кадр 480×720 ≤ 2 мс, CPU partial ≤ 1 мс;
- бинарник GPU ≤ 7 МБ, CPU ≤ 4 МБ; RSS 1× ≤ 35/25 МБ;
- нет idle-кадров; 0% CPU в простое;
- доступность: фокус, роли, AccessKit;
- тесты: ≥150 unit + snapshot-тесты на 3 размера.

## 7. Риски

| Риск | Митигация |
|---|---|
| wgpu + naga вес | feature-флаги backend'ов, LTO/strip, CPU default на POS |
| Шейпинг текста сложен | swash/harfrust, fallback ab_glyph на старте |
| Реактивность усложняет API | начать с retained + явный `State`, без полного diff |
| Мобильный IME | ранний spike Android до P4 |
| Агент снова начнёт «писать CSS» | CSS отсутствует; только каталог виджетов и snapshot |

## 8. Что дальше

1. Утвердить этот план и [DECISIONS](DECISIONS.md).
2. Создать workspace-скелет (P0) с одним demo-экраном.
3. Настроить CI: fmt/clippy/test/snapshot.
