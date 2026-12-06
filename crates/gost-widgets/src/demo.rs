//! The catalog's own showcase screens.
//!
//! These live in `gost-widgets` because that is the layer that knows what the
//! catalog contains. Two consumers render them: the runtime examples (CPU) and
//! `gost-render-gpu`'s parity example (the same screen through the GPU), which
//! is how a whole-screen comparison exists without the runtime lending its
//! internals to a second backend.
//!
//! They are also a visual test: every defect that "looks wrong but measures
//! fine" in this repository was found by rendering one of these and looking at
//! it — a tab drawn with a full border, a Radio with a check mark instead of a
//! dot, table columns that disagree between the header and the body.

use gost_core::{Element, Theme};

use crate::{
    AppBar, Badge, BottomNav, Button, Card, Checkbox, Column, DataGrid, Dialog, GridColumn, Icon,
    IconButton, IconKind, List, ListRow, Matrix, NavItem, NavKind, ProgressBar, Radio, Row,
    ScrollView, SectionLabel, Segmented, SizedBox, Slider, SortDirection, Spinner, Stack, Tabs,
    Text, TextField, Toast, Toggle, Widget,
};

fn section(title: &str, body: Element, theme: &Theme) -> Element {
    Column::new()
        .width_full()
        .gap(theme.spacing.sm)
        .child(SectionLabel::new(title))
        .child(body)
        .build(theme)
}

fn row(items: Vec<Element>) -> Row {
    // The showcase is what an agent copies, so even a helper with no theme in
    // scope takes its gap from the theme value rather than a literal.
    let gap = Theme::dark().spacing.sm;
    let mut row = Row::new().gap(gap).width_full();
    for item in items {
        row = row.child(item);
    }
    row
}

/// Phone width the showcase is designed for.
pub const WIDTH: f32 = 420.0;
/// Height of the dark showcase.
pub const DARK_HEIGHT: f32 = 1500.0;
/// Height of the light showcase.
pub const LIGHT_HEIGHT: f32 = 1100.0;

