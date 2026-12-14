//! Charts made and changed through [`ChartSpec`]: the part written of each
//! kind is well-formed XML whose elements come in the order the schema of
//! charts gives them (which Excel insists on), reads back as the same spec,
//! holds the values of the model's cells, and survives the file.

use std::io::{
    Cursor,
    Read,
};

use gridcraft_core::RangeRef;
use umya_spreadsheet::{
    Workbook,
    drawingml::{
        chart_spec::{
            Categories,
            ChartKind,
            ChartSeries,
            ChartSpec,
            ChartTitle,
            SeriesName,
        },
        sizes::Sizes,
    },
    new_file,
    reader,
    structs::drawing::spreadsheet::{
        ObjectName,
        ObjectPlace,
    },
    tree::{
        Element,
        Tree,
    },
    writer,
};

/// A workbook with a table of data on its first sheet: names in row 1,
/// categories in column A, numbers in B2:E5.
fn book() -> Workbook {
    let mut book = new_file();
    let ws = book.sheet_mut(0).unwrap();
    for (i, name) in ["東京", "大阪", "名古屋", "福岡"].iter().enumerate() {
        ws.cell_mut((i as u32 + 2, 1)).set_value_string(*name);
    }
    for (r, month) in ["1月", "2月", "3月", "4月"].iter().enumerate() {
        let row = r as u32 + 2;
        ws.cell_mut((1, row)).set_value_string(*month);
        for c in 0..4u32 {
            ws.cell_mut((c + 2, row))
                .set_value_number(f64::from((r as u32 + 1) * 10 + c));
        }
    }
    book
}

fn source() -> RangeRef {
    RangeRef::parse("A1:E5").unwrap()
}

