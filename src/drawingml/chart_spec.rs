//! A chart as it is made and changed: its kind, its series (the cells of
//! their names, categories and values), its titles and its legend
//! ([`ChartSpec`]). The chart's part is written from that as Excel 2021
//! writes the charts its ribbon inserts ([`ChartSpec::xml`]), with the
//! values of the cells of its series as they are now, and read back from a
//! part ([`ChartSpec::read`]).
//!
//! A chart that is changed is written again from its spec: what else Excel
//! was told about it (colors, fonts, axis options) goes back to what a new
//! chart has. A chart this cannot say (several kinds in one, stock and
//! surface charts, series whose values are written in the chart) is not
//! read ([`ChartSpec::read`] gives None), and is kept as it was read.

use std::{
    collections::HashMap,
    fmt::Write as _,
};

use gridcraft_core::{
    CellRef,
    RangeRef,
};

use crate::{
    Workbook,
    Worksheet,
    structs::{
        CellRawValue,
        drawing::spreadsheet::{
            AddError,
            AddObject,
            EditError,
            NewObject,
            ObjectName,
            ObjectPlace,
        },
    },
    xml_tree::{
        self,
        Node,
    },
};

const C_NS: &str = "http://schemas.openxmlformats.org/drawingml/2006/chart";
const A_NS: &str = "http://schemas.openxmlformats.org/drawingml/2006/main";
const R_NS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";

/// The kinds of charts made here, by their names (`columnStacked`) and by
/// `XlChartType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ChartKind {
    Column,
    ColumnStacked,
    ColumnStacked100,
    Bar,
    BarStacked,
    BarStacked100,
    Line,
    LineStacked,
    LineStacked100,
    LineMarkers,
    LineMarkersStacked,
    LineMarkersStacked100,
    Pie,
    Doughnut,
    Area,
    AreaStacked,
    AreaStacked100,
    Scatter,
    ScatterLines,
    ScatterLinesNoMarkers,
    ScatterSmooth,
    ScatterSmoothNoMarkers,
    Radar,
    RadarMarkers,
    RadarFilled,
    Column3D,
    ColumnStacked3D,
    ColumnStacked1003D,
    Bar3D,
    BarStacked3D,
    BarStacked1003D,
    Line3D,
    Pie3D,
    Area3D,
    AreaStacked3D,
    AreaStacked1003D,
    Bubble,
    PieOfPie,
    BarOfPie,
}

/// (kind, its name, `XlChartType`, Excel's name of it in Japanese and in
/// English).
const KINDS: &[(ChartKind, &str, i32, &str, &str)] = &[
    (
        ChartKind::Column,
        "column",
        51,
        "集合縦棒",
        "Clustered Column",
    ),
    (
        ChartKind::ColumnStacked,
        "columnStacked",
        52,
        "積み上げ縦棒",
        "Stacked Column",
    ),
    (
        ChartKind::ColumnStacked100,
        "columnStacked100",
        53,
        "100% 積み上げ縦棒",
        "100% Stacked Column",
    ),
    (ChartKind::Bar, "bar", 57, "集合横棒", "Clustered Bar"),
    (
        ChartKind::BarStacked,
        "barStacked",
        58,
        "積み上げ横棒",
        "Stacked Bar",
    ),
    (
        ChartKind::BarStacked100,
        "barStacked100",
        59,
        "100% 積み上げ横棒",
        "100% Stacked Bar",
    ),
    (ChartKind::Line, "line", 4, "折れ線", "Line"),
    (
        ChartKind::LineStacked,
        "lineStacked",
        63,
        "積み上げ折れ線",
        "Stacked Line",
    ),
    (
        ChartKind::LineStacked100,
        "lineStacked100",
        64,
        "100% 積み上げ折れ線",
        "100% Stacked Line",
    ),
    (
        ChartKind::LineMarkers,
        "lineMarkers",
        65,
        "マーカー付き折れ線",
        "Line with Markers",
    ),
    (
        ChartKind::LineMarkersStacked,
        "lineMarkersStacked",
        66,
        "マーカー付き積み上げ折れ線",
        "Stacked Line with Markers",
    ),
    (
        ChartKind::LineMarkersStacked100,
        "lineMarkersStacked100",
        67,
        "マーカー付き 100% 積み上げ折れ線",
        "100% Stacked Line with Markers",
    ),
    (ChartKind::Pie, "pie", 5, "円", "Pie"),
    (
        ChartKind::Doughnut,
        "doughnut",
        -4120,
        "ドーナツ",
        "Doughnut",
    ),
    (ChartKind::Area, "area", 1, "面", "Area"),
    (
        ChartKind::AreaStacked,
        "areaStacked",
        76,
        "積み上げ面",
        "Stacked Area",
    ),
    (
        ChartKind::AreaStacked100,
        "areaStacked100",
        77,
        "100% 積み上げ面",
        "100% Stacked Area",
    ),
    (ChartKind::Scatter, "scatter", -4169, "散布図", "Scatter"),
    (
        ChartKind::ScatterLines,
        "scatterLines",
        74,
        "散布図 (直線とマーカー)",
        "Scatter with Straight Lines and Markers",
    ),
    (
        ChartKind::ScatterLinesNoMarkers,
        "scatterLinesNoMarkers",
        75,
        "散布図 (直線)",
        "Scatter with Straight Lines",
    ),
    (
        ChartKind::ScatterSmooth,
        "scatterSmooth",
        72,
        "散布図 (平滑線とマーカー)",
        "Scatter with Smooth Lines and Markers",
    ),
    (
        ChartKind::ScatterSmoothNoMarkers,
        "scatterSmoothNoMarkers",
        73,
        "散布図 (平滑線)",
        "Scatter with Smooth Lines",
    ),
    (ChartKind::Radar, "radar", -4151, "レーダー", "Radar"),
    (
        ChartKind::RadarMarkers,
        "radarMarkers",
        81,
        "マーカー付きレーダー",
        "Radar with Markers",
    ),
    (
        ChartKind::RadarFilled,
        "radarFilled",
        82,
        "塗りつぶしレーダー",
        "Filled Radar",
    ),
    (
        ChartKind::Column3D,
        "column3D",
        54,
        "3-D 集合縦棒",
        "3-D Clustered Column",
    ),
    (
        ChartKind::ColumnStacked3D,
        "columnStacked3D",
        55,
        "3-D 積み上げ縦棒",
        "3-D Stacked Column",
    ),
    (
        ChartKind::ColumnStacked1003D,
        "columnStacked1003D",
        56,
        "3-D 100% 積み上げ縦棒",
        "3-D 100% Stacked Column",
    ),
    (
        ChartKind::Bar3D,
        "bar3D",
        60,
        "3-D 集合横棒",
        "3-D Clustered Bar",
    ),
    (
        ChartKind::BarStacked3D,
        "barStacked3D",
        61,
        "3-D 積み上げ横棒",
        "3-D Stacked Bar",
    ),
    (
        ChartKind::BarStacked1003D,
        "barStacked1003D",
        62,
        "3-D 100% 積み上げ横棒",
        "3-D 100% Stacked Bar",
    ),
    (ChartKind::Line3D, "line3D", -4101, "3-D 折れ線", "3-D Line"),
    (ChartKind::Pie3D, "pie3D", -4102, "3-D 円", "3-D Pie"),
    (ChartKind::Area3D, "area3D", -4098, "3-D 面", "3-D Area"),
    (
        ChartKind::AreaStacked3D,
        "areaStacked3D",
        78,
        "3-D 積み上げ面",
        "3-D Stacked Area",
    ),
    (
        ChartKind::AreaStacked1003D,
        "areaStacked1003D",
        79,
        "3-D 100% 積み上げ面",
        "3-D 100% Stacked Area",
    ),
    (ChartKind::Bubble, "bubble", 15, "バブル", "Bubble"),
    (
        ChartKind::PieOfPie,
        "pieOfPie",
        68,
        "補助円グラフ付き円",
        "Pie of Pie",
    ),
    (
        ChartKind::BarOfPie,
        "barOfPie",
        71,
        "補助縦棒付き円",
        "Bar of Pie",
    ),
];