fn screen(theme: &Theme) -> Element {
    // A checkerboard matrix stands in for a QR code: 21x21 modules, exactly
    // the size of a version-1 QR, drawn as ONE primitive.
    let mut modules = Vec::with_capacity(21 * 21);
    for y in 0..21 {
        for x in 0..21 {
            let finder = |x: usize, y: usize| {
                let in_block = |x: usize, y: usize| x % 7 < 3 && y % 7 < 3;
                in_block(x, y)
            };
            let border = y == 0 || y == 20 || x == 0 || x == 20;
            modules.push(u8::from(border || finder(x, y) || (x + y) % 3 == 0));
        }
    }
    let matrix = Matrix::new(&modules, 21, 21)
        .scale(4)
        .dark(theme.colors.text)
        .light(theme.colors.bg)
        .quiet(2)
        .size(96.0);

    Column::new()
        .width(WIDTH)
        .height(if theme.is_dark {
            DARK_HEIGHT
        } else {
            LIGHT_HEIGHT
        })
        .background(gost_core::ColorToken::Bg)
        .padding_xy(12.0, 16.0)
        .gap(theme.spacing.lg)
        // Header
        .child(
            AppBar::new("GOST UI · каталог")
                .status("АКТИВНО", gost_core::ColorToken::Success)
                .build(theme),
        )
        // Buttons
        .child(section(
            "Кнопки",
            Column::new()
                .gap(theme.spacing.sm)
                .child(row(vec![
                    Button::primary("Основная").build(theme),
                    Button::new("Обычная").build(theme),
                ]))
                .child(row(vec![
                    IconButton::from_icon(IconKind::Search).build(theme),
                    IconButton::from_icon(IconKind::Download).build(theme),
                    IconButton::from_icon(IconKind::Shield).build(theme),
                ]))
                .build(theme),
            theme,
        ))
        // Selection controls
        .child(section(
            "Выбор",
            Column::new()
                .gap(theme.spacing.sm)
                .child(
                    Segmented::new()
                        .option("list", "Список")
                        .option("grid", "Сетка")
                        .option("map", "Карта")
                        .value("grid")
                        .build(theme),
                )
                .child(row(vec![
                    Toggle::new("Флаг").checked(true).build(theme),
                    Checkbox::new("Галка").checked(true).build(theme),
                ]))
                .child(row(vec![
                    Radio::new("Один").selected(true).build(theme),
                    Radio::new("Два").build(theme),
                ]))
                .child(Slider::new().value(64.0).build(theme))
                .child(TextField::new("Поиск по каталогу").build(theme))
                .build(theme),
            theme,
        ))
        // Feedback
        .child(section(
            "Обратная связь",
            Column::new()
                .gap(theme.spacing.sm)
                .child(row(vec![
                    ProgressBar::new(0.62).build(theme),
                    Spinner::new(20.0).build(theme),
                ]))
                .child(row(vec![
                    Badge::new("Новое").build(theme),
                    Icon::new(IconKind::Ping)
                        .size(20.0, 20.0)
                        .color(theme.colors.accent)
                        .build(theme),
                ]))
                .child(Toast::new("Сохранено").build(theme))
                .build(theme),
            theme,
        ))
        // List
        .child(section(
            "Список",
            List::new()
                .gap(6.0)
                .child(ListRow::new("Строка первая").subtitle("подзаголовок"))
                .child(ListRow::new("Строка вторая").selected(true))
                .child(ListRow::new("Строка третья"))
                .build(theme),
            theme,
        ))
        // Matrix (QR-shaped)
        .child(section(
            "Матрица (QR-форма)",
            Row::new()
                .gap(theme.spacing.lg)
                .child(matrix)
                .child(
                    Column::new()
                        .gap(theme.spacing.xs)
                        .child(Text::new("441 модуль").size(theme.typography.body))
                        .child(
                            Text::new("1 узел вместо 441")
                                .size(theme.typography.caption)
                                .color(gost_core::ColorToken::Dim),
                        ),
                )
                .build(theme),
            theme,
        ))
        // DataGrid
        .child(section(
            "Таблица",
            DataGrid::new(
                std::rc::Rc::new(
                    (0..8)
                        .map(|index| (format!("Строка {index:02}"), index * 7))
                        .collect::<Vec<_>>(),
                ),
                32.0,
            )
            .column(GridColumn::new(
                "name",
                "Имя",
                2.0,
                |row: &(String, i32)| row.0.clone(),
            ))
            .column(
                GridColumn::new("value", "Значение", 1.0, |row: &(String, i32)| {
                    row.1.to_string()
                })
                .sort_by_number(|row| i64::from(row.1)),
            )
            .sorted("value", SortDirection::Descending)
            .selected("3")
            .build(theme),
            theme,
        ))
        // Navigation
        .child(
            BottomNav::new(vec![
                NavItem::new("Группы", Icon::new(IconKind::Grid).build(theme)),
                NavItem::new("Поиск", Icon::new(IconKind::Search).build(theme)),
                NavItem::new("Настройки", Icon::new(IconKind::Briefcase).build(theme)),
            ])
            .active(0)
            .kind(NavKind::Ios)
            .build(theme),
        )
        .child(SizedBox::new(0.0, 8.0).build(theme))
        .build(theme)
}

