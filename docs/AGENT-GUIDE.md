# Как агенту собирать интерфейс в GOST UI 2.0

Цель: экран собирается **без CSS** и без «угадывания». Агент использует
каталог виджетов, типизированные пропсы и snapshot-проверку.

## 1. Правила

1. Никаких CSS-файлов, классов, селекторов — их нет в 2.0.
2. Не писать layout вручную: только Row/Column/Stack/Grid/ScrollView.
3. Стиль — пропсы; цвета — токены темы (`ColorToken`), не hex.
4. Каждый интерактивный элемент: `on_click`/`on_change`, роль, фокус.
5. После сборки — `snapshot` (PNG + layout JSON), затем правки.
6. Не добавлять новый виджет, если есть готовый в каталоге.

## 2. Рабочий цикл

```text
1. Прочитать задачу и макет.
2. Выбрать страницу из examples/ и структуру:
   Page → AppBar → контент (Column) → nav/overlays.
3. Собрать дерево виджетов, тексты — заглушки.
4. cargo run --example <page> --snapshot
5. Посмотреть PNG + JSON rect'ов; поправить gap/padding/размеры.
6. Добавить интерактивность (State + on_click).
7. cargo test (layout/snapshot).
```

## 3. Каркас экрана

```rust
fn page(state: &State<AppState>) -> impl Widget {
    Page::new()
        .with_nav(true)
        .child(AppBar::new("GOST Demo")
            .status("ВКЛЮЧЕНО", Tone::Success))
        .child(
            Column::new()
                .gap(12.0)
                .padding(EdgeInsets::all(16.0))
                .child(Text::new("Группы").size(26.0).weight(Weight::Bold))
                .child(SearchField::new("Поиск групп"))
                .child(List::new(state.groups())
                    .key(|group| group.id)
                    .row(|group| ListRow::new(group.title.clone())
                        .subtitle(group.subtitle.clone())
                        .selected(group.selected)))
        )
}
```

## 4. Частые паттерны

### Таблица (DataGrid)
Виртуализированная таблица: окно строк, колонки с долями ширины, сортировка
и выбор. Данные — `Rc<Vec<T>>`, грид никогда их не двигает: сортировка —
перестановка индексов.

```rust
DataGrid::new(data, 40.0)
    .column(GridColumn::new("name", "Имя", 2.0, |r: &Row| r.name.clone())
        .sort_by_text(|r| r.name.clone()))
    .column(GridColumn::new("value", "Значение", 1.0, |r: &Row| r.value.to_string())
        .sort_by_number(|r| r.value))
    .selected(state.selected.get())
    .on_select(state.select)
    .on_sort(state.resort)
```

Числовая колонка обязана объявить `sort_by_number`: сортировка по строке
ячейки даёт "999" > "2000". Клик по строке отдаёт её data index (identity),
не позицию на экране.

### Вкладки (Tabs)
Полоска заголовков + панель активного. Один таб-стоп, стрелки двигают
активный, клики выбирают; неактивные панели размонтированы:

```rust
Tabs::new()
    .tab("about", "О программе", about_page())
    .tab("license", "Лицензия", license_page())
    .active(state.tab.get())
    .on_change(state.set_tab)
```

### Переключатель вида (Segmented)
Один вариант из N, взаимно исключающие; один таб-стоп, стрелки двигают
выбор и зовут `on_change` на каждый шаг:

```rust
Segmented::new()
    .option("list", "Список")
    .option("grid", "Сетка")
    .value(state.view.get())
    .on_change(state.set_view)
```

`id` уникальны — `on_change` получает именно их, не индекс. Не строить
Row из N кнопок-переключателей: сегменты равной ширины и общая клавиатура —
это работа контрола.

### Список
`List::new(items).key(...).row(...)`; не создавать `Column` из 1000
`ListRow`. Честно о нынешнем состоянии: `List` пока НЕ виртуализирует — все
строки строятся и входят в дерево (виртуализация — пункт P3/DataGrid, в
работе). Для сценариев с тысячами строк это известная цена, а не скрытая
оптимизация.