/// How the series of a kind are drawn.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Group {
    Bar {
        across:  bool,
        three_d: bool,
    },
    Line {
        markers: bool,
        three_d: bool,
    },
    Pie {
        three_d: bool,
    },
    Doughnut,
    OfPie {
        bar: bool,
    },
    Area {
        three_d: bool,
    },
    Scatter {
        lines:   bool,
        markers: bool,
        smooth:  bool,
    },
    Radar {
        markers: bool,
        filled:  bool,
    },
    Bubble,
}

/// How the series of a kind are put together.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Grouping {
    Plain,
    Stacked,
    Percent,
}

impl ChartKind {
    #[must_use]
    pub fn parse(name: &str) -> Option<ChartKind> {
        KINDS.iter().find(|k| k.1 == name).map(|k| k.0)
    }

    /// The kind of an `XlChartType`.
    #[must_use]
    pub fn of_xl(n: i32) -> Option<ChartKind> {
        KINDS.iter().find(|k| k.2 == n).map(|k| k.0)
    }

    fn row(self) -> &'static (ChartKind, &'static str, i32, &'static str, &'static str) {
        KINDS
            .iter()
            .find(|k| k.0 == self)
            .expect("every kind is listed")
    }

    /// Its name (`columnStacked`).
    #[must_use]
    pub fn name(self) -> &'static str {
        self.row().1
    }

    /// Its `XlChartType`.
    #[must_use]
    pub fn xl(self) -> i32 {
        self.row().2
    }

    /// What Excel calls it, in Japanese or in English.
    #[must_use]
    pub fn label(self, japanese: bool) -> &'static str {
        let row = self.row();
        if japanese { row.3 } else { row.4 }
    }

    /// The names of the kinds.
    #[must_use]
    pub fn names() -> Vec<&'static str> {
        KINDS.iter().map(|k| k.1).collect()
    }

    /// Every kind.
    pub fn all() -> impl Iterator<Item = ChartKind> {
        KINDS.iter().map(|k| k.0)
    }

    /// A scatter or bubble chart: its series have x values where the others
    /// have categories.
    #[must_use]
    pub fn xy(self) -> bool {
        matches!(self.group(), Group::Scatter { .. } | Group::Bubble)
    }

    /// A bubble chart: its series have sizes too.
    #[must_use]
    pub fn bubble(self) -> bool {
        self.group() == Group::Bubble
    }

    /// A kind without axes (pies and doughnuts).
    #[must_use]
    pub fn pie(self) -> bool {
        matches!(
            self.group(),
            Group::Pie { .. } | Group::Doughnut | Group::OfPie { .. }
        )
    }

    fn group(self) -> Group {
        use ChartKind as K;
        match self {
            K::Column | K::ColumnStacked | K::ColumnStacked100 => Group::Bar {
                across:  false,
                three_d: false,
            },
            K::Bar | K::BarStacked | K::BarStacked100 => Group::Bar {
                across:  true,
                three_d: false,
            },
            K::Column3D | K::ColumnStacked3D | K::ColumnStacked1003D => Group::Bar {
                across:  false,
                three_d: true,
            },
            K::Bar3D | K::BarStacked3D | K::BarStacked1003D => Group::Bar {
                across:  true,
                three_d: true,
            },
            K::Line | K::LineStacked | K::LineStacked100 => Group::Line {
                markers: false,
                three_d: false,
            },
            K::LineMarkers | K::LineMarkersStacked | K::LineMarkersStacked100 => Group::Line {
                markers: true,
                three_d: false,
            },
            K::Line3D => Group::Line {
                markers: false,
                three_d: true,
            },
            K::Pie => Group::Pie { three_d: false },
            K::Pie3D => Group::Pie { three_d: true },
            K::Doughnut => Group::Doughnut,
            K::PieOfPie => Group::OfPie { bar: false },
            K::BarOfPie => Group::OfPie { bar: true },
            K::Area | K::AreaStacked | K::AreaStacked100 => Group::Area { three_d: false },
            K::Area3D | K::AreaStacked3D | K::AreaStacked1003D => Group::Area { three_d: true },
            K::Scatter => Group::Scatter {
                lines:   false,
                markers: true,
                smooth:  false,
            },
            K::ScatterLines => Group::Scatter {
                lines:   true,
                markers: true,
                smooth:  false,
            },
            K::ScatterLinesNoMarkers => Group::Scatter {
                lines:   true,
                markers: false,
                smooth:  false,
            },
            K::ScatterSmooth => Group::Scatter {
                lines:   true,
                markers: true,
                smooth:  true,
            },
            K::ScatterSmoothNoMarkers => Group::Scatter {
                lines:   true,
                markers: false,
                smooth:  true,
            },
            K::Radar => Group::Radar {
                markers: false,
                filled:  false,
            },
            K::RadarMarkers => Group::Radar {
                markers: true,
                filled:  false,
            },
            K::RadarFilled => Group::Radar {
                markers: false,
                filled:  true,
            },
            K::Bubble => Group::Bubble,
        }
    }

    fn grouping(self) -> Grouping {
        use ChartKind as K;
        match self {
            K::ColumnStacked
            | K::BarStacked
            | K::ColumnStacked3D
            | K::BarStacked3D
            | K::LineStacked
            | K::LineMarkersStacked
            | K::AreaStacked
            | K::AreaStacked3D => Grouping::Stacked,
            K::ColumnStacked100
            | K::BarStacked100
            | K::ColumnStacked1003D
            | K::BarStacked1003D
            | K::LineStacked100
            | K::LineMarkersStacked100
            | K::AreaStacked100
            | K::AreaStacked1003D => Grouping::Percent,
            _ => Grouping::Plain,
        }
    }

    /// The kind of a group drawn so; None for what no kind here is.
    fn of(group: Group, grouping: Grouping) -> Option<ChartKind> {
        KINDS
            .iter()
            .map(|k| k.0)
            .find(|k| k.group() == group && k.grouping() == grouping)
    }

    /// Where Excel puts the legend of a new chart of the kind.
    fn legend(self) -> &'static str {
        match self.group() {
            Group::Radar { .. } => "t",
            _ => "b",
        }
    }
}

/// The name of a series: the cell that holds it, as a formula refers to it
/// (`Sheet1!$B$1`), or a text of its own.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SeriesName {
    Cells(String),
    Text(String),
}

/// The categories of a series (the x values of a scatter or bubble chart):
/// the cells that hold them, as a formula refers to them
/// (`Sheet1!$A$2:$A$5`), or texts of their own (the names of the points).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Categories {
    Cells(String),
    Texts(Vec<String>),
}

/// A series: its name, its categories, the cells of its values
/// (`Sheet1!$B$2:$B$5`) and, in a bubble chart, of the sizes of its bubbles.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ChartSeries {
    pub name:  Option<SeriesName>,
    pub cats:  Option<Categories>,
    pub vals:  String,
    pub sizes: Option<String>,
}

