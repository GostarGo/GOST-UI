//! Visual validation, second screen: the parts the catalog gallery cannot
//! show, in the LIGHT theme.
//!
//! `gallery` covers the controls at phone width on dark. This one covers what
//! a screen reader user and a desktop user see that the first one does not:
//! tabs with a mounted panel, a modal dialog, a scrolling viewport, a focus
//! ring on a real control, and the same widgets rendered in light colours —
//! where a hardcoded dark colour shows up immediately.
//!
//!     cargo run -p gost-runtime --example gallery_light -- target/light.png

use std::error::Error;

use gost_core::{Element, Size, Theme};
use gost_runtime::UiRuntime;
use gost_widgets::{
    AppBar, Badge, Button, Card, Checkbox, Column, Dialog, ListRow, Radio, ScrollView,
    SectionLabel, Segmented, Spinner, Stack, Tabs, Text, TextField, Toggle, Widget,
};

const WIDTH: f32 = 420.0;
const HEIGHT: f32 = 1100.0;

fn section(title: &str, body: Element, theme: &Theme) -> Element {
    Column::new()
        .width_full()
        .gap(8.0)
        .child(SectionLabel::new(title))
        .child(body)
        .build(theme)
}

fn screen(theme: &Theme) -> Element {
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
        .height(HEIGHT)
        .background(gost_core::ColorToken::Bg)
        .padding_xy(12.0, 16.0)
        .gap(16.0)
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
                .gap(8.0)
                .child(
                    Segmented::new()
                        .option("a", "Первый")
                        .option("b", "Второй")
                        .value("a")
                        .build(theme),
                )
                .child(
                    gost_widgets::Row::new()
                        .gap(10.0)
                        .child(Toggle::new("Флаг").checked(true).build(theme))
                        .child(Checkbox::new("Галка").build(theme))
                        .child(Radio::new("Радио").selected(true).build(theme))
                        .build(theme),
                )
                .child(TextField::new("Поле ввода").build(theme))
                .child(
                    gost_widgets::Row::new()
                        .gap(10.0)
                        .child(Spinner::new(18.0).build(theme))
                        .child(Badge::new("Бейдж").build(theme))
                        .child(gost_widgets::ProgressBar::new(0.35).build(theme))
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

fn main() -> Result<(), Box<dyn Error>> {
    let path = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "target/gallery_light.png".to_owned());
    let theme = Theme::light();
    let mut runtime = UiRuntime::new(Size::new(WIDTH, HEIGHT), theme.clone());
    runtime.prepare(screen(&theme))?;
    runtime.paint_cpu()?;
    runtime.snapshot(&path)?;
    println!("gallery_light: {path}");
    Ok(())
}