/// The order of the children of the elements of a chart part, as the schema
/// has them (those written here).
fn order(name: &str) -> Option<&'static [&'static str]> {
    Some(match name {
        "chartSpace" => &[
            "date1904",
            "lang",
            "roundedCorners",
            "chart",
            "spPr",
            "txPr",
            "printSettings",
        ],
        "chart" => &[
            "title",
            "autoTitleDeleted",
            "pivotFmts",
            "view3D",
            "floor",
            "sideWall",
            "backWall",
            "plotArea",
            "legend",
            "plotVisOnly",
            "dispBlanksAs",
        ],
        "view3D" => &[
            "rotX",
            "hPercent",
            "rotY",
            "depthPercent",
            "rAngAx",
            "perspective",
        ],
        "floor" | "sideWall" | "backWall" => &["thickness", "spPr"],
        "title" => &["tx", "layout", "overlay", "spPr", "txPr"],
        "legend" => &[
            "legendPos",
            "legendEntry",
            "layout",
            "overlay",
            "spPr",
            "txPr",
        ],
        "barChart" => &[
            "barDir",
            "grouping",
            "varyColors",
            "ser",
            "dLbls",
            "gapWidth",
            "overlap",
            "serLines",
            "axId",
        ],
        "bar3DChart" => &[
            "barDir",
            "grouping",
            "varyColors",
            "ser",
            "dLbls",
            "gapWidth",
            "gapDepth",
            "shape",
            "axId",
        ],
        "lineChart" => &[
            "grouping",
            "varyColors",
            "ser",
            "dLbls",
            "dropLines",
            "hiLowLines",
            "upDownBars",
            "marker",
            "smooth",
            "axId",
        ],
        "line3DChart" | "area3DChart" => &[
            "grouping",
            "varyColors",
            "ser",
            "dLbls",
            "dropLines",
            "gapDepth",
            "axId",
        ],
        "areaChart" => &[
            "grouping",
            "varyColors",
            "ser",
            "dLbls",
            "dropLines",
            "axId",
        ],
        "pieChart" => &["varyColors", "ser", "dLbls", "firstSliceAng"],
        "pie3DChart" => &["varyColors", "ser", "dLbls"],
        "doughnutChart" => &["varyColors", "ser", "dLbls", "firstSliceAng", "holeSize"],
        "ofPieChart" => &[
            "ofPieType",
            "varyColors",
            "ser",
            "dLbls",
            "gapWidth",
            "splitType",
            "splitPos",
            "custSplit",
            "secondPieSize",
            "serLines",
        ],
        "scatterChart" => &["scatterStyle", "varyColors", "ser", "dLbls", "axId"],
        "radarChart" => &["radarStyle", "varyColors", "ser", "dLbls", "axId"],
        "bubbleChart" => &[
            "varyColors",
            "ser",
            "dLbls",
            "bubble3D",
            "bubbleScale",
            "showNegBubbles",
            "sizeRepresents",
            "axId",
        ],
        "catAx" => &[
            "axId",
            "scaling",
            "delete",
            "axPos",
            "majorGridlines",
            "minorGridlines",
            "title",
            "numFmt",
            "majorTickMark",
            "minorTickMark",
            "tickLblPos",
            "spPr",
            "txPr",
            "crossAx",
            "crosses",
            "crossesAt",
            "auto",
            "lblAlgn",
            "lblOffset",
            "tickLblSkip",
            "tickMarkSkip",
            "noMultiLvlLbl",
        ],
        "valAx" => &[
            "axId",
            "scaling",
            "delete",
            "axPos",
            "majorGridlines",
            "minorGridlines",
            "title",
            "numFmt",
            "majorTickMark",
            "minorTickMark",
            "tickLblPos",
            "spPr",
            "txPr",
            "crossAx",
            "crosses",
            "crossesAt",
            "crossBetween",
            "majorUnit",
            "minorUnit",
            "dispUnits",
        ],
        "serAx" => &[
            "axId",
            "scaling",
            "delete",
            "axPos",
            "majorGridlines",
            "minorGridlines",
            "title",
            "numFmt",
            "majorTickMark",
            "minorTickMark",
            "tickLblPos",
            "spPr",
            "txPr",
            "crossAx",
            "crosses",
            "crossesAt",
            "tickLblSkip",
            "tickMarkSkip",
        ],
        "dLbls" => &[
            "showLegendKey",
            "showVal",
            "showCatName",
            "showSerName",
            "showPercent",
            "showBubbleSize",
            "separator",
            "showLeaderLines",
        ],
        "dPt" => &[
            "idx",
            "invertIfNegative",
            "marker",
            "bubble3D",
            "explosion",
            "spPr",
        ],
        "numCache" => &["formatCode", "ptCount", "pt"],
        "strCache" | "strLit" => &["ptCount", "pt"],
        _ => return None,
    })
}

/// The order of the children of a series, by the group it is in.
fn series_order(group: &str) -> &'static [&'static str] {
    match group {
        "barChart" | "bar3DChart" => &[
            "idx",
            "order",
            "tx",
            "spPr",
            "invertIfNegative",
            "pictureOptions",
            "dPt",
            "dLbls",
            "trendline",
            "errBars",
            "cat",
            "val",
            "shape",
        ],
        "lineChart" | "line3DChart" => &[
            "idx",
            "order",
            "tx",
            "spPr",
            "marker",
            "dPt",
            "dLbls",
            "trendline",
            "errBars",
            "cat",
            "val",
            "smooth",
        ],
        "pieChart" | "pie3DChart" | "doughnutChart" | "ofPieChart" => &[
            "idx",
            "order",
            "tx",
            "spPr",
            "explosion",
            "dPt",
            "dLbls",
            "cat",
            "val",
        ],
        "areaChart" | "area3DChart" => &[
            "idx",
            "order",
            "tx",
            "spPr",
            "pictureOptions",
            "dPt",
            "dLbls",
            "trendline",
            "errBars",
            "cat",
            "val",
        ],
        "scatterChart" => &[
            "idx",
            "order",
            "tx",
            "spPr",
            "marker",
            "dPt",
            "dLbls",
            "trendline",
            "errBars",
            "xVal",
            "yVal",
            "smooth",
        ],
        "radarChart" => &[
            "idx", "order", "tx", "spPr", "marker", "dPt", "dLbls", "cat", "val",
        ],
        "bubbleChart" => &[
            "idx",
            "order",
            "tx",
            "spPr",
            "invertIfNegative",
            "dPt",
            "dLbls",
            "trendline",
            "errBars",
            "xVal",
            "yVal",
            "bubbleSize",
            "bubble3D",
        ],
        other => panic!("a series in {other}"),
    }
}