/// The title of a chart.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum ChartTitle {
    None,
    /// Excel's own: the name of the only series, else "グラフ タイトル".
    #[default]
    Auto,
    Text(String),
}

/// A chart, as far as it is made and changed here.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChartSpec {
    pub kind:           ChartKind,
    pub series:         Vec<ChartSeries>,
    pub title:          ChartTitle,
    /// Where the legend is (`b`, `t`, `l`, `r`, `tr`; empty: where Excel
    /// puts the legend of a new chart of the kind); None: no legend.
    pub legend:         Option<String>,
    /// The title of the axis of the categories (of the x values).
    pub category_title: Option<String>,
    /// The title of the axis of the values.
    pub value_title:    Option<String>,
}

impl ChartSpec {
    /// A chart of the kind with these series, with Excel's title and legend.
    #[must_use]
    pub fn new(kind: ChartKind, series: Vec<ChartSeries>) -> ChartSpec {
        ChartSpec {
            kind,
            series,
            title: ChartTitle::Auto,
            legend: Some(String::new()),
            category_title: None,
            value_title: None,
        }
    }
}

/// A cell as a chart reads it: its number (None for text and empty cells),
/// what it shows, its number format.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ChartPoint {
    pub number: Option<f64>,
    pub text:   String,
    pub format: String,
}

/// What a cell is to the source of a chart's data.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SourceCell {
    Empty,
    Number,
    Date,
    Text,
}

// ------------------------------------------------------------------ reading

fn collect<'a>(el: &'a Node, name: &str, out: &mut Vec<&'a Node>) {
    for c in &el.children {
        if c.name == name {
            out.push(c);
        } else {
            collect(c, name, out);
        }
    }
}

/// The text of a title written in the chart (`c:tx/c:rich`), its paragraphs
/// on lines of their own; None for a title without one.
fn rich_text(title: &Node) -> Option<String> {
    let rich = title.child("tx")?.child("rich")?;
    let lines: Vec<String> = rich
        .children("p")
        .map(|p| {
            let mut runs = Vec::new();
            collect(p, "t", &mut runs);
            runs.into_iter().map(|t| t.text.as_str()).collect()
        })
        .collect();
    Some(lines.join("\n"))
}

impl ChartSpec {
    /// The chart of a chart part's XML; None for the charts that are not
    /// made here (several kinds in one, stock and surface charts, series of
    /// values written in the chart).
    #[must_use]
    pub fn read(doc: &str) -> Option<ChartSpec> {
        let root = xml_tree::parse(doc.as_bytes())?;
        let chart = root.child("chart")?;
        let plot = chart.child("plotArea")?;
        let groups: Vec<&Node> = plot
            .children
            .iter()
            .filter(|c| c.name.ends_with("Chart"))
            .collect();
        let [g] = groups.as_slice() else {
            return None;
        };
        let on = |n: Option<&Node>| n.is_some_and(|n| n.flag("val", true));
        let sers: Vec<&Node> = g.children("ser").collect();
        let grouping = match g.val("grouping").unwrap_or_default() {
            "stacked" => Grouping::Stacked,
            "percentStacked" => Grouping::Percent,
            // (A 3-D column chart whose series stand behind one another.)
            "standard" if g.name == "bar3DChart" => return None,
            _ => Grouping::Plain,
        };
        // (Lines without markers: the first series says none.)
        let markers = match sers.first() {
            Some(s) => s
                .child("marker")
                .is_none_or(|m| m.val("symbol") != Some("none")),
            None => on(g.child("marker")),
        };
        let group = match g.name.as_str() {
            "barChart" | "bar3DChart" => Group::Bar {
                across:  g.val("barDir") == Some("bar"),
                three_d: g.name == "bar3DChart",
            },
            "lineChart" => Group::Line {
                markers,
                three_d: false,
            },
            "line3DChart" => Group::Line {
                markers: false,
                three_d: true,
            },
            "pieChart" => Group::Pie { three_d: false },
            "pie3DChart" => Group::Pie { three_d: true },
            "doughnutChart" => Group::Doughnut,
            "ofPieChart" => Group::OfPie {
                bar: g.val("ofPieType") == Some("bar"),
            },
            "areaChart" => Group::Area { three_d: false },
            "area3DChart" => Group::Area { three_d: true },
            "scatterChart" => {
                let smooth = g
                    .val("scatterStyle")
                    .is_some_and(|s| s.starts_with("smooth"));
                // (Markers alone: the line of the first series has no fill.)
                let no_line = sers.first().is_some_and(|s| {
                    s.path(&["spPr", "ln"])
                        .is_some_and(|l| l.child("noFill").is_some())
                });
                if (sers.is_empty() && !smooth) || (markers && no_line) {
                    // (A chart without series has none of them: what Excel
                    // adds as a scatter chart.)
                    Group::Scatter {
                        lines:   false,
                        markers: true,
                        smooth:  false,
                    }
                } else {
                    Group::Scatter {
                        lines: true,
                        markers,
                        smooth,
                    }
                }
            }
            "radarChart" => {
                let filled = g.val("radarStyle") == Some("filled");
                Group::Radar {
                    markers: markers && !filled,
                    filled,
                }
            }
            "bubbleChart" => Group::Bubble,
            _ => return None,
        };
        let kind = ChartKind::of(group, grouping)?;
        let formula = |el: Option<&Node>| -> Option<String> {
            el?.find("f")
                .map(|f| f.text.clone())
                .filter(|f| !f.trim().is_empty())
        };
        let mut series = Vec::new();
        for s in &sers {
            let name = match s.child("tx") {
                None => None,
                Some(tx) => match (formula(Some(tx)), tx.child("v")) {
                    (Some(f), _) => Some(SeriesName::Cells(f)),
                    (None, Some(v)) => Some(SeriesName::Text(v.text.clone())),
                    (None, None) => None,
                },
            };
            let cats = match s.child("cat").or_else(|| s.child("xVal")) {
                None => None,
                Some(c) => match (formula(Some(c)), c.child("strLit")) {
                    (Some(f), _) => Some(Categories::Cells(f)),
                    (None, Some(lit)) => {
                        let count = lit
                            .val("ptCount")
                            .and_then(|n| n.parse::<usize>().ok())
                            .filter(|n| *n <= super::chart::MAX_POINTS)
                            .unwrap_or(0);
                        let mut texts = vec![String::new(); count];
                        for pt in lit.children("pt") {
                            let i = pt.attr("idx").and_then(|i| i.parse::<usize>().ok())?;
                            if i >= texts.len() {
                                if i >= super::chart::MAX_POINTS {
                                    return None;
                                }
                                texts.resize(i + 1, String::new());
                            }
                            texts[i] = pt.child("v").map(|v| v.text.clone()).unwrap_or_default();
                        }
                        Some(Categories::Texts(texts))
                    }
                    // (Numbers written in the chart itself cannot be kept.)
                    (None, None) => return None,
                },
            };
            series.push(ChartSeries {
                name,
                cats,
                // (Values written in the chart itself cannot be kept.)
                vals: formula(s.child("val").or_else(|| s.child("yVal")))?,
                sizes: formula(s.child("bubbleSize")),
            });
        }
        let title = match chart.child("title") {
            None => ChartTitle::None,
            Some(t) => rich_text(t).map_or(ChartTitle::Auto, ChartTitle::Text),
        };
        let legend = chart
            .child("legend")
            .map(|l| l.val("legendPos").unwrap_or("r").to_string());
        // The titles of the axes: of the categories (in a chart of x and y
        // values, the axis at the bottom) and of the values.
        let (mut category_title, mut value_title) = (None, None);
        for axis in &plot.children {
            let text = axis.child("title").and_then(rich_text);
            match axis.name.as_str() {
                "catAx" | "dateAx" => category_title = category_title.or(text),
                "valAx" if kind.xy() && matches!(axis.val("axPos"), Some("b" | "t")) => {
                    category_title = category_title.or(text);
                }
                "valAx" => value_title = value_title.or(text),
                _ => {}
            }
        }
        Some(ChartSpec {
            kind,
            series,
            title,
            legend,
            category_title,
            value_title,
        })
    }
}

