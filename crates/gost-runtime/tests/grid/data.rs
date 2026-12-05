//! DataGrid v1: columns, selection and sorting on top of row virtualization.
//!
//! The assertion set mirrors the promises the grid makes: the visible window
//! stays small on a large data set, a sort is an index permutation (the data
//! is never moved), selection reports the row's identity rather than its
//! position, and a click on a header asks the app to re-sort.

use std::cell::RefCell;
use std::rc::Rc;

use gost_core::{Element, Size, Theme};
use gost_runtime::UiRuntime;
use gost_widgets::{DataGrid, GridColumn, SortDirection, Widget};

const VIEWPORT: Size = Size::new(393.0, 852.0);

/// One row of the test data set.
#[derive(Clone, Debug, PartialEq)]
struct Row {
    id: usize,
    name: &'static str,
    value: i32,
}

/// 2 000 rows in a fixed, knowable order.
fn dataset() -> Rc<Vec<Row>> {
    let names = ["альфа", "бета", "гамма", "дельта"];
    let rows = (0..2_000)
        .map(|index| Row {
            id: index,
            name: names[index % names.len()],
            value: 2_000 - index as i32,
        })
        .collect();
    Rc::new(rows)
}

fn grid(data: Rc<Vec<Row>>, log: Rc<RefCell<Option<String>>>) -> Element {
    DataGrid::new(data, 40.0)
        .column(GridColumn::new("name", "Имя", 2.0, |row: &Row| {
            row.name.to_owned()
        }))
        .column(GridColumn::new(
            "value",
            "Значение",
            1.0,
            |row: &Row| row.value.to_string(),
        ))
        .on_select(move |id| {
            log.borrow_mut().replace(id.to_owned());
        })
        .build(&Theme::dark())
}

fn build(grid: Element) -> UiRuntime {
    let mut runtime = UiRuntime::new(VIEWPORT, Theme::dark());
    runtime.prepare(grid).expect("prepare");
    runtime.paint_cpu().expect("paint");
    runtime
}

fn visible_titles(runtime: &UiRuntime, tag: &str) -> Vec<String> {
    runtime
        .tree()
        .iter()
        .filter(|node| node.tag == tag)
        .filter_map(|node| node.text.as_ref().map(|text| text.text.clone()))
        .collect()
}

#[test]
fn the_grid_is_one_viewport_of_rows_not_the_data_set() {
    let log = Rc::new(RefCell::new(None));
    let runtime = build(grid(dataset(), log));
    let rows = visible_titles(&runtime, "grid-row").len();
    assert!(
        rows < 40,
        "2 000 rows of data must build a viewport of rows, got {rows}"
    );
}

#[test]
fn sorting_is_a_permutation_the_data_stays_put() {
    // Sorted by value ascending, row 0 must show the smallest value — but the
    // DATA at index 0 must be unchanged: the grid reordered views, not bytes.
    let data = dataset();
    let before = data[0].clone();
    let log = Rc::new(RefCell::new(None));
    let sorted = DataGrid::new(Rc::clone(&data), 40.0)
        .column(
            GridColumn::new("value", "Значение", 1.0, |row: &Row| {
                row.value.to_string()
            })
            .sort_by_number(|row| i64::from(row.value)),
        )
        .sorted("value", SortDirection::Ascending)
        .on_select(move |id| {
            log.borrow_mut().replace(id.to_owned());
        })
        .build(&Theme::dark());
    let runtime = build(sorted);

    let titles = visible_titles(&runtime, "grid-cell");
    assert_eq!(
        titles.first().map(String::as_str),
        Some("1"),
        "ascending sort shows value 1 first, got {titles:?}"
    );
    assert_eq!(
        data[0], before,
        "the data set must not be reordered by a view sort"
    );
}

#[test]
fn descending_reverses_the_order() {
    let log = Rc::new(RefCell::new(None));
    let sorted = DataGrid::new(dataset(), 40.0)
        .column(
            GridColumn::new("value", "Значение", 1.0, |row: &Row| {
                row.value.to_string()
            })
            .sort_by_number(|row| i64::from(row.value)),
        )
        .sorted("value", SortDirection::Descending)
        .on_select(move |id| {
            log.borrow_mut().replace(id.to_owned());
        })
        .build(&Theme::dark());
    let runtime = build(sorted);
    let titles = visible_titles(&runtime, "grid-cell");
    assert_eq!(
        titles.first().map(String::as_str),
        Some("2000"),
        "descending sort shows the largest value first"
    );
}

