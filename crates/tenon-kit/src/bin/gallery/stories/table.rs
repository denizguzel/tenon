//! Stories of `tenon_kit::table`.

use std::ops::Range;

use gpui_kit::component::{ActiveTheme as _, h_flex, v_flex};
use gpui_kit::{
    AnyElement, AnyView, App, AppContext as _, Context, Entity, IntoElement, ParentElement as _,
    Render, Styled as _, UniformListScrollHandle, Window, div, px, rems,
};
use tenon_kit::controls::{Segment, Segmented};
use tenon_kit::feedback::EmptyState;
use tenon_kit::foundations::tokens::height;
use tenon_kit::foundations::{Badge, StatusDot, Tone, text};
use tenon_kit::icons::Ph;
use tenon_kit::list::ListRow;
use tenon_kit::menu::{Menu, MenuItem};
use tenon_kit::table::{
    Column, ColumnWidths, DataTable, Fact, FactTable, RowTint, SortState, TableRow, TimingRow,
    TimingTable, VirtualList, timing_share,
};

use super::{Story, specimen, stateless};

pub(crate) fn stories() -> Vec<Story> {
    vec![
        Story {
            id: "table.data-table",
            section: "Table",
            title: "Data table",
            build: |_, cx| -> AnyView { cx.new(|_| DataTableDemo::new()).into() },
        },
        Story {
            id: "table.virtual-list",
            section: "Table",
            title: "Virtual list",
            build: |_, cx| stateless(virtual_list, cx),
        },
        Story {
            id: "table.facts",
            section: "Table",
            title: "Fact table",
            build: |_, cx| stateless(facts, cx),
        },
        Story {
            id: "table.timing",
            section: "Table",
            title: "Timing table",
            build: |_, cx| stateless(timing, cx),
        },
        Story {
            id: "table.references",
            section: "Table",
            title: "References view",
            build: |_, cx| -> AnyView { cx.new(|_| References::new()).into() },
        },
    ]
}

/// A deterministic pseudo-random number for sample data.
fn hash(seed: usize) -> usize {
    seed.wrapping_mul(2_654_435_761).rotate_left(13) % 1_000_003
}

const AUTHORS: [&str; 6] = [
    "Ada Lovelace",
    "Grace Hopper",
    "Linus Rivers",
    "Mira Okafor",
    "Tomas Berg",
    "Yuki Tanaka",
];

#[derive(Clone)]
struct Ref {
    name: String,
    tracking: String,
    author: &'static str,
    age_days: usize,
    sha: String,
}

fn sample_refs(prefix: &str, count: usize) -> Vec<Ref> {
    (0..count)
        .map(|ix| {
            let h = hash(ix + prefix.len() * 7919);
            let topic = ["fix", "feat", "chore", "docs", "perf"][h % 5];
            Ref {
                name: format!(
                    "{prefix}{topic}/item-{ix:03}-{}",
                    ["parser", "graph", "watch", "diff"][h % 4]
                ),
                tracking: if h.is_multiple_of(3) {
                    String::new()
                } else {
                    format!("origin/{topic}/item-{ix:03}")
                },
                author: AUTHORS[h % AUTHORS.len()],
                age_days: h % 400,
                sha: format!("{:07x}", h * 4099 + ix),
            }
        })
        .collect()
}

fn age(days: usize) -> String {
    match days {
        0 => "today".into(),
        1 => "yesterday".into(),
        d if d < 60 => format!("{d} days ago"),
        d => format!("{} months ago", d / 30),
    }
}

fn ref_columns() -> Vec<Column> {
    vec![
        Column::new("Name").sortable().min_width(rems(8.)),
        Column::new("Tracking").width(rems(12.)).sortable(),
        Column::new("Author").width(rems(9.)).sortable(),
        Column::new("Updated")
            .width(rems(9.5))
            .sortable()
            .descending_first(),
        Column::new("Commit").width(rems(5.)),
    ]
}

fn sort_refs(rows: &mut [Ref], sort: Option<SortState>) {
    let Some(sort) = sort else { return };
    sort.sort_by(rows, |a, b| match sort.column {
        0 => a.name.cmp(&b.name),
        1 => a.tracking.cmp(&b.tracking),
        2 => a.author.cmp(b.author),
        _ => a.age_days.cmp(&b.age_days),
    });
}