// ------------------------------------------------------------------ writing

const NONE: &str = "<c:spPr><a:noFill/><a:ln><a:noFill/></a:ln><a:effectLst/></c:spPr>";
const GRAY: &str = "<a:solidFill><a:schemeClr val=\"tx1\"><a:lumMod val=\"15000\"/><a:lumOff \
                    val=\"85000\"/></a:schemeClr></a:solidFill>";
const GRAY25: &str = "<a:solidFill><a:schemeClr val=\"tx1\"><a:lumMod val=\"25000\"/><a:lumOff \
                      val=\"75000\"/></a:schemeClr></a:solidFill>";
const NO_LABELS: &str = "<c:showLegendKey val=\"0\"/><c:showVal val=\"0\"/><c:showCatName \
                         val=\"0\"/><c:showSerName val=\"0\"/><c:showPercent \
                         val=\"0\"/><c:showBubbleSize val=\"0\"/>";

fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            // (Characters XML cannot hold.)
            '\u{0}'..='\u{8}'
            | '\u{b}'
            | '\u{c}'
            | '\u{e}'..='\u{1f}'
            | '\u{fffe}'
            | '\u{ffff}' => {}
            c => out.push(c),
        }
    }
    out
}

/// A number as a part writes it.
fn number(n: f64) -> String {
    let s = format!("{n}");
    if s.len() > 24 { format!("{n:e}") } else { s }
}

/// The properties of a text of the chart: its size (1/100 pt).
fn def_rpr(size: u32) -> String {
    format!(
        "<a:defRPr sz=\"{size}\" b=\"0\" i=\"0\" u=\"none\" strike=\"noStrike\" kern=\"1200\"{} \
         baseline=\"0\"><a:solidFill><a:schemeClr val=\"tx1\"><a:lumMod val=\"65000\"/><a:lumOff \
         val=\"35000\"/></a:schemeClr></a:solidFill><a:latin typeface=\"+mn-lt\"/><a:ea \
         typeface=\"+mn-ea\"/><a:cs typeface=\"+mn-cs\"/></a:defRPr>",
        if size == 1400 { " spc=\"0\"" } else { "" }
    )
}

fn body_pr(rot: &str) -> String {
    format!(
        "<a:bodyPr rot=\"{rot}\" spcFirstLastPara=\"1\" vertOverflow=\"ellipsis\" vert=\"horz\" \
         wrap=\"square\" anchor=\"ctr\" anchorCtr=\"1\"/>"
    )
}

fn tx_pr(size: u32, rot: &str, lang: &str) -> String {
    format!(
        "<c:txPr>{}<a:lstStyle/><a:p><a:pPr>{}</a:pPr><a:endParaRPr \
         lang=\"{lang}\"/></a:p></c:txPr>",
        body_pr(rot),
        def_rpr(size)
    )
}

/// A title saying `text` (its lines paragraphs), of that size, turned so.
fn title_xml(text: &str, size: u32, rot: &str, lang: &str) -> String {
    let mut paragraphs = String::new();
    for l in text.replace("\r\n", "\n").split('\n') {
        let _ = write!(
            paragraphs,
            "<a:p><a:pPr>{}</a:pPr><a:r><a:rPr lang=\"{lang}\" \
             altLang=\"en-US\"/><a:t>{}</a:t></a:r></a:p>",
            def_rpr(size),
            escape(l)
        );
    }
    format!(
        "<c:title><c:tx><c:rich>{}<a:lstStyle/>{paragraphs}</c:rich></c:tx><c:overlay \
         val=\"0\"/>{NONE}{}</c:title>",
        body_pr(rot),
        tx_pr(size, rot, lang)
    )
}

/// The color of the `n`th series or point (from 0): the theme's six
/// accents, then darker and lighter ones, as Excel goes on.
fn accent(n: usize) -> String {
    let base = n % 6 + 1;
    let tone = match (n / 6) % 4 {
        0 => "",
        1 => "<a:lumMod val=\"60000\"/>",
        2 => "<a:lumMod val=\"80000\"/><a:lumOff val=\"20000\"/>",
        _ => "<a:lumMod val=\"80000\"/>",
    };
    if tone.is_empty() {
        format!("<a:schemeClr val=\"accent{base}\"/>")
    } else {
        format!("<a:schemeClr val=\"accent{base}\">{tone}</a:schemeClr>")
    }
}

/// A reference with the values of its cells: as texts (`strRef`), or
/// (`numbers`, or every cell with something a number) as numbers
/// (`numRef`).
fn reference(formula: &str, points: Option<&[ChartPoint]>, numbers: bool) -> String {
    let f = escape(formula);
    let Some(points) = points else {
        return if numbers {
            format!("<c:numRef><c:f>{f}</c:f></c:numRef>")
        } else {
            format!("<c:strRef><c:f>{f}</c:f></c:strRef>")
        };
    };
    let filled: Vec<&ChartPoint> = points.iter().filter(|p| !p.text.is_empty()).collect();
    let numeric = numbers || (!filled.is_empty() && filled.iter().all(|p| p.number.is_some()));
    if numeric {
        let format = points
            .iter()
            .map(|p| p.format.as_str())
            .find(|f| !f.is_empty())
            .unwrap_or("General");
        let mut out = format!(
            "<c:numRef><c:f>{f}</c:f><c:numCache><c:formatCode>{}</c:formatCode><c:ptCount \
             val=\"{}\"/>",
            escape(format),
            points.len()
        );
        for (i, p) in points.iter().enumerate() {
            if let Some(n) = p.number {
                let _ = write!(out, "<c:pt idx=\"{i}\"><c:v>{}</c:v></c:pt>", number(n));
            }
        }
        out + "</c:numCache></c:numRef>"
    } else {
        let mut out = format!(
            "<c:strRef><c:f>{f}</c:f><c:strCache><c:ptCount val=\"{}\"/>",
            points.len()
        );
        for (i, p) in points.iter().enumerate() {
            if !p.text.is_empty() {
                let _ = write!(
                    out,
                    "<c:pt idx=\"{i}\"><c:v>{}</c:v></c:pt>",
                    escape(&p.text)
                );
            }
        }
        out + "</c:strCache></c:strRef>"
    }
}

/// Texts written in the chart (`strLit`).
fn literal(texts: &[String]) -> String {
    let mut out = format!("<c:strLit><c:ptCount val=\"{}\"/>", texts.len());
    for (i, t) in texts.iter().enumerate() {
        let _ = write!(out, "<c:pt idx=\"{i}\"><c:v>{}</c:v></c:pt>", escape(t));
    }
    out + "</c:strLit>"
}