fn light_screen(theme: &Theme) -> Element {
    let tab_body = Column::new()
        .gap(6.0)
        .padding(gost_core::EdgeInsets::all(10.0))
        .child(Text::new("Панель активного вкладка").size(theme.typography.body))
        .child(
            Text::new("Неактивные размонтированы")
                .size(theme.typography.caption)
                .color(gost_core::ColorToken::Dim),
        )
        .build(theme);

    Column::new()
        .width(WIDTH)
        .height(if theme.is_dark {
            DARK_HEIGHT
        } else {
            LIGHT_HEIGHT
        })
        .background(gost_core::ColorToken::Bg)
        .padding_xy(12.0, 16.0)
        .gap(theme.spacing.lg)
        .child(
            AppBar::new("Светлая тема")
                .status("ПРОВЕРКА", gost_core::ColorToken::Accent)
                .build(theme),
        )
        // Tabs: a strip with the active header plus its mounted panel.
        .child(section(
            "Вкладки",
            Tabs::new()
                .tab("about", "О программе", tab_body.clone())
                .tab(
                    "license",
                    "Лицензия",
                    Text::new("Текст лицензии").build(theme),
                )
                .active("about")
                .build(theme),
            theme,
        ))
        // A scrolling viewport with content taller than the box: the whole
        // point of `ScrollView`, and the one thing a static screenshot can
        // show going wrong (content bleeding outside the clip).
        .child(section(
            "Прокрутка (обрезано по рамке)",
            ScrollView::new()
                .height(120.0)
                .offset(24.0)
                .child({
                    let mut content = Column::new().gap(6.0);
                    for index in 0..12 {
                        content = content.child(
                            ListRow::new(format!("Строка {index:02} в вьюпорте")).build(theme),
                        );
                    }
                    content.build(theme)
                })
                .build(theme),
            theme,
        ))
        // Dialog as an OVERLAY, which is the only way it is used for real: a
        // scrim behind it and the panel centred on top. Laid out in the flow
        // (the first version of this gallery did that) its 80 px shadow covers
        // the neighbouring section, and the reader concludes the framework
        // cannot draw a modal.
        .child(section(
            "Диалог (оверлей)",
            gost_core::Element::new("dialog-area")
                .width_full()
                .height(240.0)
                .child(
                    gost_core::Element::new("dialog-scrim")
                        .absolute()
                        .left(0.0)
                        .right(0.0)
                        .top(0.0)
                        .bottom(0.0)
                        .radius(theme.radii.lg)
                        // A scrim is a DARKENING layer, not the background
                        // colour with alpha: on a light theme that renders as
                        // "slightly beige", and the modal reads as a card that
                        // happens to float.
                        .background(gost_core::Color::rgba(0, 0, 0, 96)),
                )
                .child(
                    gost_core::Element::new("dialog-slot")
                        .absolute()
                        .left(24.0)
                        .top(40.0)
                        .width(372.0)
                        .child(
                            Dialog::new("Удалить элемент?")
                                .subtitle("Это действие нельзя отменить")
                                .child(Text::new("Элемент будет удалён.").build(theme))
                                .action(Button::new("Отмена").build(theme))
                                .action(Button::primary("Удалить").build(theme))
                                .build(theme),
                        ),
                )
                .build(theme),
            theme,
        ))
        // The same controls as `gallery`, now on light: a hardcoded dark colour
        // is impossible to miss here.
        .child(section(
            "Контролы на светлом",
            Column::new()
                .gap(theme.spacing.sm)
                .child(
                    Segmented::new()
                        .option("a", "Первый")
                        .option("b", "Второй")
                        .value("a")
                        .build(theme),
                )
                .child(
                    Row::new()
                        .gap(10.0)
                        .child(Toggle::new("Флаг").checked(true).build(theme))
                        .child(Checkbox::new("Галка").build(theme))
                        .child(Radio::new("Радио").selected(true).build(theme))
                        .build(theme),
                )
                .child(TextField::new("Поле ввода").build(theme))
                .child(
                    Row::new()
                        .gap(10.0)
                        .child(Spinner::new(18.0).build(theme))
                        .child(Badge::new("Бейдж").build(theme))
                        .child(ProgressBar::new(0.35).build(theme))
                        .build(theme),
                )
                .build(theme),
            theme,
        ))
        // Cards and a stack: overlapping layout.
        .child(section(
            "Карточки и стек",
            Stack::new()
                .child(
                    Card::new()
                        .child(Text::new("Карточка поверх стека").build(theme))
                        .build(theme),
                )
                .child(
                    gost_core::Element::new("corner")
                        .absolute()
                        .left(280.0)
                        .top(0.0)
                        .child(Badge::new("угол").build(theme)),
                )
                .build(theme),
            theme,
        ))
        .build(theme)
}

/// Every control the catalog ships, dark theme, phone width.
#[must_use]
pub fn showcase(theme: &Theme) -> Element {
    screen(theme)
}

/// The parts the dark showcase cannot show, in the light theme: tabs with a
/// mounted panel, a modal dialog over a scrim, a scrolling viewport, and the
/// same controls on a surface where a hardcoded dark colour is obvious.
#[must_use]
pub fn showcase_light(theme: &Theme) -> Element {
    light_screen(theme)
}