fn ref_row(row: &Ref, cx: &App) -> TableRow {
    let muted = cx.theme().muted_foreground;
    TableRow::new()
        .label(row.name.clone())
        .cell(div().truncate().child(row.name.clone()))
        .cell(
            div()
                .truncate()
                .text_color(muted)
                .child(row.tracking.clone()),
        )
        .cell(div().truncate().child(row.author))
        .cell(div().truncate().text_color(muted).child(age(row.age_days)))
        .cell(text::mono(row.sha.clone(), cx))
}

fn frame(content: impl gpui_kit::IntoElement, cx: &App) -> AnyElement {
    div()
        .w_full()
        .h(rems(16.))
        .border_1()
        .border_color(cx.theme().border)
        .rounded(cx.theme().radius_lg)
        .overflow_hidden()
        .child(content)
        .into_any_element()
}

/// [`frame`], `width` pixels wide.
fn frame_of(content: impl gpui_kit::IntoElement, width: f32, cx: &App) -> AnyElement {
    div()
        .w(px(width))
        .h(rems(10.))
        .border_1()
        .border_color(cx.theme().border)
        .rounded(cx.theme().radius_lg)
        .overflow_hidden()
        .child(content)
        .into_any_element()
}

struct DataTableDemo {
    rows: Vec<Ref>,
    sort: Option<SortState>,
    selected: Option<usize>,
    widths: ColumnWidths,
}

impl DataTableDemo {
    fn new() -> Self {
        Self {
            rows: sample_refs("", 60),
            sort: None,
            selected: Some(2),
            widths: ColumnWidths::new(),
        }
    }
}

impl Render for DataTableDemo {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let this = cx.entity();
        let rows = self.rows.clone();
        let live = DataTable::new("demo-live", ref_columns())
            .rows(rows.len(), {
                let rows = rows.clone();
                move |range: Range<usize>, _, cx| {
                    range
                        .filter_map(|ix| rows.get(ix))
                        .map(|row| ref_row(row, cx))
                        .collect()
                }
            })
            .sort(self.sort)
            .on_sort({
                let this = this.clone();
                move |column, _, cx| {
                    this.update(cx, |demo, cx| {
                        let first = ref_columns()[column].first_direction();
                        demo.sort = Some(SortState::toggled(demo.sort, column, first));
                        sort_refs(&mut demo.rows, demo.sort);
                        cx.notify();
                    })
                }
            })
            .selected(self.selected)
            .on_row_click({
                let this = this.clone();
                move |ix, _, _, cx| {
                    this.update(cx, |demo, cx| {
                        demo.selected = Some(ix);
                        cx.notify();
                    })
                }
            })
            .resizable(self.widths.clone());
        let striped = DataTable::new("demo-striped", ref_columns())
            .rows(rows.len(), {
                let rows = rows.clone();
                move |range: Range<usize>, _, cx| {
                    range
                        .filter_map(|ix| rows.get(ix))
                        .map(|row| ref_row(row, cx))
                        .collect()
                }
            })
            .striped(true)
            .selected(1)
            .focused(false);
        let compared = DataTable::new(
            "demo-compared",
            vec![
                Column::new("#").width(rems(3.)).end(),
                Column::new("name").width(rems(14.)),
                Column::new("city").width(rems(14.)),
                Column::new("notes").width(rems(30.)),
                Column::new("score").width(rems(8.)).end(),
            ],
        )
        .rows(5, |range: Range<usize>, _, _| {
            range
                .map(|ix| {
                    let row = TableRow::new().cell(format!("{}", ix + 1));
                    match ix {
                        0 => row
                            .tint(RowTint::Added)
                            .cell("Ada")
                            .cell("London")
                            .cell("A row only the new version has")
                            .cell("12"),
                        1 => row
                            .tint(RowTint::Removed)
                            .cell("Grace")
                            .cell("New York")
                            .cell("A row only the old version had")
                            .cell("7"),
                        2 => row
                            .tint(RowTint::Changed)
                            .cell("Linus")
                            .changed_cell("Portland", "Helsinki")
                            .cell("Cells that differ show the old value struck through")
                            .changed_cell("99", "98"),
                        _ => row
                            .cell("Margaret")
                            .cell("Boston")
                            .cell("Unchanged")
                            .cell("5"),
                    }
                })
                .collect()
        })
        .horizontal_scroll(true);
        v_flex()
            .gap_2()
            .child(specimen(
                "Comparison and sideways scrolling",
                "Rows tinted added, removed or changed; a changed cell shows its old value \
                 struck through. The columns are wider than the frame (330px): scroll sideways \
                 and the header follows.",
                frame_of(compared, 330., cx),
            ))
            .child(specimen(
                "Sortable and resizable",
                "Click a header to sort (Updated starts descending); drag the right edge of a \
                 header to resize; click a row to select it. The header stays while rows scroll.",
                frame(live, cx),
            ))
            .child(specimen(
                "Striped, selection without focus",
                "Striping is off by default. A selected row without keyboard focus is quieter.",
                frame(striped, cx),
            ))
            .child(specimen(
                "Empty",
                "The body shows the slot; the header stays.",
                frame(
                    DataTable::new("demo-empty", ref_columns())
                        .empty(EmptyState::line("demo-empty-state", "No references match")),
                    cx,
                ),
            ))
            .child(specimen(
                "Loading",
                "Skeleton rows laid out in the columns.",
                frame(
                    DataTable::new("demo-loading", ref_columns()).loading(true),
                    cx,
                ),
            ))
    }
}