impl ChartSpec {
    /// The XML of the chart's part. `points`: the cells of a reference, as
    /// they are now (None: the reference is written without their values);
    /// `lang`: the language of its texts (`ja-JP`, `en-US`).
    #[allow(clippy::too_many_lines)]
    pub fn xml(
        &self,
        points: &mut dyn FnMut(&str) -> Option<Vec<ChartPoint>>,
        lang: &str,
    ) -> String {
        let lang = &escape(lang);
        let kind = self.kind;
        let group = kind.group();
        let grouping = kind.grouping();
        let xy = kind.xy();
        let pie = kind.pie();
        let markers = match group {
            Group::Line { markers, .. }
            | Group::Scatter { markers, .. }
            | Group::Radar { markers, .. } => markers,
            _ => false,
        };
        let marker = |n: usize| {
            if markers {
                format!(
                    "<c:marker><c:symbol val=\"circle\"/><c:size \
                     val=\"5\"/><c:spPr><a:solidFill>{0}</a:solidFill><a:ln \
                     w=\"9525\"><a:solidFill>{0}</a:solidFill></a:ln><a:effectLst/></c:spPr></c:\
                     marker>",
                    accent(n)
                )
            } else {
                "<c:marker><c:symbol val=\"none\"/></c:marker>".to_string()
            }
        };
        let mut series = String::new();
        for (n, s) in self.series.iter().enumerate() {
            let values = points(&s.vals);
            let _ = write!(series, "<c:ser><c:idx val=\"{n}\"/><c:order val=\"{n}\"/>");
            match &s.name {
                Some(SeriesName::Cells(name)) => {
                    let _ = write!(
                        series,
                        "<c:tx>{}</c:tx>",
                        reference(name, points(name).as_deref(), false)
                    );
                }
                Some(SeriesName::Text(name)) => {
                    let _ = write!(series, "<c:tx><c:v>{}</c:v></c:tx>", escape(name));
                }
                None => {}
            }
            let fill = |three_d: bool| {
                format!(
                    "<c:spPr><a:solidFill>{}</a:solidFill><a:ln><a:noFill/></a:ln><a:effectLst/\
                     >{}</c:spPr>",
                    accent(n),
                    if three_d { "<a:sp3d/>" } else { "" }
                )
            };
            let stroke = |width: u32, shown: bool| {
                format!(
                    "<c:spPr><a:ln w=\"{width}\" \
                     cap=\"rnd\">{}<a:round/></a:ln><a:effectLst/></c:spPr>",
                    if shown {
                        format!("<a:solidFill>{}</a:solidFill>", accent(n))
                    } else {
                        "<a:noFill/>".to_string()
                    }
                )
            };
            match group {
                Group::Pie { .. } | Group::Doughnut | Group::OfPie { .. } => {
                    let count = match (&values, &s.cats) {
                        (Some(v), _) => v.len(),
                        (None, Some(Categories::Texts(t))) => t.len(),
                        (None, _) => 0,
                    };
                    let three_d = group == Group::Pie { three_d: true };
                    for i in 0..count {
                        let _ = write!(
                            series,
                            "<c:dPt><c:idx val=\"{i}\"/><c:bubble3D \
                             val=\"0\"/><c:spPr><a:solidFill>{}</a:solidFill><a:ln \
                             w=\"{}\"><a:solidFill><a:schemeClr \
                             val=\"lt1\"/></a:solidFill></a:ln><a:effectLst/>{}</c:spPr></c:dPt>",
                            accent(i),
                            if three_d { 25400 } else { 19050 },
                            if three_d {
                                "<a:sp3d contourW=\"25400\"><a:contourClr><a:schemeClr \
                                 val=\"lt1\"/></a:contourClr></a:sp3d>"
                            } else {
                                ""
                            }
                        );
                    }
                }
                Group::Scatter { lines, .. } => {
                    series.push_str(&stroke(19050, lines));
                    series.push_str(&marker(n));
                }
                Group::Line { three_d: true, .. } => series.push_str(&fill(true)),
                Group::Line { .. } | Group::Radar { filled: false, .. } => {
                    series.push_str(&stroke(28575, true));
                    series.push_str(&marker(n));
                }
                Group::Bar { three_d, .. } => {
                    series.push_str(&fill(three_d));
                    series.push_str("<c:invertIfNegative val=\"0\"/>");
                }
                Group::Area { three_d } => series.push_str(&fill(three_d)),
                Group::Radar { .. } => series.push_str(&fill(false)),
                Group::Bubble => {
                    let _ = write!(
                        series,
                        "<c:spPr><a:solidFill><a:schemeClr val=\"accent{}\"><a:alpha \
                         val=\"75000\"/></a:schemeClr></a:solidFill><a:ln><a:noFill/></a:ln><a:\
                         effectLst/></c:spPr><c:invertIfNegative val=\"0\"/>",
                        n % 6 + 1
                    );
                }
            }
            let (cat, val) = if xy { ("xVal", "yVal") } else { ("cat", "val") };
            match &s.cats {
                Some(Categories::Cells(cats)) => {
                    let _ = write!(
                        series,
                        "<c:{cat}>{}</c:{cat}>",
                        reference(cats, points(cats).as_deref(), false)
                    );
                }
                Some(Categories::Texts(texts)) => {
                    let _ = write!(series, "<c:{cat}>{}</c:{cat}>", literal(texts));
                }
                None => {}
            }
            let _ = write!(
                series,
                "<c:{val}>{}</c:{val}>",
                reference(&s.vals, values.as_deref(), true)
            );
            match group {
                Group::Scatter { smooth, .. } => {
                    let _ = write!(series, "<c:smooth val=\"{}\"/>", u8::from(smooth));
                }
                Group::Line { .. } => series.push_str("<c:smooth val=\"0\"/>"),
                Group::Bubble => {
                    if let Some(sizes) = &s.sizes {
                        let _ = write!(
                            series,
                            "<c:bubbleSize>{}</c:bubbleSize>",
                            reference(sizes, points(sizes).as_deref(), true)
                        );
                    }
                    series.push_str("<c:bubble3D val=\"0\"/>");
                }
                _ => {}
            }
            series.push_str("</c:ser>");
        }
        let labels = format!("<c:dLbls>{NO_LABELS}</c:dLbls>");
        let pie_labels = format!("<c:dLbls>{NO_LABELS}<c:showLeaderLines val=\"1\"/></c:dLbls>");
        let (ax1, ax2, ax3) = ("111111111", "222222222", "333333333");
        let axes = format!("<c:axId val=\"{ax1}\"/><c:axId val=\"{ax2}\"/>");
        let grouping_of = |plain: &str| match grouping {
            Grouping::Stacked => "stacked".to_string(),
            Grouping::Percent => "percentStacked".to_string(),
            Grouping::Plain => plain.to_string(),
        };
        let percent = grouping == Grouping::Percent;
        // (A 3-D line chart, and a 3-D area chart whose series are not
        // stacked, have an axis of their series.)
        let series_axis = matches!(
            (group, grouping),
            (Group::Line { three_d: true, .. }, _)
                | (Group::Area { three_d: true }, Grouping::Plain)
        );
        let third = if series_axis {
            format!("<c:axId val=\"{ax3}\"/>")
        } else {
            "<c:axId val=\"0\"/>".to_string()
        };
        let plot = match group {
            Group::Bar {
                across,
                three_d: false,
            } => {
                let gaps = match (grouping, across) {
                    (Grouping::Plain, false) => "<c:gapWidth val=\"219\"/><c:overlap val=\"-27\"/>",
                    (Grouping::Plain, true) => "<c:gapWidth val=\"182\"/>",
                    _ => "<c:gapWidth val=\"150\"/><c:overlap val=\"100\"/>",
                };
                format!(
                    "<c:barChart><c:barDir val=\"{}\"/><c:grouping val=\"{}\"/><c:varyColors \
                     val=\"0\"/>{series}{labels}{gaps}{axes}</c:barChart>",
                    if across { "bar" } else { "col" },
                    grouping_of("clustered")
                )
            }
            Group::Bar {
                across,
                three_d: true,
            } => format!(
                "<c:bar3DChart><c:barDir val=\"{}\"/><c:grouping val=\"{}\"/><c:varyColors \
                 val=\"0\"/>{series}{labels}<c:gapWidth val=\"150\"/><c:shape \
                 val=\"box\"/>{axes}{third}</c:bar3DChart>",
                if across { "bar" } else { "col" },
                grouping_of("clustered")
            ),
            Group::Line { three_d: false, .. } => format!(
                "<c:lineChart><c:grouping val=\"{}\"/><c:varyColors \
                 val=\"0\"/>{series}{labels}{}<c:smooth val=\"0\"/>{axes}</c:lineChart>",
                grouping_of("standard"),
                if markers { "<c:marker val=\"1\"/>" } else { "" }
            ),
            Group::Line { three_d: true, .. } => format!(
                "<c:line3DChart><c:grouping val=\"standard\"/><c:varyColors \
                 val=\"0\"/>{series}{labels}{axes}{third}</c:line3DChart>"
            ),
            Group::Pie { three_d: false } => format!(
                "<c:pieChart><c:varyColors val=\"1\"/>{series}{pie_labels}<c:firstSliceAng \
                 val=\"0\"/></c:pieChart>"
            ),
            Group::Pie { three_d: true } => {
                format!(
                    "<c:pie3DChart><c:varyColors val=\"1\"/>{series}{pie_labels}</c:pie3DChart>"
                )
            }
            Group::Doughnut => format!(
                "<c:doughnutChart><c:varyColors val=\"1\"/>{series}{pie_labels}<c:firstSliceAng \
                 val=\"0\"/><c:holeSize val=\"75\"/></c:doughnutChart>"
            ),
            Group::OfPie { bar } => format!(
                "<c:ofPieChart><c:ofPieType val=\"{}\"/><c:varyColors \
                 val=\"1\"/>{series}{pie_labels}<c:gapWidth val=\"100\"/><c:secondPieSize \
                 val=\"75\"/><c:serLines><c:spPr><a:ln w=\"9525\" cap=\"flat\" cmpd=\"sng\" \
                 algn=\"ctr\"><a:solidFill><a:schemeClr val=\"tx1\"><a:lumMod \
                 val=\"35000\"/><a:lumOff \
                 val=\"65000\"/></a:schemeClr></a:solidFill><a:round/></a:ln><a:effectLst/></c:\
                 spPr></c:serLines></c:ofPieChart>",
                if bar { "bar" } else { "pie" }
            ),
            Group::Area { three_d: false } => format!(
                "<c:areaChart><c:grouping val=\"{}\"/><c:varyColors \
                 val=\"0\"/>{series}{labels}{axes}</c:areaChart>",
                grouping_of("standard")
            ),
            Group::Area { three_d: true } => format!(
                "<c:area3DChart><c:grouping val=\"{}\"/><c:varyColors \
                 val=\"0\"/>{series}{labels}{axes}{third}</c:area3DChart>",
                grouping_of("standard")
            ),
            Group::Scatter { smooth, .. } => format!(
                "<c:scatterChart><c:scatterStyle val=\"{}\"/><c:varyColors \
                 val=\"0\"/>{series}{labels}{axes}</c:scatterChart>",
                if smooth { "smoothMarker" } else { "lineMarker" }
            ),
            Group::Radar { filled, .. } => format!(
                "<c:radarChart><c:radarStyle val=\"{}\"/><c:varyColors \
                 val=\"0\"/>{series}{labels}{axes}</c:radarChart>",
                if filled { "filled" } else { "marker" }
            ),
            Group::Bubble => format!(
                "<c:bubbleChart><c:varyColors val=\"0\"/>{series}{labels}<c:bubbleScale \
                 val=\"100\"/><c:showNegBubbles val=\"0\"/>{axes}</c:bubbleChart>"
            ),
        };
        let line = |color: &str| {
            format!(
                "<a:ln w=\"9525\" cap=\"flat\" cmpd=\"sng\" algn=\"ctr\">{color}<a:round/></a:ln>"
            )
        };
        let scaling = "<c:scaling><c:orientation val=\"minMax\"/></c:scaling><c:delete val=\"0\"/>";
        let ticks = "<c:majorTickMark val=\"none\"/><c:minorTickMark val=\"none\"/><c:tickLblPos \
                     val=\"nextTo\"/>";
        let grid = format!(
            "<c:majorGridlines><c:spPr>{}<a:effectLst/></c:spPr></c:majorGridlines>",
            line(GRAY)
        );
        let text = tx_pr(900, "-60000000", lang);
        // The title of an axis: turned when the axis is at the left.
        let axis_title = |title: &Option<String>, pos: &str| match title {
            Some(t) if !t.is_empty() => {
                title_xml(t, 1000, if pos == "l" { "-5400000" } else { "0" }, lang)
            }
            _ => String::new(),
        };
        let across = matches!(group, Group::Bar { across: true, .. });
        let area = matches!(group, Group::Area { .. });
        let axes_xml = if pie {
            String::new()
        } else if xy {
            let own = format!("<c:spPr><a:noFill/>{}<a:effectLst/></c:spPr>", line(GRAY25));
            format!(
                "<c:valAx><c:axId val=\"{ax1}\"/>{scaling}<c:axPos val=\"b\"/>{grid}{}<c:numFmt \
                 formatCode=\"General\" sourceLinked=\"1\"/>{ticks}{own}{text}<c:crossAx \
                 val=\"{ax2}\"/><c:crosses val=\"autoZero\"/><c:crossBetween \
                 val=\"midCat\"/></c:valAx><c:valAx><c:axId val=\"{ax2}\"/>{scaling}<c:axPos \
                 val=\"l\"/>{grid}{}<c:numFmt formatCode=\"General\" \
                 sourceLinked=\"1\"/>{ticks}{own}{text}<c:crossAx val=\"{ax1}\"/><c:crosses \
                 val=\"autoZero\"/><c:crossBetween val=\"midCat\"/></c:valAx>",
                axis_title(&self.category_title, "b"),
                axis_title(&self.value_title, "l")
            )
        } else {
            let cat_ticks = if area {
                "<c:majorTickMark val=\"out\"/><c:minorTickMark val=\"none\"/><c:tickLblPos \
                 val=\"nextTo\"/>"
            } else {
                ticks
            };
            let (cat_pos, val_pos) = if across { ("l", "b") } else { ("b", "l") };
            let series_axis = if series_axis {
                format!(
                    "<c:serAx><c:axId val=\"{ax3}\"/>{scaling}<c:axPos \
                     val=\"b\"/>{ticks}<c:spPr><a:noFill/>{}<a:effectLst/></c:spPr>{text}<c:\
                     crossAx val=\"{ax2}\"/><c:crosses val=\"autoZero\"/></c:serAx>",
                    line(GRAY)
                )
            } else {
                String::new()
            };
            format!(
                "<c:catAx><c:axId val=\"{ax1}\"/>{scaling}<c:axPos val=\"{cat_pos}\"/>{}<c:numFmt \
                 formatCode=\"General\" \
                 sourceLinked=\"1\"/>{cat_ticks}<c:spPr><a:noFill/>{}<a:effectLst/></c:\
                 spPr>{text}<c:crossAx val=\"{ax2}\"/><c:crosses val=\"autoZero\"/><c:auto \
                 val=\"1\"/><c:lblAlgn val=\"ctr\"/><c:lblOffset val=\"100\"/><c:noMultiLvlLbl \
                 val=\"0\"/></c:catAx><c:valAx><c:axId val=\"{ax2}\"/>{scaling}<c:axPos \
                 val=\"{val_pos}\"/>{grid}{}<c:numFmt formatCode=\"{}\" \
                 sourceLinked=\"1\"/>{ticks}{NONE}{text}<c:crossAx val=\"{ax1}\"/><c:crosses \
                 val=\"autoZero\"/><c:crossBetween val=\"{}\"/></c:valAx>{series_axis}",
                axis_title(&self.category_title, cat_pos),
                line(GRAY),
                axis_title(&self.value_title, val_pos),
                if percent { "0%" } else { "General" },
                if area { "midCat" } else { "between" }
            )
        };
        let title = match &self.title {
            ChartTitle::None => "<c:autoTitleDeleted val=\"1\"/>".to_string(),
            ChartTitle::Auto => format!(
                "<c:title><c:overlay val=\"0\"/>{NONE}{}</c:title><c:autoTitleDeleted val=\"0\"/>",
                tx_pr(1400, "0", lang)
            ),
            ChartTitle::Text(t) => {
                format!(
                    "{}<c:autoTitleDeleted val=\"0\"/>",
                    title_xml(t, 1400, "0", lang)
                )
            }
        };
        // What a 3-D chart is seen from, and its walls.
        let wall = "<c:thickness \
                    val=\"0\"/><c:spPr><a:noFill/><a:ln><a:noFill/></a:ln><a:effectLst/><a:sp3d/\
                    ></c:spPr>";
        let view = match group {
            Group::Pie { three_d: true } => "<c:view3D><c:rotX val=\"30\"/><c:rotY \
                                             val=\"0\"/><c:depthPercent val=\"100\"/><c:rAngAx \
                                             val=\"0\"/></c:view3D>"
                .to_string(),
            Group::Bar { three_d: true, .. } => "<c:view3D><c:rotX val=\"15\"/><c:rotY \
                                                 val=\"20\"/><c:depthPercent \
                                                 val=\"100\"/><c:rAngAx val=\"1\"/></c:view3D>"
                .to_string(),
            Group::Line { three_d: true, .. } | Group::Area { three_d: true } => {
                "<c:view3D><c:rotX val=\"15\"/><c:rotY val=\"20\"/><c:depthPercent \
                 val=\"100\"/><c:rAngAx val=\"0\"/><c:perspective val=\"30\"/></c:view3D>"
                    .to_string()
            }
            _ => String::new(),
        };
        let view = if view.is_empty() {
            view
        } else {
            format!(
                "{view}<c:floor>{wall}</c:floor><c:sideWall>{wall}</c:sideWall><c:\
                 backWall>{wall}</c:backWall>"
            )
        };
        let legend = match &self.legend {
            None => String::new(),
            Some(pos) => format!(
                "<c:legend><c:legendPos val=\"{}\"/><c:overlay val=\"0\"/>{NONE}{}</c:legend>",
                match pos.as_str() {
                    "b" | "t" | "l" | "r" | "tr" => pos.as_str(),
                    _ => kind.legend(),
                },
                tx_pr(900, "0", lang)
            ),
        };
        format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<c:chartSpace \
             xmlns:c=\"{C_NS}\" xmlns:a=\"{A_NS}\" xmlns:r=\"{R_NS}\"><c:date1904 \
             val=\"0\"/><c:lang val=\"{lang}\"/><c:roundedCorners \
             val=\"0\"/><c:chart>{title}{view}<c:plotArea><c:layout/>{plot}{axes_xml}{NONE}</c:\
             plotArea>{legend}<c:plotVisOnly val=\"1\"/><c:dispBlanksAs \
             val=\"gap\"/></c:chart><c:spPr><a:solidFill><a:schemeClr \
             val=\"bg1\"/></a:solidFill>{}<a:effectLst/></c:spPr><c:txPr><a:bodyPr/><a:lstStyle/\
             ><a:p><a:pPr><a:defRPr/></a:pPr><a:endParaRPr \
             lang=\"{lang}\"/></a:p></c:txPr><c:printSettings><c:headerFooter/><c:pageMargins \
             b=\"0.75\" l=\"0.7\" r=\"0.7\" t=\"0.75\" header=\"0.3\" \
             footer=\"0.3\"/><c:pageSetup/></c:printSettings></c:chartSpace>",
            line(GRAY)
        )
    }
}