fn in_order(node: Element<'_>, parent: &str, what: &str) {
    let list = if node.name() == "ser" {
        Some(series_order(parent))
    } else {
        order(node.name())
    };
    if let Some(list) = list {
        let mut at = 0;
        for child in node.elements() {
            let i = list
                .iter()
                .position(|n| *n == child.name())
                .unwrap_or_else(|| {
                    panic!(
                        "{what}: <{}> is not a child of <{}>",
                        child.name(),
                        node.name()
                    )
                });
            assert!(
                i >= at,
                "{what}: <{}> comes too late in <{}>",
                child.name(),
                node.name()
            );
            at = i;
        }
    }
    for child in node.elements() {
        in_order(child, node.name(), what);
    }
}

/// The chart part of the spec, checked: well-formed, in the schema's order,
/// its axes referring to one another.
fn checked(book: &Workbook, spec: &ChartSpec) -> String {
    let what = spec.kind.name();
    let xml = book.chart_xml(0, spec, "ja-JP");
    let tree = Tree::read(xml.as_bytes()).unwrap_or_else(|| panic!("{what}: not well-formed"));
    let root = tree.top().unwrap();
    assert_eq!(root.name(), "chartSpace");
    in_order(root, "", what);
    let plot = root.path(&["chart", "plotArea"]).unwrap();
    let axes: Vec<&str> = plot
        .elements()
        .filter(|c| c.name().ends_with("Ax"))
        .map(|a| a.val("axId").unwrap())
        .collect();
    let group = plot
        .elements()
        .find(|c| c.name().ends_with("Chart"))
        .unwrap();
    let used: Vec<&str> = group
        .children("axId")
        .map(|a| a.attr("val").unwrap())
        .filter(|a| *a != "0")
        .collect();
    assert_eq!(used, axes, "{what}: the axes of the group");
    for axis in plot.elements().filter(|c| c.name().ends_with("Ax")) {
        assert!(
            axes.contains(&axis.val("crossAx").unwrap()),
            "{what}: crossAx"
        );
    }
    xml
}

/// The spec with its legend where Excel puts the legend of a new chart of
/// the kind (as it is read back).
fn settled(spec: &ChartSpec) -> ChartSpec {
    let mut spec = spec.clone();
    if spec.legend.as_deref() == Some("") {
        let radar = spec.kind.name().starts_with("radar");
        spec.legend = Some(if radar { "t" } else { "b" }.to_string());
    }
    spec
}

#[test]
fn every_kind_is_written_in_order_and_read_back() {
    let book = book();
    for kind in ChartKind::all() {
        assert_eq!(ChartKind::parse(kind.name()), Some(kind));
        assert_eq!(ChartKind::of_xl(kind.xl()), Some(kind));
        // As Excel takes the source.
        let spec = ChartSpec::from_source(&book, 0, source(), None, kind);
        assert!(!spec.series.is_empty(), "{}", kind.name());
        let xml = checked(&book, &spec);
        assert_eq!(
            ChartSpec::read(&xml),
            Some(settled(&spec)),
            "{}",
            kind.name()
        );
        // With all that can be said of one.
        let mut full = spec.clone();
        full.title = ChartTitle::Text("売上 <1>\n2 行目".to_string());
        full.legend = Some("r".to_string());
        if !kind.pie() {
            full.category_title = Some("月".to_string());
            full.value_title = Some("金額 & 数".to_string());
        }
        full.series[0].name = Some(SeriesName::Text("A & B".to_string()));
        if !kind.xy() {
            full.series[0].cats = Some(Categories::Texts(vec![
                "P1".into(),
                "P2".into(),
                String::new(),
                "P4".into(),
            ]));
        }
        let xml = checked(&book, &full);
        assert_eq!(
            ChartSpec::read(&xml),
            Some(settled(&full)),
            "{}",
            kind.name()
        );
        // Without a title, a legend, names or categories.
        let mut bare = spec.clone();
        bare.title = ChartTitle::None;
        bare.legend = None;
        for s in &mut bare.series {
            s.name = None;
            s.cats = None;
        }
        let xml = checked(&book, &bare);
        assert_eq!(
            ChartSpec::read(&xml),
            Some(settled(&bare)),
            "{}",
            kind.name()
        );
    }
}