fn virtual_list(_: &mut Window, cx: &mut App) -> AnyElement {
    let items: Vec<String> = (0..5_000)
        .map(|ix| format!("src/module_{:03}/file_{ix}.rs", ix % 97))
        .collect();
    let small = {
        let items = items.clone();
        VirtualList::new("list-small", items.len(), move |range, _, _| {
            range
                .filter_map(|ix| items.get(ix).map(|item| (ix, item.clone())))
                .map(|(ix, item)| {
                    ListRow::new(("small", ix))
                        .icon(Ph::File)
                        .label(item)
                        .into_any_element()
                })
                .collect()
        })
    };
    let tall = {
        let items = items.clone();
        VirtualList::new("list-tall", items.len(), move |range, _, _| {
            range
                .filter_map(|ix| items.get(ix).map(|item| (ix, item.clone())))
                .map(|(ix, item)| {
                    ListRow::new(("tall", ix))
                        .size(tenon_kit::list::RowSize::Medium)
                        .icon(Ph::File)
                        .label(item)
                        .into_any_element()
                })
                .collect()
        })
        .row_height(height::COMMIT_ROW)
    };
    // Code rows follow the code font size, in pixels.
    let code = {
        let items = items.clone();
        VirtualList::new("list-code", items.len(), move |range, _, _| {
            range
                .filter_map(|ix| items.get(ix).cloned())
                .map(|item| div().px_2().text_sm().child(item).into_any_element())
                .collect()
        })
        .row_height(px(17.))
    };
    v_flex()
        .gap_2()
        .child(specimen(
            "Row height is a parameter",
            "5 000 rows; only the ones in view are built. The default height is the sidebar \
             row's (left); History's rows keep their own (right, the commit row).",
            h_flex()
                .gap_3()
                .child(div().flex_1().child(frame(small, cx)))
                .child(div().flex_1().child(frame(tall, cx))),
        ))
        .child(specimen(
            "Row height in pixels",
            "Code rows take a height in pixels (CodeMetrics::line_height), which follows the \
             code font size and the zoom; rems and pixels are both accepted.",
            div().w(rems(24.)).child(frame(code, cx)),
        ))
        .into_any_element()
}

fn facts(_: &mut Window, _: &mut App) -> AnyElement {
    v_flex()
        .gap_2()
        .child(specimen(
            "Label and value",
            "Two columns: the label muted, the value in medium weight. Values can be elements.",
            div().w(rems(34.)).child(
                FactTable::new("facts-two")
                    .fact(Fact::new("Files", "3 421"))
                    .fact(Fact::new("Commits", "18 204"))
                    .fact(Fact::new("Packs", "2"))
                    .fact(Fact::new(
                        "Watching",
                        StatusDot::new(Tone::Success, "Directory by directory"),
                    )),
            ),
        ))
        .child(specimen(
            "With notes",
            "A third column explains a value; it appears when any line has a note.",
            div().w(rems(44.)).child(
                FactTable::new("facts-three")
                    .fact(
                        Fact::new("Directories watched", "1 208").note("Ignored ones are skipped"),
                    )
                    .fact(Fact::new("inotify limit", "524 288").note("fs.inotify.max_user_watches"))
                    .fact(Fact::new(
                        "Index entries",
                        Badge::new("Large").tone(Tone::Warning),
                    ))
                    .fact(Fact::new(
                        "A long value that has to be cut somewhere because the column is narrow",
                        "x",
                    )),
            ),
        ))
        .into_any_element()
}