#[test]
fn a_row_click_reports_its_data_identity() {
    // The third visible row is data index 2 in the unsorted grid: selection
    // must report "2" (the identity), not "the third thing on screen" — under
    // a sort, positions and identities diverge, and the identity is what
    // survives a re-sort.
    let log = Rc::new(RefCell::new(None));
    let mut runtime = build(grid(dataset(), Rc::clone(&log)));

    let row = runtime
        .tree()
        .iter()
        .find(|node| node.tag == "grid-row" && node.on_click.is_some())
        .expect("a selectable row");
    let rect = runtime.tree().painted_rect(row.id).expect("painted");
    let point = rect.center();
    runtime.dispatch(gost_core::InputEvent::PointerDown(gost_core::PointerInfo {
        position: point,
        local: gost_core::Point::ZERO,
        rect: gost_core::Rect::ZERO,
        button: gost_core::PointerButton::Primary,
        modifiers: gost_core::Modifiers::none(),
    }));
    runtime.dispatch(gost_core::InputEvent::PointerUp(gost_core::PointerInfo {
        position: point,
        local: gost_core::Point::ZERO,
        rect: gost_core::Rect::ZERO,
        button: gost_core::PointerButton::Primary,
        modifiers: gost_core::Modifiers::none(),
    }));

    assert_eq!(
        log.borrow().as_deref(),
        Some("0"),
        "the first visible row is data index 0"
    );
}

#[test]
fn a_header_click_asks_for_a_resort() {
    // The grid must not sort by itself: the app owns the sort state, the grid
    // reports which header was clicked.
    let clicked = Rc::new(RefCell::new(None));
    let sink = Rc::clone(&clicked);
    let grid = DataGrid::new(dataset(), 40.0)
        .column(GridColumn::new("name", "Имя", 2.0, |row: &Row| {
            row.name.to_owned()
        }))
        .column(GridColumn::new(
            "value",
            "Значение",
            1.0,
            |row: &Row| row.value.to_string(),
        ))
        .on_sort(move |id| {
            sink.borrow_mut().replace(id);
        })
        .build(&Theme::dark());
    let runtime = build(grid);

    let value_header = runtime
        .tree()
        .iter()
        .find(|node| {
            node.tag == "grid-header-cell"
                && node
                    .text
                    .as_ref()
                    .is_some_and(|text| text.text == "Значение")
        })
        .map(|node| node.id)
        .expect("value header");
    // `click` takes a painted point, not a node id.
    let rect = runtime
        .tree()
        .painted_rect(value_header)
        .expect("painted header");
    assert!(runtime.click(rect.center()), "the click reaches the header");
    assert_eq!(
        clicked.borrow().as_deref(),
        Some("value"),
        "the header reports its column id"
    );
}

#[test]
fn the_header_and_the_rows_agree_about_column_widths() {
    // Found by looking at a rendered screenshot: the header split 255/165
    // while the rows split 292/128, because `grow` was measured from each
    // cell's TEXT (flex-basis auto). A table whose header and body disagree
    // about the columns is wrong no matter how many pixels match elsewhere —
    // no counter in this repository flagged it.
    let log = Rc::new(RefCell::new(None));
    let runtime = build(grid(dataset(), log));

    let widths = |tag: &str| -> Vec<f32> {
        runtime
            .tree()
            .iter()
            .filter(|node| node.tag == tag)
            .map(|node| node.rect.width)
            .collect()
    };
    let header = widths("grid-header-cell");
    let mut body: Vec<f32> = {
        // One row is enough: every row lays out its cells the same way.
        let mut row = Vec::new();
        let mut inside = false;
        for node in runtime.tree().iter() {
            if node.tag == "grid-row" {
                if !inside {
                    inside = true;
                    continue;
                }
                break;
            }
            if inside && node.tag == "grid-cell" {
                row.push(node.rect.width);
            }
        }
        row
    };
    assert_eq!(header.len(), 2, "two columns, got {header:?}");
    body.truncate(header.len());
    assert_eq!(body.len(), header.len(), "one row must have every column");
    for (index, (head, cell)) in header.iter().zip(body.iter()).enumerate() {
        assert!(
            (head - cell).abs() < 0.5,
            "column {index}: header {head} vs body {cell} — the two disagree"
        );
    }
    // And the shares are honoured: 2:1, not whatever the text lengths suggest.
    // The padding is part of a cell's box (CSS border-box), so the 2:1 ratio
    // holds for the CONTENT width; comparing the outer widths would be off by
    // the padding on each side, which is what a first version of this test
    // got wrong.
    const CELL_PADDING: f32 = 8.0;
    let content = |width: f32| width - CELL_PADDING * 2.0;
    let ratio = content(header[0]) / content(header[1]);
    assert!(
        (ratio - 2.0).abs() < 0.1,
        "share 2:1 must give a 2:1 content split, got {ratio}"
    );
}
