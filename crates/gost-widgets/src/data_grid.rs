//! DataGrid v1: a virtualized table with column headers, row selection and
//! column sorting.
//!
//! Built on the same virtualization primitive as `List` (ADR-030): only the
//! visible rows exist, no matter how large the data set. The grid adds three
//! things the plain list does not:
//!
//! * **columns** — id, header label, width share, and a cell renderer;
//! * **selection** — one selected row id, view-owned like every other state;
//! * **sorting** — a comparator over column ids, applied *to data indices*:
//!   the grid never reorders the caller's data, it reorders which data index
//!   a row shows. A stable sort keeps equal rows in data order.

use std::rc::Rc;

use gost_core::style::{Align, Justify, TextStyle, Weight};
use gost_core::theme::Theme;
use gost_core::{Element, VirtualSpec};

use crate::Widget;

/// The typed key a column sorts by.
pub type SortKeyFn<T> = Rc<dyn Fn(&T) -> SortKey>;

/// A handler the grid calls with a row id.
pub type RowIdHandler = Rc<dyn Fn(&str)>;

/// Padding inside every cell, header included. One constant so the header and
/// the body cannot disagree about where text starts.
const CELL_PADDING: f32 = 8.0;

/// One column of the grid.
pub struct GridColumn<T> {
    pub(crate) id: &'static str,
    pub(crate) header: String,
    /// Relative width share; a column with share 2 is twice as wide as one
    /// with share 1, within the same row.
    pub(crate) share: f32,
    pub(crate) cell: Rc<dyn Fn(&T) -> String>,
    /// Typed sort key; absent means "display only, not sortable".
    pub(crate) key: Option<SortKeyFn<T>>,
}

impl<T> Clone for GridColumn<T> {
    fn clone(&self) -> Self {
        Self {
            id: self.id,
            header: self.header.clone(),
            share: self.share,
            cell: Rc::clone(&self.cell),
            key: self.key.clone(),
        }
    }
}

impl<T> GridColumn<T> {
    #[must_use]
    pub fn new(
        id: &'static str,
        header: impl Into<String>,
        share: f32,
        cell: impl Fn(&T) -> String + 'static,
    ) -> Self {
        Self {
            id,
            header: header.into(),
            share: share.max(1.0),
            cell: Rc::new(cell),
            key: None,
        }
    }

    /// Sorts by a numeric key while displaying whatever the cell renders.
    #[must_use]
    pub fn sort_by_number(mut self, key: impl Fn(&T) -> i64 + 'static) -> Self {
        self.key = Some(Rc::new(move |row| SortKey::Number(key(row))));
        self
    }

    /// Sorts by a text key while displaying whatever the cell renders.
    #[must_use]
    pub fn sort_by_text(mut self, key: impl Fn(&T) -> String + 'static) -> Self {
        self.key = Some(Rc::new(move |row| SortKey::Text(key(row))));
        self
    }
}

/// A comparable sort key, separate from what the cell displays.
///
/// The first version sorted by the cell's rendered string, and the test caught
/// it immediately: "999" > "2000" lexicographically, so a numeric column
/// sorted wrongly. Display text and sort order are different things — a value
/// can be shown as "1 234 ₽" and still sort as 1234.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum SortKey {
    /// Numbers sort before text, a stable rule for a mixed column.
    Number(i64),
    Text(String),
}

/// Sort direction of the active column.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SortDirection {
    #[default]
    Ascending,
    Descending,
}

impl SortDirection {
    /// The direction after one more click on the same header.
    #[must_use]
    pub fn flipped(self) -> Self {
        match self {
            Self::Ascending => Self::Descending,
            Self::Descending => Self::Ascending,
        }
    }
}

