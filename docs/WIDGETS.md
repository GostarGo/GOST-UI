# Виджеты и стилевые пропсы

## 1. Принципы API

- Только типизированные пропсы, никаких CSS-классов.
- Логические пиксели (`f32`), масштаб DPI — забота платформы.
- Стиль по умолчанию берётся из темы; пропс переопределяет конкретное поле.
- Контролы имеют варианты (`ButtonVariant`, `Size`, `Tone`) вместо классов.
- Все обработчики — `Fn`/`FnMut`, состояние — через `State<T>`.

```rust
Column::new()
    .gap(12.0)
    .padding(EdgeInsets::all(16.0))
    .child(
        Row::new()
            .between()
            .child(Text::new("Группы").size(26.0).weight(Weight::Bold))
            .child(Button::primary("Импорт").size(Size::Sm).on_click(open_import)),
    )
    .child(
        ListRow::new("Основная")
            .subtitle("Ежедневные задачи")
            .meta("Нидерланды")
            .ping("24 мс")
            .selected(true)
            .on_click(select_group),
    )
```

## 2. Базовые типы

```rust
pub struct EdgeInsets { pub top: f32, pub right: f32, pub bottom: f32, pub left: f32 }
pub enum Align { Start, Center, End, Stretch }
pub enum Justify { Start, Center, End, Between, Around, Evenly }
pub enum Weight { Normal, Medium, Semibold, Bold }
pub enum Size { Sm, Md, Lg }
pub enum Tone { Neutral, Accent, Success, Warn, Danger }
pub struct Radius(pub f32);
pub struct Shadow { pub x: f32, pub y: f32, pub blur: f32, pub spread: f32, pub color: Color }
```

## 3. Layout-виджеты

| Виджет | Пропсы |
|---|---|
| `Row` | `gap`, `padding`, `align`, `justify`, `grow`, `wrap` |
| `Column` | `gap`, `padding`, `align`, `justify`, `wrap` |
| `Stack` | `align`, `padding`, абсолютные дети |
| `Grid` | `columns`, `rows`, `gap`, `padding` |
| `Spacer` | `size`, `grow` |
| `ScrollView` | `axis`, `padding`, `gap` |
| `SizedBox` | `width`, `height` |
| `Page` | `padding`, `with_nav`, `scroll` |

## 4. Текст и иконки

> `max_lines` и `ellipsis` рассчитаны на перенесённый текст: сам перенос по
> ширине в `Column` работает (см. [RENDERING](RENDERING.md) §5), но для CJK,
> RTL и эмодзи границы строк считаются по пробелам — это зона A5.

| Виджет | Пропсы |
|---|---|
| `Text` | `size`, `weight`, `color`, `align`, `line_height`, `max_lines`, `ellipsis`, `transform` |
| `RichText` | несколько `TextSpan` (P2) |
| `Icon` | `ImageSource`/встроенный путь, `size`, `color` (SVG currentColor) |
| `Image` | `source`, `fit`, `radius` |

## 5. Контролы

| Виджет | Варианты/пропсы |
|---|---|
| `Button` | `variant: Primary/Secondary/Ghost/Danger`, `size`, `icon`, `loading`, `disabled`, `on_click` |
| `TextField` | `placeholder`, `value`, `password`, `multiline`, `error`, `on_change` |
| `Toggle` | `checked`, `label`, `on_change` |
| `Checkbox` | `checked`, `label`, `on_change` |
| `RadioGroup` | `options`, `selected`, `on_select` |
| `Segmented` | `options`, `selected`, `on_select` |
| `Slider` | `value`, `min`, `max`, `step`, `on_change` |
| `SearchField` | `placeholder`, `value`, `on_change`, `on_clear` |

## 6. Композитные

| Виджет | Назначение |
|---|---|
| `Card` | поверхность с padding/radius/тенью |
| `List` / `ListRow` | виртуализированный список, иконка/подпись/мета |
| `AppBar` | бренд, статус, действия |
| `BottomNav` | фиксированная навигация |
| `Tabs` | верхние вкладки |
| `Dialog` | модальное окно |
| `BottomSheet` | нижний лист |
| `Toast` | уведомление |
| `ProgressBar` / `Spinner` / `Skeleton` | загрузка |
| `Alert` / `EmptyState` | состояния |
| `Avatar` / `Badge` | идентичность/метки |
| `Accordion` | раскрывающийся блок |
| `DataGrid` | таблица, позже с виртуализацией/редактированием |

Каталог пополняется; каждый виджет обязан иметь:
- типизированные пропсы;
- состояние disabled/selected/checked где применимо;
- роль доступности;
- пример и snapshot-тест.

## 7. Композиция и ключи

```rust
// Реальный API (A1): данные, ключ из данных, строка.
List::rows(&groups, |group| group.id, |group| {
    ListRow::new(group.title).on_click(select(group.id))
})
```

- `List::rows` вешает на строку `WidgetKey`, поэтому перестановка/фильтрация
  `groups` сохраняет фокус и скролл каждой конкретной строки.
- `List::child(...)` без ключа совпадает по позиции: переставили данные —
  переехало и состояние. Для anything sort/filter/pagination — только `rows`.
- Смена виджета на том же месте (другой `tag`) — смена идентичности: состояние
  теряется, и это правило описано в [ARCHITECTURE](ARCHITECTURE.md) §2.

## 8. Тема

См. [THEMING](THEMING.md). Виджеты не хранят цвета: только `ColorToken`/
`Tone`; тема резолвит в `Color` в момент построения.

## 9. Ограничения v2.0

- нет CSS/классов/каскада;
- нет произвольных трансформаций (только translate/scale/rotate после P2);
- нет 3D и видео;
- маски/сложные blur — CPU fallback или после P2.

## 10. Реализовано в MVP

`TextField`, `Toggle`, `Checkbox`, `Radio`, `Slider`, `ListRow`, `AppBar`,
`Toast`, `ProgressBar`, `Spinner`, `Badge`, `IconButton`, `SectionLabel`,
`ScrollView`, `Grid`, `List`, `BottomNav`, `Dialog`, `Icon` — все с типизированными
пропсами и состояниями. Галерея: `--screen gallery --features gallery`

