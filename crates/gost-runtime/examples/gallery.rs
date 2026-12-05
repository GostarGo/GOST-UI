//! Visual validation: one screen holding every widget the catalog ships.
//!
//! The rest of the test suite measures pixels, counters and node counts. Those
//! cannot tell you that a control *looks* wrong — overlapping text, a border
//! drawn outside its box, a gradient pointing at the floor. This example
//! renders the whole catalog to a PNG so a human (or an agent that can see
//! images) can check it.
//!
//!     cargo run -p gost-runtime --example gallery -- target/gallery.png
//!
//! Everything is laid out at phone width with the dark theme, which is what
//! the framework targets first.

use std::error::Error;

use gost_core::{Element, Size, Theme};
use gost_runtime::UiRuntime;
use gost_widgets::{
    AppBar, Badge, BottomNav, Button, Checkbox, Column, DataGrid, GridColumn, Icon, IconButton,
    IconKind, List, ListRow, Matrix, NavItem, NavKind, ProgressBar, Radio, Row, SectionLabel,
    Segmented, SizedBox, Slider, SortDirection, Spinner, Text, TextField, Toast, Toggle, Widget,
};

const WIDTH: f32 = 420.0;
const HEIGHT: f32 = 1500.0;

fn section(title: &str, body: Element, theme: &Theme) -> Element {
    Column::new()
        .width_full()
        .gap(8.0)
        .child(SectionLabel::new(title))
        .child(body)
        .build(theme)
}

fn row(items: Vec<Element>) -> Row {
    let mut row = Row::new().gap(8.0).width_full();
    for item in items {
        row = row.child(item);
    }
    row
}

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
        .height(HEIGHT)
        .background(gost_core::ColorToken::Bg)
        .padding_xy(12.0, 16.0)
        .gap(16.0)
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
                .gap(8.0)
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
                .gap(8.0)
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
                .gap(8.0)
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
                .gap(16.0)
                .child(matrix)
                .child(
                    Column::new()
                        .gap(4.0)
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

fn main() -> Result<(), Box<dyn Error>> {
    let path = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "target/gallery.png".to_owned());
    let theme = Theme::dark();
    let mut runtime = UiRuntime::new(Size::new(WIDTH, HEIGHT), theme.clone());
    runtime.prepare(screen(&theme))?;
    runtime.paint_cpu()?;
    runtime.snapshot(&path)?;
    println!("gallery: {path}");
    Ok(())
}
