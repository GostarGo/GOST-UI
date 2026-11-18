# Внешний CSS (opt-in)

GOST UI 2.0 остаётся widget-first: типизированные пропсы — основной способ
стилизации. Для быстрых правок без пересборки добавлен **ограниченный**
внешний CSS-слой в отдельном крейте `gost-css`.

Он не является браузерным CSS-движком и не поддерживает Tailwind/DaisyUI.

## Запуск

```rust
let sheet = gost_css::parse_lenient(css)?;
let root = gost_html::render_html_at(html, Some(&sheet), width);
```

Стили применяются к дереву `Element` после его сборки, до layout.

## Поддерживаемые селекторы

- `tag` — например `connection-hero`, `nav`, `text-field`;
- `.class` — элемент должен иметь класс (`Element::class("accent")`);
- `tag.class`.

Специфичность: class = 10, tag = 1; при равенстве побеждает более позднее правило.
Наследования, `:hover`, комбинаторов (` `, `>`, `+`, `~`), `@media`,
`@container`, CSS-переменных и `calc()` нет.

## Поддерживаемые свойства

| Группа | Свойства |
|---|---|
| Layout | `display: none/flex/grid`, `flex-direction`, `align-items`, `justify-content`, `gap` |
| Box | `padding`, `padding-*`, `margin`, `width/height`, `min-*`, `max-*` |
| Цвет | `background`, `background-color`, `color` |
| Форма | `border-radius`, `border`, `border-width`, `border-color` |
| Текст | `font-size`, `font-weight`, `text-align` |
| Эффекты | `opacity`, `box-shadow` (x y blur color) |

Длины: `px`, `%`, `auto`; цвета: `#rgb`, `#rrggbb`, `#rrggbbaa`,
`rgb()`, `rgba()`, базовые имена.

## Ограничения

- нет hot reload (файл читается при старте);
- нет каскада от родителей/наследования;
- нет градиентов и `backdrop-filter` через CSS;
- ошибки селекторов/значений возвращаются как `String`, неизвестные свойства игнорируются;
- CSS может изменить layout и сломать адаптивность — ответственность на авторе стилей.

## Пример

Пример: внешний CSS переопределяет фон hero, скругления и nav.