// ------------------------------------------------------- the source's cells

/// `Sheet1!$B$2:$B$5` (`$B$2` for one cell), the sheet quoted as formulas
/// quote it.
fn reference_to(sheet: &str, r: RangeRef) -> String {
    let cell = |c: CellRef| format!("${}${}", gridcraft_core::col_to_letters(c.col), c.row + 1);
    let area = if r.is_single() {
        cell(r.start)
    } else {
        format!("{}:{}", cell(r.start), cell(r.end))
    };
    format!("{}!{area}", gridcraft_core::addr::quote_sheet(sheet))
}

/// The series of a chart of the cells `range` of the sheet named `sheet`,
/// and whether they are its rows. `cell`: what the cell of a row and a
/// column (from 0) is.
///
/// As Excel 2021 takes them: a first row with a text right of its first cell
/// holds the names (of series in columns) and a first column with a text or
/// a date below it the categories; an empty top left cell makes both
/// headings. The series are the columns of the data unless it is wider than
/// tall (`by_rows` None), or as `by_rows` says. A scatter or bubble chart:
/// without a column of categories, the first column of the data is the x
/// values of the others; of a bubble chart, the columns after it go by two,
/// the values and the sizes.
pub fn series_of_source(
    sheet: &str,
    range: RangeRef,
    by_rows: Option<bool>,
    kind: ChartKind,
    cell: &dyn Fn(u32, u32) -> SourceCell,
) -> (Vec<ChartSeries>, bool) {
    let xy = kind.xy();
    let (r0, c0, r1, c1) = (
        range.start.row,
        range.start.col,
        range.end.row,
        range.end.col,
    );
    let (h, w) = (range.height(), range.width());
    let corner = h > 1 && w > 1 && cell(r0, c0) == SourceCell::Empty;
    let from = if w > 1 { c0 + 1 } else { c0 };
    let mut head_row = h > 1 && (corner || (from..=c1).any(|c| cell(r0, c) == SourceCell::Text));
    let top = r0 + u32::from(head_row);
    let mut head_col = w > 1
        && (corner
            || (top..=r1).any(|r| matches!(cell(r, c0), SourceCell::Text | SourceCell::Date)));
    // (Headings alone are data.)
    if head_row && top > r1 {
        head_row = false;
    }
    if head_col && c0 + 1 > c1 {
        head_col = false;
    }
    let (top, left) = (r0 + u32::from(head_row), c0 + u32::from(head_col));
    let rows = by_rows.unwrap_or((r1 - top + 1) < (c1 - left + 1));
    let at = |r: u32, c: u32| RangeRef::cell(CellRef::new(r, c));
    let span = |a: (u32, u32), b: (u32, u32)| {
        reference_to(
            sheet,
            RangeRef::new(CellRef::new(a.0, a.1), CellRef::new(b.0, b.1)),
        )
    };
    // The lines (rows or columns) of the series, in the other direction
    // from `first` to `last`; `head`: the line of the names of the points.
    let (lines, first, last, names, head): (Vec<u32>, u32, u32, bool, Option<u32>) = if rows {
        (
            (top..=r1).collect(),
            left,
            c1,
            head_col,
            head_row.then_some(r0),
        )
    } else {
        (
            (left..=c1).collect(),
            top,
            r1,
            head_row,
            head_col.then_some(c0),
        )
    };
    let along = |line: u32| {
        if rows {
            span((line, first), (line, last))
        } else {
            span((first, line), (last, line))
        }
    };
    let name_of = |line: u32| {
        names.then(|| {
            SeriesName::Cells(reference_to(
                sheet,
                if rows { at(line, c0) } else { at(r0, line) },
            ))
        })
    };
    // (The x values: the first line of the data.)
    let x_line = (xy && head.is_none() && lines.len() > 1).then(|| lines[0]);
    let cats = |_: u32| match (x_line, head) {
        (Some(x), _) => Some(Categories::Cells(along(x))),
        (None, Some(h)) => Some(Categories::Cells(along(h))),
        (None, None) => None,
    };
    let data: Vec<u32> = lines.into_iter().filter(|l| Some(*l) != x_line).collect();
    let mut out = Vec::new();
    if kind.bubble() {
        for pair in data.chunks(2) {
            out.push(ChartSeries {
                name:  name_of(pair[0]),
                cats:  cats(pair[0]),
                vals:  along(pair[0]),
                sizes: pair.get(1).map(|l| along(*l)),
            });
        }
    } else {
        for line in data {
            out.push(ChartSeries {
                name:  name_of(line),
                cats:  cats(line),
                vals:  along(line),
                sizes: None,
            });
        }
    }
    (out, rows)
}