fn timing(_: &mut Window, _: &mut App) -> AnyElement {
    let steps = [
        ("Open the repository", 0.012, 0.020),
        ("Read the status", 0.140, 0.410),
        ("Load the first screen of History", 0.060, 0.090),
        ("Find the commit graph", 0.700, 1.400),
    ];
    let max = steps.iter().map(|step| step.2).fold(0., f64::max);
    let ms = |seconds: f64| format!("{:.0} ms", seconds * 1000.);
    let mut rows: Vec<TimingRow> = steps
        .iter()
        .map(|&(label, median, slowest)| {
            let row = TimingRow::done(label, ms(median), ms(slowest), timing_share(median, max));
            if median < 0.1 {
                row.verdict(Tone::Success, "Fast")
            } else if median < 0.5 {
                row.verdict(Tone::Warning, "Fine")
            } else {
                row.verdict(Tone::Danger, "Slow").warn(true)
            }
        })
        .collect();
    rows.push(TimingRow::skipped("Fetch from the remote", "Skipped"));
    rows.push(TimingRow::failed(
        "Count the objects",
        "git count-objects exited with status 128: not a git repository",
    ));
    specimen(
        "Measured steps",
        "The bar is each median's share of the longest slowest run. Skipped and failed steps \
         say why instead of figures.",
        div()
            .w(rems(40.))
            .child(TimingTable::new("timing", "Median", "Slowest").rows(rows)),
    )
    .into_any_element()
}

const TABS: [(&str, usize); 4] = [
    ("Branches", 120),
    ("Tags", 64),
    ("Remotes", 6),
    ("Stashes", 9),
];

struct References {
    tab: usize,
    data: Vec<Vec<Ref>>,
    sorts: [Option<SortState>; 4],
    selected: [Option<usize>; 4],
    scrolls: [UniformListScrollHandle; 4],
    widths: ColumnWidths,
}

impl References {
    fn new() -> Self {
        let prefixes = ["", "v", "origin/", "stash@"];
        Self {
            tab: 0,
            data: TABS
                .iter()
                .zip(prefixes)
                .map(|((_, count), prefix)| sample_refs(prefix, *count))
                .collect(),
            sorts: [None; 4],
            selected: [None; 4],
            scrolls: Default::default(),
            widths: ColumnWidths::new(),
        }
    }
}

impl Render for References {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let this: Entity<Self> = cx.entity();
        let tab = self.tab;
        let rows = self.data[tab].clone();
        let tabs = Segmented::new(
            "references-tabs",
            TABS.iter()
                .map(|(label, count)| Segment::new(*label).count(*count)),
        )
        .selected(tab)
        .small()
        .on_change({
            let this = this.clone();
            move |ix, _, cx| {
                this.update(cx, |view, cx| {
                    view.tab = ix;
                    cx.notify();
                })
            }
        });
        let table = DataTable::new(("references", tab), ref_columns())
            .aria_label("References")
            .rows(rows.len(), move |range: Range<usize>, _, cx| {
                range
                    .filter_map(|ix| rows.get(ix))
                    .map(|row| ref_row(row, cx))
                    .collect()
            })
            .sort(self.sorts[tab])
            .on_sort({
                let this = this.clone();
                move |column, _, cx| {
                    this.update(cx, |view, cx| {
                        let tab = view.tab;
                        let first = ref_columns()[column].first_direction();
                        let sort = SortState::toggled(view.sorts[tab], column, first);
                        view.sorts[tab] = Some(sort);
                        sort_refs(&mut view.data[tab], Some(sort));
                        cx.notify();
                    })
                }
            })
            .selected(self.selected[tab])
            .on_row_click({
                let this = this.clone();
                move |ix, _, _, cx| {
                    this.update(cx, |view, cx| {
                        let tab = view.tab;
                        view.selected[tab] = Some(ix);
                        cx.notify();
                    })
                }
            })
            .row_menu(|_, _, _| {
                Menu::new()
                    .item(MenuItem::new("Check out").icon(Ph::Check))
                    .item(MenuItem::new("Copy name").icon(Ph::Copy))
                    .separator()
                    .item(MenuItem::danger("Delete…").icon(Ph::Trash))
            })
            .scroll(&self.scrolls[tab])
            .resizable(self.widths.clone());
        let theme = cx.theme();
        v_flex()
            .w_full()
            .h(px(520.))
            .border_1()
            .border_color(theme.border)
            .rounded(theme.radius_lg)
            .overflow_hidden()
            .child(
                h_flex()
                    .flex_none()
                    .gap_3()
                    .px_3()
                    .py_2()
                    .border_b_1()
                    .border_color(theme.border)
                    .child(tabs),
            )
            .child(div().flex_1().min_h_0().child(table))
    }
}