### Форма
```rust
Column::new().gap(12.0)
    .child(TextField::new("Имя").value(state.name.get()).on_change(state.set_name)
        .validate(|v| v.is_empty().then(|| "Обязательное поле".to_owned())))
    .child(TextField::new("Логин").value(state.login.get())
        .error(state.login_taken.get().then_some("Такой логин занят")))
    .child(Toggle::new("Согласен").checked(state.agree.get()))
    .child(Button::primary("Сохранить").disabled(!state.valid()))
```

Валидация **декларативна**: `validate` — функция только от значения, поэтому
одинаковый ввод всегда даёт одинаковую картинку, и ошибку можно проверить
тестом без прогона ввода. `.error(...)` сильнее валидатора: ответ сервера
конкретнее локального правила. Невалидное поле остаётся красным и в фокусе —
иначе ошибка выглядит как обычное активное поле.

### Сдвиг и масштаб без перелейаута
`Element::translate(dx, dy)` двигает узел и его поддерево **на этапе
рисования**; `Element::scale(factor)` — масштабирует относительно угла узла
после сдвига. Layout не пересчитывается, а сцена, hit-test и прямоугольники
доступности считают через **один** `gost_core::PaintTransform`, поэтому
«нарисовано в одном месте, нажимается в другом» исключено по построению.
Кегль, радиусы, рамки и тени масштабируются вместе с рамкой.

Годится для выезжающих панелей, тостов, «нажми и рассмотри». Два правила
композиции, оба проверены тестами: сдвиг внутри масштаба **сам
масштабируется** (5 px внутри 2x двигают на 10), масштаб идёт **об углу
узла**, а не о начале координат. Неположительный коэффициент игнорируется.

### Модалка
```rust
Dialog::new("Импорт").open(state.import_open.get())
    .child(SearchField::new("Ссылка"))
    .action(Button::ghost("Отмена").on_click(state.close_import))
```

### Навигация
`BottomNav::new(items).active(state.page.get()).on_select(state.set_page)`.

## 5. Что делать, если виджета нет

1. Проверить [WIDGETS](WIDGETS.md) и `examples/`.
2. Собрать из базовых: `Column`/`Row`/`Card`/`Text`/`Button`.
3. Только если повторяется 2+ раза — предложить новый виджет с:
   - пропсами, состоянием, ролью;
   - тестом и snapshot;
   - записью в каталоге.

### Посмотреть глазами

```bash
cargo run -p gost-runtime --example gallery -- target/gallery.png
cargo run -p gost-runtime --example gallery_light -- target/light.png
```

Две галереи: тёмная — весь каталог на телефонной ширине, светлая — вкладки,
диалог-оверлей, прокрутка и те же контролы на светлой теме. Счётчики и
пиксельные диффы не ловят «выглядит неправильно»: вкладка с полной рамкой,
Radio с галочкой вместо точки и разъехавшиеся колонки таблицы были найдены
именно так.

| Тёмная тема | Светлая тема |
|---|---|
| ![тёмная](visual/gallery-dark.png) | ![светлая](visual/gallery-light.png) |

**Глаза нужны, но их вывод надо проверять измерением.** На превью 420 px
мелкий текст обманывает: кружок Toggle показался слева при `checked=true`
(на деле справа, 114–133 px внутри трека 93–136), а акцентный текст
выбранной строки — серым (на деле `Color { r: 197, g: 161, b: 255 }`). Оба
«дефекта» оказались оптической ошибкой. Поэтому: увидел проблему — достань
координаты или цвет из сцены (как в `probe`-тестах выше) и только потом
правь.

## 6. Проверки перед сдачей

- [ ] нет CSS/классов;
- [ ] нет absolute-позиций, кроме overlay/sheet/dialog;
- [ ] все тексты из задачи, без «TODO»;
- [ ] фокус с клавиатуры проходит по форме;
- [ ] snapshot на 360×640, 412×892, 480×960;
- [ ] `cargo test` зелёный;
- [ ] idle: нет кадров после 1 с.

## 7. Ошибки, которые агент допускал в 0.5

| Ошибка | Как избежать в 2.0 |
|---|---|
| CSS-селектор не сработал | CSS нет; пропущенный пропс — ошибка компиляции |
| `space-y` не поддержан | только `Column::gap` |
| `dark:` вариант | `Theme::dark()` |
| размеры наугад | snapshot + JSON rect'ов |
| absolute вместо layout | Row/Column/Grid, absolute только overlay |
| забыл hover/focus | контролы рисуют состояния сами |
