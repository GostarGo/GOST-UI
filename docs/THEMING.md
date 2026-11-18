# Темизация GOST UI 2.0

## 1. Никакого CSS

Тема — Rust-структура с токенами. Виджеты не хранят «цвет #3b5bdb», а берут
`ColorToken`/`Tone`; тема резолвит их при построении.

```rust
#[derive(Clone)]
pub struct Theme {
    pub colors: Colors,
    pub spacing: Spacing,
    pub radius: Radii,
    pub typography: Typography,
}

pub struct Colors {
    pub bg: Color,
    pub surface: Color,
    pub surface_alt: Color,
    pub fg: Color,
    pub muted: Color,
    pub accent: Color,
    pub accent_soft: Color,
    pub success: Color,
    pub warn: Color,
    pub danger: Color,
    pub border: Color,
    pub divider: Color,
}
```

```rust
impl Theme {
    pub fn light() -> Self;
    pub fn dark() -> Self;
}
```

## 2. Токены

| Группа | Токены |
|---|---|
| Цвета | `bg`, `surface`, `surface_alt`, `fg`, `muted`, `accent`, `accent_soft`, `success`, `warn`, `danger`, `border`, `divider` |
| Отступы | `xs=4`, `sm=8`, `md=12`, `lg=16`, `xl=24`, `xxl=32` |
| Радиусы | `sm=8`, `md=12`, `lg=16`, `xl=24`, `full=999` |
| Типографика | `caption=10`, `body=13`, `body_lg=15`, `title=20`, `headline=26`; веса 400/500/600/700 |

Виджет принимает либо токен, либо явный цвет:

```rust
Text::new("Ошибка").color(ColorToken::Danger)
Card::new().background(ColorToken::Surface)
Button::primary("OK") // accent из темы
```

## 3. Варианты контролов

Вместо классов — enum:

```rust
pub enum ButtonVariant { Primary, Secondary, Ghost, Danger }
pub enum Size { Sm, Md, Lg }
pub enum Tone { Neutral, Accent, Success, Warn, Danger }
```

`Button::primary` = `variant(Primary).size(Md)`; `Button::ghost` и т.д.
Вариант определяет цвета/высоту/радиус из темы, но любой пропс можно
переопределить.

## 4. Смена темы

```rust
runtime.set_theme(Theme::dark());
```

- тема хранится в runtime;
- при смене все виджеты перестраиваются (P0 — полный rebuild, P3 — dirty);
- анимация перехода цветов — опционально (P2), через интерполяцию токенов.

## 5. Плотность

`Theme::compact()` уменьшает отступы/высоты контролов для POS/ERP.
Плотность — часть темы, не отдельные классы.

## 6. Кастомизация

- своя `Theme` целиком;
- переопределение отдельных токенов:

```rust
let mut theme = Theme::dark();
theme.colors.accent = Color::rgb(0x7c, 0x8c, 0xff);
```

- виджет-локальные overrides (`Button::primary(...).color(...)`) — исключение,
  не основной путь.

## 7. Доступность

Контраст текста/фона проверяется тестом для light/dark: `fg` на `surface`,
`muted` на `surface`, `accent` на `accent_soft` ≥ 4.5:1 (где применимо).