#[test]
fn the_series_of_a_source() {
    let book = book();
    let spec = ChartSpec::from_source(&book, 0, source(), None, ChartKind::Column);
    assert_eq!(spec.series.len(), 4);
    assert_eq!(
        spec.series[0],
        ChartSeries {
            name:  Some(SeriesName::Cells("Sheet1!$B$1".to_string())),
            cats:  Some(Categories::Cells("Sheet1!$A$2:$A$5".to_string())),
            vals:  "Sheet1!$B$2:$B$5".to_string(),
            sizes: None,
        }
    );
    // By rows.
    let spec = ChartSpec::from_source(&book, 0, source(), Some(true), ChartKind::Line);
    assert_eq!(
        spec.series[1],
        ChartSeries {
            name:  Some(SeriesName::Cells("Sheet1!$A$3".to_string())),
            cats:  Some(Categories::Cells("Sheet1!$B$1:$E$1".to_string())),
            vals:  "Sheet1!$B$3:$E$3".to_string(),
            sizes: None,
        }
    );
    // Numbers alone, for a bubble chart: x, then values and sizes by two.
    let spec = ChartSpec::from_source(
        &book,
        0,
        RangeRef::parse("B2:E5").unwrap(),
        Some(false),
        ChartKind::Bubble,
    );
    assert_eq!(
        spec.series,
        vec![
            ChartSeries {
                name:  None,
                cats:  Some(Categories::Cells("Sheet1!$B$2:$B$5".to_string())),
                vals:  "Sheet1!$C$2:$C$5".to_string(),
                sizes: Some("Sheet1!$D$2:$D$5".to_string()),
            },
            ChartSeries {
                name:  None,
                cats:  Some(Categories::Cells("Sheet1!$B$2:$B$5".to_string())),
                vals:  "Sheet1!$E$2:$E$5".to_string(),
                sizes: None,
            },
        ]
    );
}

#[test]
fn the_cache_holds_the_cells_of_the_model() {
    let book = book();
    let spec = ChartSpec::from_source(&book, 0, source(), None, ChartKind::Column);
    let xml = book.chart_xml(0, &spec, "en-US");
    let tree = Tree::read(xml.as_bytes()).unwrap();
    let ser = tree.top().unwrap().find("ser").unwrap();
    let texts = |n: Element<'_>| -> Vec<String> {
        n.find_all("v")
            .into_iter()
            .map(|v| v.text().into_owned())
            .collect()
    };
    assert_eq!(texts(ser.child("tx").unwrap()), ["東京"]);
    assert_eq!(
        texts(ser.child("cat").unwrap()),
        ["1月", "2月", "3月", "4月"]
    );
    assert_eq!(texts(ser.child("val").unwrap()), ["10", "20", "30", "40"]);
    assert!(ser.child("val").unwrap().child("numRef").is_some());
    assert!(xml.contains("<c:lang val=\"en-US\"/>"));
    // A reference that cannot be read is written without a cache.
    let points = book.chart_points(0, "Nope!$A$1");
    assert!(points.is_none());
    assert_eq!(
        book.chart_points(0, "(Sheet1!$B$2:$B$3,Sheet1!$B$5)")
            .unwrap()
            .len(),
        3
    );
}

fn round(book: &Workbook) -> (Workbook, Vec<u8>) {
    let mut out = Cursor::new(Vec::new());
    writer::xlsx::write_writer(book, &mut out).unwrap();
    let bytes = out.into_inner();
    (
        reader::xlsx::read_reader(Cursor::new(bytes.clone())).unwrap(),
        bytes,
    )
}

