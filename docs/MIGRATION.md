# Миграция с GOST UI 0.5

## 1. Что переиспользуем

| Компонент 0.5 | Судьба в 2.0 |
|---|---|
| Taffy (flex/grid) | берём, оборачиваем в Row/Column/Grid |
| tiny-skia CPU-рендер | берём как `gost-render-cpu` |
| damage/partial redraw | берём в Scene/Renderer |
| winit/softbuffer платформа | берём, добавляем wgpu surface |
| доступность (роли/фокус) | берём идеи, переводим на AccessKit |
| kit-компоненты (AppBar, ListRow, PowerButton…) | переписываем на typed props |
| темы light/dark | переводим в `Theme`-токены |
| glyph cache, шрифты | берём, позже HarfBuzz |
| `perf`-подход | берём, добавляем GPU-метрики |

## 2. Что выкидываем

- CSS-парсер и `StyleSheet`;
- классы, селекторы, каскад, `@media/@container`;
- CSS hot reload;
- `Style` с `Length::Calc`/cq-единицами;
- классы `.gost-*` как публичный API (становятся внутренними константами).

## 3. Маппинг CSS → виджеты

| Было (0.5) | Стало (2.0) |
|---|---|
| `.gost-column { gap: 10px }` | `Column::new().gap(10.0)` |
| `.gost-row { gap; align-items:center }` | `Row::new().gap(10.0).align(Align::Center)` |
| `padding: 16px` | `.padding(EdgeInsets::all(16.0))` |
| `width: 100%` | по умолчанию stretch; `.width(Length::Full)` |
| `background-color: #fff` | `.background(ColorToken::Surface)` |
| `border-radius: 14px` | `.radius(Radii::md())` |
| `.gost-title { font-size: 26px; font-weight: 700 }` | `Text::new(...).size(26.0).weight(Weight::Bold)` |
| `.gost-button:hover` | `Button` сам рисует hover/active/focus |
| `:disabled` | `.disabled(true)` |
| `display: none` | не добавлять виджет / `.visible(false)` |
| `position: fixed` | `Overlay`/`Dialog`/`BottomSheet` |
| `z-index` | слои `Overlay`/`Toast` |

## 4. Переписывание демо-экрана

Было: 1400 строк `demo.css` + дерево с классами.

Стало (эскиз):

```rust
fn connection_page(state: &AppState) -> impl Widget {
    Page::new()
        .with_nav(true)
        .child(AppBar::new("GOST Demo")
            .status("ВКЛЮЧЕНО", Tone::Success))
        .child(PowerButton::new()
            .active(state.connected)
            .label(state.status_label())
            .timer(state.session_time())
            .on_click(state.toggle))
        .child(SectionLabel::new("ВЫБРАННАЯ ГРУППА"))
        .child(ListRow::new(state.group.title.clone())
            .subtitle(state.group.subtitle.clone())
            .meta(state.group.country.clone())
            .ping(state.group.ping.clone())
            .selected(true)
            .check(true))
        .child(StatStrip::new(state.traffic()))
        .child(Chain::new(state.chain()))
}
```

Ни одного CSS-класса; тема — `Theme::dark()`.

## 5. Совместимость

- 2.0 **не** читает 0.5-разметку;
- старый проект может остаться на 0.5 (ветка `v0.5`);
- новый клиент пишется на 2.0 с нуля, перенос — вручную по таблице.

## 6. План миграции клиента

1. Зафиксировать дизайн-токены (цвета/отступы/типографика) в `Theme`.
2. Сопоставить классы с виджетами (таблица выше).
3. Переписать экраны сверху вниз: AppBar → контент → nav/overlays.
4. Сравнить snapshot'ы 0.5 и 2.0 на 3 размерах.
5. Удалить CSS и классы после паритета.

## 7. Что нельзя автоматизировать

- каскад/наследование CSS → ручное решение по каждому правилу;
- сложные селекторы (`.a .b`, `:where`) → композиция виджетов;
- media queries → `MediaQuery`/адаптивные виджеты (P1+).