impl Workbook {
    /// The index of the sheet named so (as Excel compares names).
    fn chart_sheet(&self, name: &str) -> Option<usize> {
        let lower = name.to_lowercase();
        self.sheet_collection()
            .iter()
            .position(|s| s.name().to_lowercase() == lower)
    }

    /// The cells a series of a chart refers to (`Sheet1!$B$2:$B$5`; several
    /// areas in parentheses), as the chart reads them: down a column or
    /// along a row (of an area more than one cell wide and tall, its last
    /// column or row), with the values the cells of the model hold. `sheet`:
    /// the sheet of a reference without one. None when they cannot be read
    /// (another workbook, a sheet that is not there, a name).
    #[must_use]
    pub fn chart_points(&self, sheet: usize, reference: &str) -> Option<Vec<ChartPoint>> {
        let text = reference.trim().trim_start_matches('=');
        let text = text
            .strip_prefix('(')
            .and_then(|t| t.strip_suffix(')'))
            .unwrap_or(text);
        let mut out = Vec::new();
        for area in text.split(',') {
            let (name, body) = gridcraft_core::split_sheet(area.trim());
            let at = match name {
                Some(s) => self.chart_sheet(&s)?,
                None => sheet,
            };
            let range = RangeRef::parse(&body.replace('$', ""))
                .filter(|r| r.count() <= super::chart::MAX_POINTS as u64)?;
            let cells = self.sheet(at).ok()?.cell_collection();
            let mut by: HashMap<(u32, u32), ChartPoint> = HashMap::new();
            cells.visit_block(
                range.start.row + 1,
                range.end.row + 1,
                range.start.col + 1,
                range.end.col + 1,
                |col, row, cell| {
                    let point = ChartPoint {
                        number: match cell.raw_value() {
                            CellRawValue::Numeric(n) => Some(*n),
                            _ => None,
                        },
                        text:   cell.formatted_value(),
                        format: cell
                            .style()
                            .number_format()
                            .map(|f| f.format_code().to_string())
                            .unwrap_or_default(),
                    };
                    by.insert((row - 1, col - 1), point);
                    true
                },
            );
            let get = |r: u32, c: u32| by.get(&(r, c)).cloned().unwrap_or_default();
            if range.width() == 1 || range.height() >= range.width() {
                out.extend((range.start.row..=range.end.row).map(|r| get(r, range.end.col)));
            } else {
                out.extend((range.start.col..=range.end.col).map(|c| get(range.end.row, c)));
            }
        }
        Some(out)
    }