#[test]
fn a_chart_put_on_a_sheet_is_in_the_file_and_changed() {
    let mut book = book();
    let sizes = Sizes::of(
        book.sheet(0).unwrap(),
        &umya_spreadsheet::metrics::ShownFonts::plain("游ゴシック", 11.0),
    );
    let spec = settled(&ChartSpec::from_source(
        &book,
        0,
        source(),
        None,
        ChartKind::LineMarkers,
    ));
    let place = ObjectPlace::Cells {
        from_col: 6,
        from_row: 1,
        to_col:   12,
        to_row:   14,
    };
    let id = book
        .add_chart(
            0,
            &sizes,
            &spec,
            Some(place),
            ObjectName::Given("売上のグラフ".to_string()),
            "ja-JP",
        )
        .unwrap();
    let pie = settled(&ChartSpec::new(
        ChartKind::Pie3D,
        vec![spec.series[0].clone()],
    ));
    let second = book
        .add_chart(
            0,
            &sizes,
            &pie,
            None,
            ObjectName::Numbered("グラフ".to_string()),
            "ja-JP",
        )
        .unwrap();
    assert_ne!(id, second);
    assert_eq!(book.sheet(0).unwrap().chart_spec(id).as_ref(), Some(&spec));

    let (mut read, bytes) = round(&book);
    let frames = read.sheet(0).unwrap().worksheet_drawing().chart_frames();
    assert_eq!(frames.len(), 2, "{frames:?}");
    assert_eq!(frames[0], (id, "売上のグラフ".to_string()));
    assert_eq!(read.sheet(0).unwrap().chart_spec(id).as_ref(), Some(&spec));
    assert_eq!(
        read.sheet(0).unwrap().chart_spec(second).as_ref(),
        Some(&pie)
    );
    // The parts are the file's.
    let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
    for name in ["xl/charts/chart1.xml", "xl/charts/chart2.xml"] {
        let mut text = String::new();
        zip.by_name(name)
            .unwrap()
            .read_to_string(&mut text)
            .unwrap();
        assert!(ChartSpec::read(&text).is_some(), "{name}");
    }

    // Changed: another kind, a title, the values as they are now.
    read.sheet_mut(0)
        .unwrap()
        .cell_mut("B2")
        .set_value_number(99);
    let mut changed = spec.clone();
    changed.kind = ChartKind::BarStacked;
    changed.title = ChartTitle::Text("変更後".to_string());
    read.set_chart(0, id, &changed, "ja-JP").unwrap();
    let (again, _) = round(&read);
    let ws = again.sheet(0).unwrap();
    assert_eq!(ws.chart_spec(id).as_ref(), Some(&changed));
    let xml = ws.worksheet_drawing().chart_xml(id).unwrap();
    assert!(xml.contains("<c:v>99</c:v>"), "{xml}");
    assert_eq!(ws.chart_spec(second).as_ref(), Some(&pie));
}

#[test]
fn charts_not_made_here_are_not_read() {
    // Two groups in one plot area.
    let book = book();
    let spec = ChartSpec::from_source(&book, 0, source(), None, ChartKind::Column);
    let xml = book.chart_xml(0, &spec, "ja-JP");
    let combined = xml.replace(
        "<c:catAx>",
        "<c:lineChart><c:grouping val=\"standard\"/><c:axId val=\"111111111\"/><c:axId \
         val=\"222222222\"/></c:lineChart><c:catAx>",
    );
    assert!(ChartSpec::read(&combined).is_none());
    // Values written in the chart.
    let literal = xml
        .replacen(
            "<c:val><c:numRef><c:f>Sheet1!$B$2:$B$5</c:f><c:numCache>",
            "<c:val><c:numLit>",
            1,
        )
        .replacen("</c:numCache></c:numRef></c:val>", "</c:numLit></c:val>", 1);
    assert_ne!(literal, xml);
    assert!(ChartSpec::read(&literal).is_none());
    assert!(ChartSpec::read("<not a chart").is_none());
}