/// A virtualized table.
///
/// `sort` is `(column id, direction)`; `None` keeps the data order. The grid
/// itself never mutates the data — it reorders which data index a row shows.
pub struct DataGrid<T>
where
    T: Clone + 'static,
{
    data: Rc<Vec<T>>,
    columns: Vec<GridColumn<T>>,
    row_height: f32,
    selected: Option<String>,
    sort: Option<(&'static str, SortDirection)>,
    on_select: Option<RowIdHandler>,
    on_sort: Option<Rc<dyn Fn(&'static str)>>,
}

impl<T> DataGrid<T>
where
    T: Clone + 'static,
{
    /// Builds from a data set. The data is shared, not copied: a rebuild after
    /// a sort does not clone it again.
    #[must_use]
    pub fn new(data: Rc<Vec<T>>, row_height: f32) -> Self {
        Self {
            data,
            columns: Vec::new(),
            row_height: row_height.max(1.0),
            selected: None,
            sort: None,
            on_select: None,
            on_sort: None,
        }
    }

    #[must_use]
    pub fn column(mut self, column: GridColumn<T>) -> Self {
        self.columns.push(column);
        self
    }

    /// The selected row id (a data index as a string), if any.
    #[must_use]
    pub fn selected(mut self, id: impl Into<String>) -> Self {
        self.selected = Some(id.into());
        self
    }

    /// Active sort: column id and direction. `None` keeps the data order.
    #[must_use]
    pub fn sorted(mut self, column: &'static str, direction: SortDirection) -> Self {
        self.sort = Some((column, direction));
        self
    }

    /// A row was clicked. The argument is the row's data index as a string —
    /// the same id [`Self::selected`] takes, so state round-trips cleanly.
    #[must_use]
    pub fn on_select(mut self, handler: impl Fn(&str) + 'static) -> Self {
        self.on_select = Some(Rc::new(handler));
        self
    }

    /// A header was clicked: the app re-sorts by this column. The grid never
    /// keeps its own direction state — that is the app's decision to make on
    /// the next rebuild.
    #[must_use]
    pub fn on_sort(mut self, handler: impl Fn(&'static str) + 'static) -> Self {
        self.on_sort = Some(Rc::new(handler));
        self
    }

    /// The order data indices are shown in, given the active sort.
    ///
    /// Comparing through the column's own renderer keeps the sort definition
    /// in one place: the same string the cell shows is what the header sorts
    /// by, so a display-only column cannot silently sort by something the
    /// user cannot see.
    fn order(&self) -> Vec<usize> {
        let mut order: Vec<usize> = (0..self.data.len()).collect();
        if let Some((column_id, direction)) = self.sort
            && let Some(column) = self.columns.iter().find(|column| column.id == column_id)
            && let Some(key) = &column.key
        {
            order.sort_by(|&a, &b| {
                let (ka, kb) = (key(&self.data[a]), key(&self.data[b]));
                match direction {
                    SortDirection::Ascending => ka.cmp(&kb),
                    SortDirection::Descending => kb.cmp(&ka),
                }
            });
        }
        order
    }
}

impl<T> Widget for DataGrid<T>
where
    T: Clone + 'static,
{
    fn build(&self, theme: &Theme) -> Element {
        let order = Rc::new(self.order());
        let total = self.data.len();
        let row_height = self.row_height;

        // Captured, not borrowed: the row closure outlives `build(&self)`, so
        // everything it touches must be owned — the theme included.
        let theme_colors = theme.colors.clone();
        let type_body = theme.typography.body;
        let type_caption = theme.typography.caption;
        // Header: the same shares as the columns, so a header and its cells
        // line up.
        let mut header = Element::new("grid-header")
            .width_full()
            .row()
            .height(row_height);
        for column in &self.columns {
            let is_active = self.sort.iter().any(|(id, _)| *id == column.id);
            let mut cell = Element::new("grid-header-cell")
                // Basis 0: shares decide alone. Without it the free space is
                // split in proportion to the header TEXT, so a table's header
                // and body end up with different column widths.
                .flex_basis(0.0)
                .grow(column.share)
                .min_width(0.0)
                .height(row_height)
                // Cell padding is not decoration: with none, text touches the
                // column border and the active-column highlight starts where
                // the glyphs do, which reads as a text selection.
                .padding_xy(CELL_PADDING, 0.0)
                .align(Align::Center)
                .justify(Justify::Start)
                .label(column.header.clone())
                .font(
                    TextStyle::new(type_caption)
                        .weight(Weight::Semibold)
                        .color(theme_colors.text),
                );
            if is_active {
                cell = cell.background(theme.colors.inset).radius(theme.radii.sm);
            }
            if let Some(handler) = &self.on_sort {
                // `Rc::clone`, not a borrow: the closure must own its
                // handler, and `build(&self)` cannot promise `'static`.
                let handler = Rc::clone(handler);
                let id = column.id;
                cell = cell.on_click(move || handler(id));
            }
            header = header.child(cell);
        }

        // Rows: virtualized. Row `i` shows `order[i]` from the data set, so a
        // sort is an index permutation — the data itself is never moved.
        let columns = self.columns.clone();
        let selected = self.selected.clone();
        let data = Rc::clone(&self.data);
        let on_select = self.on_select.clone();
        let rows = Element::new("grid-rows")
            .width_full()
            .column()
            .virtual_rows(total, row_height, 0.0, move |row_index| {
                let data_index = order[row_index];
                let item = &data[data_index];
                let id = data_index.to_string();
                let is_selected = selected.as_deref() == Some(id.as_str());
                let mut row = Element::new("grid-row")
                    .width_full()
                    .row()
                    .height(row_height);
                for column in &columns {
                    let cell = Element::new("grid-cell")
                        .flex_basis(0.0)
                        .grow(column.share)
                        .min_width(0.0)
                        .height(row_height)
                        .padding_xy(CELL_PADDING, 0.0)
                        .align(Align::Center)
                        .justify(Justify::Start)
                        .label((column.cell)(item))
                        .font(TextStyle::new(type_body).color(if is_selected {
                            theme_colors.accent
                        } else {
                            theme_colors.text
                        }));
                    row = row.child(cell);
                }
                if let Some(handler) = &on_select {
                    let handler = Rc::clone(handler);
                    row = row.on_click(move || handler(&id));
                }
                if is_selected {
                    row = row.background(theme_colors.inset);
                }
                row
            });

        Element::new("grid")
            .width_full()
            .column()
            .child(header)
            .child(rows)
    }
}

// `VirtualSpec` is re-used through `Element::virtual_rows`; the import above
// exists only so a reader can find the contract from here.
const _: Option<VirtualSpec> = None;