    /// The part of a chart of the sheet (its XML), with the values the cells
    /// of the model hold; `lang`: the language of its texts (`ja-JP`).
    #[must_use]
    pub fn chart_xml(&self, sheet: usize, spec: &ChartSpec, lang: &str) -> String {
        spec.xml(&mut |r| self.chart_points(sheet, r), lang)
    }

    /// A chart put on the sheet: its id.
    ///
    /// # Errors
    ///
    /// When there is no such sheet, or the chart cannot be put there
    /// ([`crate::structs::drawing::spreadsheet::WorksheetDrawing::add_object`]).
    pub fn add_chart(
        &mut self,
        sheet: usize,
        sizes: &super::sizes::Sizes,
        spec: &ChartSpec,
        place: Option<ObjectPlace>,
        name: ObjectName,
        lang: &str,
    ) -> Result<u32, AddError> {
        let xml = self.chart_xml(sheet, spec, lang).into_bytes();
        let add = AddObject {
            object: NewObject::Chart { xml },
            place,
            name,
            id: None,
        };
        self.sheet_mut(sheet)
            .map_err(|_| AddError::NotFound)?
            .worksheet_drawing_mut()
            .add_object(sizes, &add)
    }

    /// The chart `id` of the sheet written again from `spec`.
    ///
    /// # Errors
    ///
    /// When there is no such sheet or chart.
    pub fn set_chart(
        &mut self,
        sheet: usize,
        id: u32,
        spec: &ChartSpec,
        lang: &str,
    ) -> Result<(), EditError> {
        let xml = self.chart_xml(sheet, spec, lang).into_bytes();
        self.sheet_mut(sheet)
            .map_err(|_| EditError::NotFound)?
            .worksheet_drawing_mut()
            .set_chart_xml(id, xml)
    }
}

impl Worksheet {
    /// The chart `id` of the sheet; None when there is none, or it is one
    /// that is not made here ([`ChartSpec::read`]).
    #[must_use]
    pub fn chart_spec(&self, id: u32) -> Option<ChartSpec> {
        ChartSpec::read(&self.worksheet_drawing().chart_xml(id)?)
    }
}

impl ChartSpec {
    /// A chart of the kind of the cells `range` of the sheet, with Excel's
    /// title and legend: its series as Excel takes them of the source of a
    /// chart ([`series_of_source`]).
    #[must_use]
    pub fn from_source(
        book: &Workbook,
        sheet: usize,
        range: RangeRef,
        by_rows: Option<bool>,
        kind: ChartKind,
    ) -> ChartSpec {
        let Ok(ws) = book.sheet(sheet) else {
            return ChartSpec::new(kind, Vec::new());
        };
        let cell = |row: u32, col: u32| match ws.cell((col + 1, row + 1)) {
            None => SourceCell::Empty,
            Some(c) => match c.raw_value() {
                CellRawValue::Empty => SourceCell::Empty,
                CellRawValue::Numeric(_) => {
                    let date = c.style().number_format().is_some_and(|f| {
                        gridcraft_numfmt::NumberFormat::parse_cached(f.format_code()).is_date()
                    });
                    if date {
                        SourceCell::Date
                    } else {
                        SourceCell::Number
                    }
                }
                CellRawValue::String(s) if s.is_empty() => SourceCell::Empty,
                _ => SourceCell::Text,
            },
        };
        ChartSpec::new(
            kind,
            series_of_source(ws.name(), range, by_rows, kind, &cell).0,
        )
    }
}
