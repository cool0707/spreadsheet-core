# spreadsheet-core

xlsx / xlsm を読み書きする Rust のライブラリと、Excel 互換の数式の計算エンジン。
[umya-spreadsheet](https://github.com/MathNya/umya-spreadsheet) 3.1.1 のフォークで、xljs（`cool0707/xljs`）と RAS（`cool0707/ras`）が共有するブックの読み書きと計算をここにまとめる。
xljs や RAS がブックのファイル（zip の中の XML）を自分で読み書きする代わりに、ここに足して両方から使う。

- **Excel が保存したものを保存で落とさない**: 本家が保存で落としていたグラフ・ピボットテーブル・コントロール・SmartArt・VBA の署名・テーマ・図形の細部などを、モデルに読むか読んだまま持って書き戻す（3 章）。
- **Excel と同じ編集**: 行・列の挿入と削除・シートのコピーでの参照の付け替え、図形・グラフ・フォームコントロール・ActiveX コントロールの追加と編集、名前の定義の編集（2 章）。
- **数式の計算**: 約 490 のワークシート関数、動的配列（スピル）、LET・LAMBDA、依存関係による再計算を持つ計算エンジン（`gridcraft/`。1.3・2.10）。日本語の Excel に合わせてある（和暦・漢数字の表示形式、`LENB` などのバイト単位の関数、`ASC`・`JIS`・`NUMBERSTRING` など）。
- **VBA**: `vbaProject.bin` の読み書き（2.2）。

クレートの名前は `umya-spreadsheet`、版は 3.1 系のまま（xljs・RAS が crates.io の `umya-spreadsheet` を `[patch.crates-io]` で差し替えて使うため）。
リポジトリは 2026-12 に `cool0707/umya-spreadsheet` から spreadsheet-core に改名した（GitHub は古い URL を新しい URL に転送する）。

## 1. 使い方

### 1.1 入れ方

crates.io には出していない。git で取る:

```toml
[dependencies]
umya-spreadsheet = { git = "https://github.com/cool0707/spreadsheet-core", branch = "main" }
# 数式を計算するとき
gridcraft-calc = { git = "https://github.com/cool0707/spreadsheet-core", branch = "main" }
gridcraft-model = { git = "https://github.com/cool0707/spreadsheet-core", branch = "main" }
gridcraft-core = { git = "https://github.com/cool0707/spreadsheet-core", branch = "main" }
# umya-spreadsheet のブックを、写さずにそのまま計算するとき（1.3、2.11）
spreadsheet-calc = { git = "https://github.com/cool0707/spreadsheet-core", branch = "main" }
```

crates.io の `umya-spreadsheet = "3.1"` に依存するクレート（またはその依存先）で使うなら、依存はそのままにして差し替える（xljs・RAS はこちら）:

```toml
[patch.crates-io]
umya-spreadsheet = { git = "https://github.com/cool0707/spreadsheet-core", branch = "main" }
```

機能（features）は本家と同じ: `js`（WebAssembly）、`image/png` など。
計算エンジンは深く再帰するので、開発ビルドでも最適化する（このリポジトリの `Cargo.toml` の `[profile.dev.package.gridcraft-*]` を写す。2.10）。

API の説明は `cargo doc --open` で見る（docs.rs のものは本家のもので、このフォークで足したものが無い）。

### 1.2 読み書き

```rust
// 読む
let path = std::path::Path::new("./tests/test_files/aaa.xlsx");
let mut book = umya_spreadsheet::reader::xlsx::read(path).unwrap();

// 新しいブック
let mut book = umya_spreadsheet::new_file();

// 書く
let path = std::path::Path::new("./tests/result_files/bbb.xlsx");
umya_spreadsheet::writer::xlsx::write(&book, path).unwrap();

// パスワードを付けて書く
umya_spreadsheet::writer::xlsx::write_with_password(&book, path, "password").unwrap();
// 既にあるファイルにパスワードを付ける
let from_path = std::path::Path::new("./tests/test_files/aaa.xlsx");
umya_spreadsheet::writer::xlsx::set_password(from_path, path, "password").unwrap();
```

セルの値:

```rust
let mut book = umya_spreadsheet::new_file();
// 書く（シートは名前か番号で）
book.sheet_by_name_mut("Sheet1").unwrap().cell_mut("A1").set_value("TEST1");
book.sheet_mut(0).unwrap().cell_mut((1, 2)).set_value_number(42); // (列, 行)。1 から数える
// 読む（セルが無ければ None）
let value = book.sheet_by_name("Sheet1").unwrap().cell("A1").map(|c| c.value());
```

範囲を動かす・書式・関数に渡す:

```rust
// A1:A3 を 10 行下・2 列右へ
book.sheet_by_name_mut("Sheet1").unwrap().move_range("A1:A3", 10, 2);

// 塗りつぶしを赤に
let style = book.sheet_by_name_mut("Sheet1").unwrap().style_mut("A1");
style.set_background_color(umya_spreadsheet::Color::COLOR_RED_STR);

// ブックを関数に渡す
fn update_excel(book: &mut umya_spreadsheet::Workbook) {
    book.sheet_by_name_mut("Sheet2").unwrap().cell_mut("A1").set_value("Test");
}
let _ = book.new_sheet("Sheet2");
update_excel(&mut book);
```

グラフを足す:

```rust
use gridcraft_core::RangeRef;
use umya_spreadsheet::drawingml::{
    chart_spec::{ChartKind, ChartSpec},
    sizes::{DefaultFont, Sizes},
};
use umya_spreadsheet::structs::drawing::spreadsheet::{ObjectName, ObjectPlace};

// シート 0 の A1:B10（1 行目が系列の名前、A 列が項目）の折れ線グラフを D2:K16 に置く。
let source = RangeRef::parse("A1:B10").unwrap();
let spec = ChartSpec::from_source(&book, 0, source, None, ChartKind::Line);
let sizes = Sizes::of(book.sheet(0).unwrap(), DefaultFont::YU_GOTHIC_11);
let place = ObjectPlace::Cells { from_col: 4, from_row: 2, to_col: 11, to_row: 16 };
let name = ObjectName::Numbered("グラフ".to_string());
let id = book.add_chart(0, &sizes, &spec, Some(place), name, "ja-JP").unwrap();
```

印刷の余白: `PageMargins::has_left()`（`has_right`・`has_top`・`has_bottom`・`has_header`・`has_footer` も）で、設定していない余白と 0 を設定した余白を見分ける。書くときは設定した値をそのまま書き、設定していない余白だけ Excel の既定値にする。

### 1.3 数式の計算

このクレートは数式を文字列として読み書きするだけで、計算はしない（`Cell::formula` と、保存されていた結果の値）。
計算は同じリポジトリの計算エンジン（`gridcraft/`。2.10）でする。エンジンは umya-spreadsheet に依存せず、自分のブック（`gridcraft_model::Workbook`）か、`BookInfo`・`BookRead`・`BookWrite` トレイトを実装したホストのブックを計算する。

エンジンだけで計算する:

```rust
use gridcraft_calc::Calc;
use gridcraft_core::{CellRef, Value};
use gridcraft_model::{Cell, Formula, Workbook};

let mut wb = Workbook::new(); // シートは "Sheet1" の 1 枚
let a1 = CellRef::parse("A1").unwrap();
let a3 = CellRef::parse("A3").unwrap();
let sheet = wb.sheet_mut(0).unwrap();
sheet.set_cell(a1, Cell::value(Value::Number(2.0)));
sheet.set_cell(CellRef::parse("A2").unwrap(), Cell::value(Value::Number(3.0)));
sheet.set_cell(a3, Cell::formula(Formula::new("=SUM(A1:A2)*10")));

let mut calc = Calc::new();
calc.rebuild(&wb); // 依存関係を作る
calc.recalc_all(&mut wb);
assert_eq!(wb.sheet(0).unwrap().value(a3), Value::Number(50.0));

// セルを変えたら、変えたセルを渡す。それに依存するものだけを計算し直す
wb.sheet_mut(0).unwrap().set_cell(a1, Cell::value(Value::Number(5.0)));
calc.cells_changed(&mut wb, &[(0, a1)]);
assert_eq!(wb.sheet(0).unwrap().value(a3), Value::Number(80.0));
```

umya-spreadsheet のブックを計算する（いちばん簡単な形: セルをエンジンのブックに写して計算し、結果を数式の値として書き戻す）:

```rust
use std::sync::Arc;

use gridcraft_calc::Calc;
use gridcraft_core::{CellRef, Value};
use gridcraft_model::{Cell, Formula, Sheet};
use umya_spreadsheet::CellRawValue;

let mut book = umya_spreadsheet::new_file();
let ws = book.sheet_mut(0).unwrap();
ws.cell_mut("A1").set_value_number(2);
ws.cell_mut("A2").set_value_number(3);
ws.cell_mut("A3").set_formula("SUM(A1:A2)*10");

// umya のセルを計算エンジンのブックに写す
let mut wb = gridcraft_model::Workbook::new();
wb.sheets.clear();
let mut formulas = Vec::new(); // (シート, 列, 行)
for (i, ws) in book.sheet_collection().iter().enumerate() {
    let mut sheet = Sheet::new(ws.name());
    for (col, row, cell) in ws.cells() {
        let value = if cell.is_formula() {
            formulas.push((i, col, row));
            Cell::formula(Formula::new(cell.formula()))
        } else {
            Cell::value(match cell.raw_value() {
                CellRawValue::Numeric(n) => Value::Number(*n),
                CellRawValue::Bool(b) => Value::Bool(*b),
                CellRawValue::Empty => continue,
                _ => Value::Text(cell.value().as_ref().into()),
            })
        };
        sheet.set_cell(CellRef::new(row - 1, col - 1), value); // エンジンは 0 から数える
    }
    wb.sheets.push(Arc::new(sheet));
}

let mut calc = Calc::new();
calc.rebuild(&wb);
calc.recalc_all(&mut wb);

// 結果を数式の値として umya のセルに書き戻す
for (i, col, row) in formulas {
    let value = wb.sheet(i).unwrap().value(CellRef::new(row - 1, col - 1));
    let cell = book.sheet_mut(i).unwrap().existing_cell_mut((col, row)).unwrap();
    match value {
        Value::Number(n) => cell.set_formula_result_number(n),
        Value::Bool(b) => cell.set_formula_result_bool(b),
        Value::Text(t) => cell.set_formula_result_string(t.as_ref()),
        _ => cell, // エラー・配列（スピル）などは省略
    };
}
assert_eq!(book.sheet(0).unwrap().cell("A3").unwrap().value(), "50");
```

- 名前の定義・テーブル・1904 年方式・反復計算の設定なども計算に効く。写すときは `gridcraft_model::Workbook` の `names`・`date_system`・`calc` などにも入れる。
- 大きいブックでセルを写したくないときは、ホストのブックに `gridcraft_calc::BookInfo`（シート・名前・テーブルなどセルでないもの）・`BookRead`（セルとスピルの読み取り）・`BookWrite`（計算結果の書き込み）を実装し、`Calc::rebuild`・`recalc_all`・`cells_changed` に渡す。
  数式を保存せずに評価するだけ（条件付き書式・入力規則など）なら `BookRead` までを実装し、`Calc::evaluate`・`evaluate_expr`・`evaluate_bounded` に渡す（時刻・ホストの関数・乱数の状態は `Calc` のものを使い、`Calc` は変えない）。
  エンジンは解析済みの数式と依存関係だけを持つ。
- **umya-spreadsheet のブックは、この 3 つのトレイトの実装がすでにある**（`spreadsheet-calc`。2.11）。RAS はこれで umya-spreadsheet のブックを直に計算する。計算の状態はすべてブックが持つ（結果はセル、解析済みの数式は `CellFormula::parsed`、スピルは `Worksheet::spills`、計算の設定は `calcPr`）。ホストがブックの外に持つものはない:

  ```rust
  use std::sync::Arc;
  use gridcraft_calc::{BookRead, Calc};
  use gridcraft_core::{CellRef, Value};
  use gridcraft_model::Formula;
  use spreadsheet_calc::{Grid, GridRef, file_formula};

  let mut book = umya_spreadsheet::new_file();
  // 計算させる数式には、解析済みの数式を持たせる（CellFormula::parsed。2.9）。
  // ファイルから読んだブックは spreadsheet_calc::load がまとめてそうする。
  let ws = book.sheet_mut(0).unwrap();
  ws.cell_mut("A1").set_value_number(20);
  let f = Arc::new(Formula::new("=SEQUENCE(3)*A1"));
  ws.cell_mut("B1").cell_value_mut().set_formula_obj(file_formula(&f));

  let mut calc = Calc::new();
  calc.recalc_all(&mut Grid(&mut book));
  // 結果はブックのセルに入る。スピルした値はセルには入らず、シートの `spills()` にある。
  let view = GridRef(&book);
  assert_eq!(view.value(0, CellRef::new(2, 1)), Value::Number(60.0)); // B3
  assert!(book.sheet(0).unwrap().cell("B3").is_none());
  // 保存しない評価（条件付き書式など）は GridRef で。
  assert_eq!(calc.evaluate(&view, 0, CellRef::new(0, 3), "=SUM(B1#)"), Value::Number(120.0));
  // 保存の前に、数式をファイルの形にする（動的配列の印と範囲）。スピルした値は書き出しがセルとして書く。
  // spreadsheet_calc::save_formulas(&mut book, functions, &mut names);
  ```

  名前・テーブル・結合セル・フィルター・行の非表示・書式を変えたときに、アダプタへ知らせることはない（そのつどブックから答える）。エンジンの依存関係は、シート・名前・テーブルを変えたら作り直す（`Calc::rebuild`）。INDIRECT・OFFSET・名前・テーブルを使う数式は、評価したときに読んだ範囲を依存関係として覚え、それが変わったときだけ計算し直す（Excel のように毎回は計算しない）。TODAY は日付が変わったときだけ、NOW・RAND などは毎回計算し直す。ファイルの値のまま読んだブック（計算せずに `Calc::rebuild` したもの）は、まだ読んだ範囲を覚えていない数式と TODAY の数式を最初の計算ですべて評価するため、ホストは空き時間に `Calc::learn_pending` を呼んで少しずつ覚えさせられる（値は書き込まない。TODAY はすべてが今日の値と同じときだけ今日計算済みとみなす）。
- 乱数の種（`Calc::seed`）、`NOW()`・`TODAY()` の時刻（`Calc::fixed_now`）、ホストが定義する関数（`Calc::user_functions`）、計算で値の変わったセルの一覧（`Calc::changes`）、`LENB` などが全角を 2 バイトと数えるか（`Calc::dbcs`。日本語の Excel なら `true`）も設定できる。
- 作り・変えたところ・更新の手順は [gridcraft/README.md](gridcraft/README.md)。

## 2. 対応状況

| 機能 | 中身 | 詳しく |
| --- | --- | --- |
| 読み込み | xlsx, xlsm（すべて読む・シートを遅れて読む） | 1.2 |
| 書き出し | xlsx, xlsm、csv、パスワード付き | 1.2 |
| ワークシート | 読む・作る・コピー（Excel と同じく参照を付け替える）・名前の変更 | 3.2 |
| セルの値 | 読む・書く・表示形式を適用した値。数式の文字列と保存された結果 | 1.2 |
| 数式の計算 | 約 490 の関数、動的配列（スピル）、LET・LAMBDA、テーブルの構造化参照、再計算、日本語の Excel の関数と表示形式 | 1.3・2.10 |
| セルの書式 | 読む・書く。差分書式・セルのスタイル・`quotePrefix` など | 2.1・3.2 |
| 行・列 | 読む・書く・列の幅の自動調整。挿入と削除で参照・範囲・描画・コントロールを Excel と同じく動かす（元に戻すための範囲の保存も） | 2.1・3.2 |
| グラフ | 読む・書く・作る・変える（`ChartSpec`: 39 種類、系列・タイトル・凡例・軸のタイトル）。読んだグラフの部品は保存で落とさず、XML を差し替えられる | 2.4 |
| 図形・画像・グループ | 読む・作る・複製・編集（位置・文字・塗り・線・効果・重なり順・削除）。モデルが読まないもの（SmartArt など）も保存で落とさない | 2.3・2.4・2.8 |
| フォームコントロール・ActiveX コントロール | 読む・作る・編集（位置・文字・設定・書式・削除） | 2.5・2.6 |
| 埋め込みオブジェクト | 読む・書く（Word・PowerPoint なども） | 3.1 |
| 名前の定義 | スコープを指定した追加・検索・編集・削除、マクロを登録した名前の属性 | 2.1 |
| VBA | `vbaProject.bin` の読み書き（モジュールのソース・保護・ユーザーフォーム）、署名を保つ | 2.2 |
| テーブル・フィルター | 読む・書く。スタイルのオプション、集計行、色・アイコンのフィルター | 2.1 |
| 印刷の設定 | 余白・ページ設定・ヘッダー・フッター（先頭ページと偶数ページも）・枠線 | 1.2・2.1 |
| ふりがな・エラーチェックの無視・書き込みのパスワードなど | 読む・設定する | 2.1 |
| 保存で落ちないもの | ピボットテーブル、スライサー、外部リンク、接続とクエリ、テーマ、カスタム XML など | 3 章 |

### 2.1 モデルから読めるもの

以前は xljs や RAS がファイルを開き直して読んでいた。今はこのクレートのモデルが読んで持ち、保存でも書き戻す。

| 読めるもの | API |
|---|---|
| 1904 年方式 | `Workbook::date1904` |
| 標準のスタイルのフォント（読む・設定する。保存で最初のフォントとして書く）、セルに書式がないときの書式 | `Workbook::default_font` / `set_default_font` / `normal_style` |
| ブックが定義するテーブルスタイルと、その差分書式 | `Workbook::table_styles` / `default_table_style` / `differential_format`。差分書式の未指定と「オフ」を区別するのは `Font::bold_value` など |
| テーブルの見出し行の数・集計行の数式・ほかの属性。名前付きスタイルのオプション（縞模様など）を正しく読む | `Table::header_row_count` / `TableColumn::totals_row_formula` / `unknown`（読まない属性） |
| 印刷の設定（`pageSetup` の属性、印刷する枠線・行列番号） | `PageSetup::has_fit_to_width` / `black_and_white` / `page_order` / `first_page_number` / `draft` / `cell_comments` / `errors`、`PrintOptions::grid_lines` / `headings` |
| ヘッダー・フッター: 先頭ページと偶数ページのもの、奇数と偶数で変える・先頭ページだけ変える・文書に合わせて拡大縮小・余白に合わせて配置 | `HeaderFooter::first_header` / `even_footer` など、`different_odd_even` / `different_first` / `scale_with_doc` / `align_with_margins` と、それぞれの `set_` |
| グループの集計行・集計列の位置（`outlinePr`） | `Worksheet::outline_properties` / `set_outline_properties`（`OutlineProperties::summary_below` / `summary_right` など） |
| シートの表示（枠線、行列番号、ゼロ値、右から左、数式、枠線の色、アウトライン記号） | `SheetView::show_grid_lines` などと `remove_pane`。`showGridLines` がないときは「表示する」と読む |
| ブックのウィンドウ（シート見出し・スクロールバー） | `WorkbookView::show_sheet_tabs` |
| ほかのファイルの場所へのハイパーリンク（アドレスと場所の両方） | `Hyperlink::target_location` |
| テーブルの列を後ろから減らす（テーブルのサイズ変更） | `Table::truncate_columns` |
| シートをフィルター モード（`sheetPr/@filterMode`。詳細フィルターで行を隠したシート）にする・外す | `Worksheet::filter_mode` / `set_filter_mode` |
| 組み込みのセルのスタイル「ハイパーリンク」（`builtinId="8"`）。ないブックには Excel と同じ形（標準のフォントに下線とテーマのリンクの色、標準のスタイルの配置）で足す。戻り値は `Style::set_format_id` に渡すスタイルの番号 | `Workbook::hyperlink_style` |
| ハイパーリンクはシートが範囲ごとに持つ（Excel は範囲に 1 つのリンクを付け、結合セルのリンクは結合した範囲を持つ）。セルのどれからも引け、付けると範囲に重なるリンクを丸ごと外す（Excel の「リンクの挿入」）。行・列の挿入・削除、`move_range` / `copy_range` でセルと一緒に動く。セルの `hyperlink` / `hyperlink_mut` / `set_hyperlink` / `remove_hyperlink` はなくした | `Hyperlink::range` / `set_range`、`Worksheet::hyperlinks` / `hyperlinks_mut` / `hyperlink(セル)` / `set_hyperlink` / `remove_hyperlinks(範囲)` |
| フィルターの条件（値・比較・トップテン・色・アイコン）と、条件で言えない絞り込み | `FilterColumn::criteria` / `is_filtered`（`FilterCriteria::Color` / `Icon`）、`set_color` / `set_icon`。色の絞り込みに使う差分書式は `Workbook::add_differential_format` で足す。日付のグループなどは読んだまま書き戻す |
| シートのアンカー（`xdr:absoluteAnchor`）の図形・画像・グループ | `WorksheetDrawing::absolute_anchor_collection` / `_mut`（`AbsoluteAnchor::position` / `extent` / `shape` / `picture` / `group_shape` など）。行・列の挿入と削除では動かない |
| 図形を印刷するか・ロックするか、代替テキスト、画像やコネクタのマクロ | `ClientData`、`NonVisualDrawingProperties::description` / `title`、`Picture::set_macro` |
| 「'」を付けて入力した文字列、ピボットのボタン | `Style::quote_prefix` / `pivot_button` |
| VBA プロジェクトの署名 | `Workbook::has_vba_signature`。プロジェクトを置き換えると消える |
| フォームコントロールと ActiveX コントロールの VML の図形（読んだまま持つもの）と、描画の図形がどのコントロールの写しか | `Worksheet::vml_controls` / `vml_controls_mut`（`VmlControlShape::shape_id` / `object_type` / `anchor` / `formulas` / `client_value` / `set_client_value` / `style` / `xml` / `tree` / `tree_mut`）、`NonVisualDrawingProperties::control_shape_id` |
| シートのコントロール（`controls`）と、その部品（フォームコントロールのプロパティ、ActiveX の部品とデータ） | `Worksheet::sheet_controls` / `sheet_controls_mut`（`SheetControl::name` / `properties`（`ControlProperties`・`ControlAnchor`）/ `form`（`FormControlProperties::get` / `set`）/ `part`（`ActiveXPart::class_id` / `persistence` / `data` / `set_data`））。`linkedCell`・`listFillRange` とプロパティの数式（`fmlaLink` など）は数式の書き換えで変わる |
| ふりがなの設定（種類・配置・フォント）: シートの既定と文字列ごと。ふりがなを表示するセル・行・列 | `Worksheet::phonetic_properties` / `set_phonetic_properties`、`CellValue::phonetic_properties` / `set_phonetic_properties` / `set_phonetic_runs`（`PhoneticProperties`・`PhoneticType`・`PhoneticAlignment`）、`Cell` / `Row` / `Column::set_show_phonetic` |
| 書き込みのパスワードと読み取り専用の推奨（`fileSharing`） | `Workbook::file_sharing` / `file_sharing_mut`（`FileSharing::set_password`・`check_password`・`set_read_only_recommended`。パスワードは Excel 2013 以降と同じ SHA-512。Excel 2007 の `reservationPassword` も確かめられる） |
| ファイルを書いたアプリケーションの版（`fileVersion`） | `Workbook::file_version` / `set_file_version`。新しいブックは Excel のもの（`FileVersion::excel`） |
| エラーチェックを無視するセル（`ignoredErrors`） | `Worksheet::ignored_errors` / `ignored_errors_mut` / `add_ignored_error`（`IgnoredError`・`IgnoredErrorKind`）。行・列の挿入と削除で範囲が動き、すべて消えたものは消す |
| シートを開いたときに全部を計算し直すか（`sheetCalcPr`） | `Worksheet::full_calc_on_load` / `set_full_calc_on_load` |
| 名前の定義: スコープ（ブックかシート）を指定した追加・検索・削除、すべての名前とスコープ、コメント・マクロを名前として登録したもの（`function`・`vbProcedure`・`xlm`・関数の分類・ショートカットキー・説明など） | `Workbook::add_defined_name` / `defined_name` / `defined_name_mut` / `remove_defined_name` / `all_defined_names`、`DefinedName::comment` / `set_comment` / `function` / `set_function` などと `attribute` / `set_attribute`、名前に使えるかは `is_valid_defined_name`。名前はブックの 1 つのリスト（`Workbook::defined_names`）に持ち、スコープは `localSheetId` で決まる（シートは名前を持たない）。参照先は文字列（`DefinedName::text` / `set_text`） |
| 表示形式が Excel の組み込みのもの（ID だけで書く）か、ファイルが `numFmts` で定義したものか（組み込みの ID でも定義したものは、そのファイルの書き方で表示する） | `NumberingFormat::is_built_in` |
| ヘッダー・フッターの絵（`legacyDrawingHF` の VML の図形と画像）: 区画（`LH`・`CFFIRST` など）・名前・大きさ・画像 | `Worksheet::header_footer_pictures` / `set_header_footer_pictures`（`HeaderFooterPicture`）。`&G` は文字の側（`HeaderFooter`） |
| ほかのブックへのリンク（`externalLinks`）: リンク先（書いてあるとおり、`file:///` の絶対パス）、保存したことのないブック、シートの名前、保持する値、読み直せなかったこと | `Workbook::external_links` / `set_external_links`（`ExternalLink`・`ExternalCell`・`ExternalValue`）。並べ替え・追加・削除・リンク先と値の変更。数式の `[1]` は変えない |
| セルに配置した画像（リッチ値）: セルの値のメタデータ（`vm`）が指すリッチ値と、その画像・代替テキスト。`IMAGE("https://…")` は画像なし | `Workbook::rich_value_of` / `cell_pictures`（`CellPicture`） |
| セルを読まずにブックを読む（シートの行と共有文字列を飛ばす。描画・コントロール・メモ・保護・入力規則・名前などは読む）。書こうとすると `XlsxError::CellsLeftOut` | `reader::xlsx::read_reader_without_cells`、`Workbook::cells_left_out` |
| シートがフィルターで絞り込まれて表示されているか（`sheetPr/@filterMode`） | `Worksheet::filter_mode` |
| 列の幅・行の高さを既定のフォントから: 数字の幅・セルの余白・行の高さ（游ゴシック 11 と Calibri 11 は Excel の値、ほかは仮の表）、ファイルの幅と Excel の「列の幅」（`ColumnWidth`）とピクセルの換算、シートの標準の幅と既定の行の高さ。幅のない列（`Column::has_width` が偽）はシートの標準の幅で書き、何も持たない列は書かない。シートに既定の行の高さがなければフォントのものを書く | `metrics::FontMetrics`、`Workbook::font_metrics`、`Worksheet::column_width` / `set_column_width` / `default_column_px` / `default_row_height`、`Column::has_width` / `remove_width` |
| シートの描画を、指す部品（画像・グラフ・SmartArt）ごと名前で引ける形で（ブックを書き出さずに） | `drawingml::model::SheetDrawing`（`of(ws, &theme)`・`drawing`・`drawing_rels`・`bytes`。`Package` を実装） |

### 2.2 xljs と RAS が共有するモジュール

| モジュール | 中身 | 使うところ |
|---|---|---|
| `tree` | 書き換えて書き戻せる XML の木（`Tree`）と、型付きの構造体が読まない子要素・属性の欄（`Unknown`）。2.3。読むだけの部品（描画・グラフ・VML・テーマ、xljs の開いていないブックの部品）も同じ木で読み、局所名で見る `Element`（子・属性・`val`・`path`・`find`・`find_all`・文字）で読む。読み方は 3 つ（どれも深さ 256 より下は捨てる）: `Tree::read`（整形式だけ）、`Tree::read_partial`（読めたところまで）、`Tree::read_lenient`（読めたところまでで、終了タグを照合しない。終了タグのない `<br>` は空の要素として読む。VML 用）。流し読みの途中の 1 つの要素は `Tree::read_subtree`、開始タグだけは `Tree::of_start` | このクレートの中（読んだまま持つもの）。`VmlControlShape::tree`・`ShapeProperties::unknown` などから読める。読むだけの部品は xljs `src/xml.rs`（再エクスポート）、RAS `view/xml.rs` |
| `drawingml::geometry` | 図形の形。ECMA-376 の既定の図形とワードアートの文字の変形の定義（`src/drawingml/presets.zip`）、ガイドの式、フリーフォームのパスを評価して SVG のパスにする | xljs の印刷、RAS の `ras book view` |
| `drawingml::color` | テーマの色、色の変換（`lumMod` など）、塗り、スタイルの参照。Office の既定のテーマの色の表は `structs::drawing::ColorScheme`（`NAMES`・`OFFICE`・`office_color`）の 1 つで、既定のテーマ（`Theme::default_value`）もそこから作る | 同上 |
| `drawingml::anchor` | アンカーとセルの位置、`xfrm` | 同上 |
| `drawingml::chart` | グラフの自動の色（`colorsN.xml`）、系列の参照、キャッシュの値 | 同上 |
| `drawingml::chart_spec` | グラフを作る・変える（`ChartSpec`。2.4） | RAS |
| `drawingml::package` | 部品のパスの解決、リレーション、`Package` トレイト（プログラムが部品の XML の引き方 `xml` を実装し、`rels`・`sheet_part`・テーマの色を得る） | 同上 |
| `drawingml::sizes` | シートの列の幅・行の高さのピクセル（`Sizes`。既定のフォントの数字の幅から）と、点とアンカーのマーカー（セルとオフセット）の行き来 | 描画のオブジェクトの編集（2.3）、RAS |
| `drawingml::controls` | シートのフォームコントロールと ActiveX コントロール（と埋め込みオブジェクト）を読む: 種類・名前・位置・文字とフォント・リンクするセル・リストの範囲・チェックの状態・値・マクロ。モデルから読む（`controls_of`。2.8）: シートの `controls`、`ctrlProps`、VML、描画の中の写し（`Control::apply_mirror`）を突き合わせ、ActiveX は保存された中身（MS-OFORMS）から読む（ストリームの解析は `structs/activex_stream.rs` の 1 本で、コントロールの編集と共用）。読むだけ（書くのは読んだまま持つ部品） | RAS のブックの表示（`view/controls.rs` が描く） |
| `vba` | `vbaProject.bin` の読み書き: CFB、MS-OVBA の圧縮と展開、`dir` ストリーム、モジュールのソースとコードページ、p-code なしの書き出し、プロジェクトの保護、VBA のストンピングの検出、ユーザーフォームのデザイナ ストレージ。`.xls` の `_VBA_PROJECT_CUR` も読める（`VbaProject::read_storage`） | xljs `src/vba`、RAS `crates/ras-ovba` |

- 図形の定義の作り直し方は `tools/preset-shapes/make.py`。
- 図形やコントロールを HTML や SVG に描くところは、xljs と RAS でそれぞれに持つ。描く先が違う（xljs は印刷、RAS は画面）。
- フォームコントロールと ActiveX コントロールは、4 つの部品を型付きの欄と知らない木で持つ: シートの `controls`（`SheetControls`。`controlPr` と `anchor` は型付き）、
  フォームコントロールのプロパティ（`ctrlProps`。`FormControlProperties`: スキーマの属性を順に）、ActiveX の部品とデータ（`ActiveXPart`。クラスと保存の仕方、`.bin`）、
  VML の図形（`Worksheet::vml_controls`。`VmlControlShape` の木と `x:ClientData` の設定の読み書き）、描画の写し（3 の仕組み）。読んで描くのは `drawingml::controls`。
  変えるのは `Worksheet::edit_control`（2.5）、新しく作るのは `Workbook::add_form_control` / `add_activex_control`（2.6）。
- 描画のオブジェクトとコントロールを指す 2 つの番号は型で分ける: `ShapeId`（VML の図形の番号。`_x0000_s1025` の 1025。シートの `control/@shapeId`・`oleObject/@shapeId`、
  写しの `a14:compatExt/@spid`。コントロール・埋め込みオブジェクト・メモの枠）と `ObjectId`（描画のオブジェクトの `cNvPr/@id`。図形・絵・グラフの枠・グループとその中のもの・コントロールの写し）。
  コントロールの写しは両方を持ち、Excel は同じ値で書くので、`u32` のままだと片方を他方として渡せてしまう（2026-12-13 まではそうだった）。
  `ShapeId` を受けて返すもの: `Worksheet::edit_control`・`control_named`・`control_text`、`SheetControl::shape_id`・`SheetControls::get` / `get_mut` / `remove`、`Control::shape_id`、
  `embedded_shape_ids`、`spid_number`、`VmlControlShape::shape_id`、`NonVisualDrawingProperties::control_shape_id`（写しでなければ None）・`set_control_shape_id`、
  `add_form_control` / `add_activex_control` の戻り値、`NewFormControl::shape`。`ObjectId` を受けて返すもの: `Which::Id`、`ListedObject::id`、`AddObject::id`、`CopyOf::id`、
  `add_object`・`duplicate_object`・`Workbook::add_chart` の戻り値、`object_ids`、`chart_frames`、`chart_xml`・`set_chart_xml`・`Workbook::set_chart`・`Worksheet::chart_spec`。
  `ListedObject::control` はコントロールの写しのときにそのコントロールの `ShapeId`。ファイルの属性をそのまま映す構造体の値（`NonVisualDrawingProperties::id` など）は `u32` のまま。
- RAS の `crates/ras-ovba` には、バイトを保つ OPC パッケージの操作が残る。`pack` / `unpack`、シートの操作、`.xlsb` の読み取りなど。これらは変更のないパートを元のバイトのまま残すために、わざとこのクレートのモデルを通さない。

### 2.3 描画のオブジェクトの編集

RAS の `patch`（`ras book edit` の図形の編集）の規則を、このクレートのモデルの上に移したもの（ROADMAP の 74 の 3 段目）。
`WorksheetDrawing::edit_object(&Sizes, Which, &ObjectEdit) -> Result<(), EditError>`。オブジェクトは名前（最初のもの）か id（`cNvPr/@id`。グループの中のものも）で指す。
失敗したときは何も変えない（変えるアンカーの複製に対して行い、成功したら戻す）。

- 位置と大きさ（`ObjectPlace`: セルの範囲か、セルからのずれと幅・高さ。片方だけなら縦横の比を保つ）: アンカーのマーカー（1 つのセルのアンカーは大きさ、シートのアンカーは位置と大きさ）と `xfrm`（グラフの枠は持たない）。横向き（45〜135 度・225〜315 度）に回した図形のアンカーは、箱を 4 分の 1 回したもの。回して横向きになる・戻るときもアンカーを回す。
- 文字: 1 行 1 段落。最初の段落の `a:pPr` と最初のランの `a:rPr` を全部の段落が持つ。空の行は `a:endParaRPr`。文字の無い図形は新しい図形の本文（中央揃え）を作る。
- 塗り（色か無し。ほかの塗りはすべて消す）、線の色と太さ（`a:ln` の塗りは先頭）、回転（`rot`。0 は消す）と反転、調整ハンドル（`a:avLst` の `a:gd`）。グループは回転と反転だけ、コネクタは塗りが無い、グラフは書式を変えない。
- 効果: 影（`a:outerShdw`）・光彩・反射を設定するか消す。無いものは Excel の最初のプリセットから作る。色を変えると元の透明度を新しい色に移す。効果の一覧はスキーマの順に書く。変えるのは型付きの構造体（`EffectList` の `Glow`・`OuterShadow`・`Reflection`）で、色は `EffectColor::recolor` が、モデルの色（`a:prstClr`・`a:schemeClr`・`a:srgbClr`）か読んだままの色（`a:sysClr` など）の上で変える（透明度 `a:alpha` はほかの変換の後に書く）。光彩にはぼかし・角度・距離が無いので、与えても書かない。`a:effectDag` のものは変えない。
- テキスト ボックス（`a:bodyPr`）: 垂直方向の配置、折り返し、余白、はみ出し、図形を文字に合わせる（`a:spAutoFit`。ほかの自動調整は消す）。
- プロパティ: オブジェクトの位置関係（`editAs`。`twoCell` は書かない。1 つのセルのアンカーは 2 つのセルのアンカーにする）、印刷・ロック（`clientData` に「0」）、テキストのロック（`fLocksText`）、マクロ、表示（`hidden`）、名前。
- 重なり順: 最前面・前面・背面・最背面。描画の並び（`WorksheetDrawing::items()`。文書の順＝描く順）の中で動かす。
- 削除: アンカーごと。グループの中のものは、それが最後のものだったグループも消す（いちばん上ならアンカーごと）。
- グループの中のもの: グループの座標（`chOff`・`chExt`）で置き、はみ出したら外のグループを順に大きくし、いちばん上のアンカーも書き直す。位置関係・印刷・ロック・重なり順はグループのもの。
- シートのアンカー（`AbsoluteAnchor`）も、ほかのアンカーと同じくモデルの上で変える。位置関係を設定すると、同じ箱の 2 つのセルのアンカーにする。モデルが読まないオブジェクト（SmartArt など）のアンカーは、位置と大きさ・重なり順・名前・表示・プロパティ・削除を変え、オブジェクトの文字と書式は `EditError::NoFormat`。
- `mc:AlternateContent`（5 章）は、`Choice` と `Fallback` のアンカーすべてを同じようにモデルの上で変える（名前と id は最初のアンカーのもの）。以前（2026-12-10 まで）はアンカーごと木で持ち、位置と大きさ・重なり順・名前・表示・プロパティ・削除を木の上で変え、文字・書式は `EditError::KeptOnly` にしていた。
- グラフはアンカーを変え、グラフの部品は読んだまま書く（5 章）。グループの中の、モデルが読まないオブジェクト（グラフ・SmartArt）は `EditError::KeptOnly`。
- フォームコントロールと ActiveX コントロールは `EditError::Control`（シートのコントロールとして変える: 2.5）。

### 2.4 オブジェクトの追加・複製・グラフの部品

RAS の `patch` の図形・絵・グラフの作成と複製を、このクレートのモデルの上に移したもの（ROADMAP の 74 の (2)）。どれも Excel 2021 が作るものと同じ XML を作り、ほかのオブジェクトの上に置く。
新しいオブジェクトの id は、2 からで、どのオブジェクトも持たない最も小さいもの（グループの中のもの、コントロールの写しも数える）。失敗したときは何も変えない。

- `WorksheetDrawing::add_object(&Sizes, &AddObject) -> Result<ObjectId, AddError>`: 図形（`NewObject::Shape`。形・文字・反転。テキスト ボックスと線の既定の書式も）、
  絵（`NewObject::Picture`。PNG・JPEG・GIF・BMP の大きさを読む。1 つのセルのアンカー。部品の名前はブックで重ならないもの `Workbook::free_media_name(ext)`）、
  グラフ（`NewObject::Chart`。グラフの部品の XML はプログラムが作る。名前が重なると `AddError::NameTaken`）。名前は与えたものか、`ObjectName::Numbered(基)` で「基 id-1」。
  大きさを与えない図形と絵はそれぞれの既定の大きさ（`shape_size`・`picture_info`）、グラフは `CHART_SIZE`。
- `WorksheetDrawing::duplicate_object(&Sizes, Which, Option<ObjectPlace>, rename, base) -> Result<u32, AddError>`: 名前か id で指すオブジェクトを複製する。
  グループは中のものごと新しい id を振り、名前は「基 id-1」（基は `CopyOf` を受け取る関数が決める。最初のものだけ `rename`）、コネクタのつなぎ先（`stCxn`・`endCxn`）は複製した先に付け替える。
  置き場所は与えたものか、元の箱の 16 ピクセル右下。コントロール、グラフの枠、グラフの枠を持つもの・`mc:AlternateContent` は `AddError::NotCopied`。
- グラフの部品: `chart_frames()`（グラフの枠の id と名前）、`chart_xml(id)`（部品の XML）、`set_chart_xml(id, xml)`（部品を書き換える）。グラフは、読んだものも作ったものも「枠のアンカー（`xdr:graphicFrame` は読んだまま持つ木）+ グラフの部品」の 1 つの形で、型付きのグラフのモデル（`structs::Chart`・`drawing::charts`・`GraphicFrame`）はない（2026-12-12 から）。
- グラフを作る・変える（`drawingml::chart_spec`。RAS の `patch/chart.rs` から移したもの）: `ChartSpec`（種類 `ChartKind`・系列 `ChartSeries`・タイトル `ChartTitle`・凡例の位置・軸のタイトル）からグラフの部品を書き（`ChartSpec::xml`。RAS から移した 25 種類は Excel 2021 のリボンが作るものと同じ形、足した 14 種類はスキーマの順序どおり）、部品から読み戻す（`ChartSpec::read`。複合グラフ・株価・等高線など、ここで作れないグラフは `None`）。
  - 種類は 39（`ChartKind::all()`）: 縦棒・横棒（集合・積み上げ・100%、それぞれの 3-D）、折れ線（マーカー・積み上げ・3-D）、円・3-D 円・補助円付き円・補助縦棒付き円・ドーナツ、面（積み上げ・100%、それぞれの 3-D）、散布図 5 種、バブル、レーダー 3 種。名前（`name`・`parse`）、`XlChartType`（`xl`・`of_xl`）、Excel での呼び名（`label(japanese)`）。
  - 系列の名前はセル（`SeriesName::Cells`）か文字列（`SeriesName::Text`）、項目はセル（`Categories::Cells`）か文字列の並び（`Categories::Texts`。データ点の名前）、バブルの大きさは `sizes`。
  - `ChartSpec::from_source(&Workbook, sheet, RangeRef, by_rows, kind)`: 元データの範囲から Excel（`SetSourceData`）と同じ規則で系列を決める（`series_of_source`。先頭の行・列が見出しか、行と列のどちらが系列か。散布図は先頭の列が x、バブルはその後を 2 列ずつ値と大きさ）。セルの種類を自分で答えるホスト（まだ保存していない計算結果を持つ RAS）は `series_of_source` を直に呼ぶ。
  - `Workbook::add_chart(sheet, &Sizes, &ChartSpec, place, name, lang) -> id`、`Workbook::set_chart(sheet, id, &ChartSpec, lang)`、`Worksheet::chart_spec(id) -> Option<ChartSpec>`。キャッシュの値（`c:numCache`・`c:strCache`）はモデルのセルから埋める（`Workbook::chart_points`）。ホストが値を答えるときは `ChartSpec::xml(&mut points, lang)` と `add_object`・`set_chart_xml`。`lang` は文字の言語（`ja-JP`。既定のタイトル「グラフ タイトル」/「Chart Title」もこれで決まる）。
  - 変更は、`ChartSpec` が持つものから部品を書き直す: Excel で付けたそれ以外の設定（色・フォント・軸のオプション）は新しいグラフのものに戻る。
  - Excel での確認（作った各種類のグラフを修復なしで開くか）はまだしていない。`cargo run --example charts_all_kinds` が全種類のグラフを 1 つのブックに作る（`tests/result_files/charts_all_kinds.xlsx`）ので、それを Excel で開いて確かめる。テストはスキーマの子要素の順序・軸の相互参照・読み戻しを確かめている（`tests/chart_spec.rs`）。
- `Worksheet::control_named(name)`: 名前でコントロールの図形の番号を探す（シートの `controls`、無ければ描画の写し）。
- `Worksheet::listed_objects()` / `WorksheetDrawing::listed_objects()`: 描画のオブジェクトを Excel の `Shapes` の順に（`ListedObject`: id・名前・図形の文字・左上のセル・コントロールの写しならそのコントロールの図形の番号）。
  グループの中のものは並べない。埋め込みオブジェクトの写しも描画の中の位置に並ぶ。図形の文字は段落ごとに 1 行、改行（`a:br`）とフィールド（`a:fld`）も入れる（`Paragraph` は読まない子として持つ）。
  `Worksheet::control_text(shape_id)`: コントロールの見せる文字（フォームコントロールはテキスト ボックス、ActiveX はキャプション）。RAS は `find`（見せるものでオブジェクトを探す）をこれで行う。

### 2.5 コントロールの編集

RAS の `patch` のコントロールの編集（各部品への書き分け）を、このクレートのモデルの上に移したもの（ROADMAP の 74 の (1)）。
`Worksheet::edit_control(&Sizes, shape_id, &ControlEdit) -> Result<Option<LinkedValue>, ControlError>`。コントロールは VML の図形の番号（`_x0000_s1025` の 1025）で指す。
シートの `controls`・VML の図形・描画の写しの複製に対して行い、成功したら戻す（失敗したときは何も変えない）。描画の写しはモデルの `mc:AlternateContent`（5 章）で、`Choice` と `Fallback` のアンカーをどちらも変える（2026-12-10 まで、読んだ写しは木、モデルの写しは型と 2 通りに持ち、木のものはモデルで書いてから木に戻していた。包まれていない写しを描画のアンカーとして変える分岐 `ControlMirror::Model` も無くした）。状態や値を変えたときは、リンクするセルとそこに入れる値を返す（セルは書かない）。

- 位置と大きさ: 今の位置は `controls` の `anchor`（EMU）、無ければ VML の `x:Anchor`。VML の `x:Anchor`（列・行とピクセルのずれ）と `style` の `margin-left`・`margin-top`・`width`・`height`（pt）、
  `controls` の `from`・`to`、ActiveX のデータの大きさ（HIMETRIC）、写しのアンカーと `xfrm`。
- 削除: VML の図形、`controls` の項目とその部品（最後のものなら `controls` ごと）、代わりの絵のリレーション（ほかで使っていなければ）、写し。メモ・埋め込みオブジェクト・絵は `ControlError::NotControl`。
- 文字と設定（フォームコントロール）: リンクするセル・入力範囲・チェック・選択している項目・値・最小値・最大値・変化の増分・ページ単位の変化（0〜30000。最小値≦値≦最大値、増分とページは 1 以上、項目は入力範囲のセルの数まで）。
  種類にないものは `ControlError::Lacks`。VML の `x:ClientData` の要素（あればその場所、無ければ最後）とプロパティの属性（チェックは `Checked`）に書く。
  文字は VML のテキスト ボックス（1 行 1 段落。最初の `div` と `font` を全部の段落に）と写しの段落（2.3 と同じ）。テキスト ボックスや段落の無いものは `ControlError::Text`。
- 文字（ActiveX）: キャプション、テキスト・リスト・コンボ ボックスは値、チェックは値（`1`/`0`）、スピン ボタンとスクロール バーの値の範囲。データ（`persistStream`・`persistStreamInit` の MS-OFORMS のストリーム）の中に書く。
  リンクするセルと入力範囲は `controlPr` の `linkedCell`・`listFillRange`。ほかの保存の仕方のものは `ControlError::Data`。
- プロパティ: 印刷・ロック（`controlPr` に「0」）、代替テキスト、オブジェクトの位置関係（`anchor` の `moveWithCells`・`sizeWithCells`）、文字列のロック（プロパティの `lockText`）。
  VML は `x:MoveWithCells`・`x:SizeWithCells`・`x:Locked`・`x:PrintObject`・`x:LockText` を消して、要るものを `x:ClientData` の先頭に書く。写しは `editAs`・`clientData`・`fLocksText`。
- 表示（VML の `style` の `visibility:hidden`）、マクロ（`controlPr` の `macro` と VML の `x:FmlaMacro`）、重なり順（写しの順）、名前（`controls`、写し、ActiveX は名前の付いた VML の図形。ActiveX の名前は識別子。ほかのオブジェクトの名前は `ControlError::NameTaken`）。
- ボタンの書式（`ControlEdit::format` の `ControlFormat`、`text_align`・`text_valign`・`inset`・`inset_auto`）: VML のテキスト ボックスの `div` と `font`（フォント・大きさ・色・太字・斜体・下線・取り消し線・配置）、
  `x:TextHAlign`・`x:TextVAlign`、`v:textbox` の `inset` と `o:insetmode`、プロパティの `textHAlign`・`textVAlign`、写しの `bodyPr`・`pPr`・`rPr`（`MirrorFormat`）。ボタン以外のフォームコントロールは `ControlError::Lacks`。
- ActiveX の書式: ストリームの `ForeColor`・`BackColor`、`VariousPropertyBits` の `BackStyle`・`Enabled`・`WordWrap`・`AutoSize`、フォント（`TextProps` か標準のフォントの `FontName`・`FontHeight`・`FontEffects`・`FontWeight`）。
  フォントを持たないものは `ControlDefaults::stored_font`（VBA の既定。ブックの言語で決まる）から作る。`persistPropertyBag` の ActiveX は部品の XML の `ocxPr` を書き換える（`ActiveXPart::bag_value` / `set_bag_values`）。
- テキスト ボックスの無いフォームコントロールに文字を入れるときは、`ControlDefaults::ui_font` で作る（ブックの言語で決まる）。
- シートに VML だけのフォームコントロールがあるとき、`edit_control` は `ControlError::VmlAlone` を返す。先に `Worksheet::has_controls_in_vml_alone()` を見て
  `complete_controls(&Sizes, ui_font)` で Excel 2010 が保存するように 4 つの部品に書き直す（`controls` の項目、`ctrlProps`、写し。Excel が保存で行うこと）。

### 2.6 コントロールの追加

RAS の `patch` のコントロールの作成（`ras book edit` の `control` / `activeX`）を、このクレートのモデルの上に移したもの。Excel 2021 が作るものと同じ 4 つの部品を作り、ほかのオブジェクトの上に置く。
シートに VML だけのフォームコントロールがあれば、先に 2.5 の `complete_controls` で書き直す。失敗したときは何も変えない。

- `Workbook::add_form_control(sheet, &Sizes, &NewFormControl, ui_font) -> Result<(shape_id, name), ControlError>`: ボタン・チェック ボックス・オプション ボタン・ラベル・グループ ボックス・
  リスト ボックス・コンボ ボックス・スピン ボタン・スクロール バー。VML の図形（シートの VML のブロックの空いている番号。無ければブック全体で次のブロック）、`controls` の項目、`ctrlProps` の部品、写し。
  名前は与えたものか Excel の英語の名前と番号（`Button 1`）。文字・マクロ・リンクするセル・入力範囲・チェック・値・範囲・フォントを書く。
- `Workbook::add_activex_control(sheet, &Sizes, &NewActiveX, data: &ActiveXData, ui_font) -> Result<(shape_id, name), ControlError>`: Microsoft Forms 2.0 のコントロール。
  `activeX` の部品（`persistStreamInit`）と `.bin`、`controls` の項目、VML の図形（`ObjectType` が `Pict`）、写し。名前は与えたものか型名と番号（`CommandButton1`）。データ（MS-OFORMS のストリーム）は呼ぶ側が作る（`data` に名前と大きさを渡す）。

### 2.7 描画の部品だけを書く（なくした）

`writer::xlsx::write_drawing_parts`（指定したシートの描画の部品だけを書いた小さい xlsx）と、セルを書かない書き手の分岐（`WriterManager::set_drawings_only`）はない（ROADMAP の M6）。
描く側は、部品を書かずにモデルから読む（2.8）。RAS の表示も、ファイルの部品（zip）ではなくモデルから描く。

### 2.8 描画をモデルから直に読む

部品もリレーションも zip も作らずに、シートの描画をモデルから読む（ROADMAP の 74 の残り、M6）。`drawingml` の読み手（アンカー・図形・色など）にそのまま渡せる。

| 読めるもの | API |
|---|---|
| シートの描画（`xdr:wsDr`。モデルが今書くもの）の木と、木の中のリレーションの ID が指すもの。オブジェクトが無ければ None | `Worksheet::drawing_parts() -> Option<drawingml::model::TreeParts<'_>>`（`tree: tree::Tree`、`relationships: HashMap<ID, Relationship>`）。ID は書くときと同じ手順で振るので、1 つの ID は 1 つのリレーション（モデルが書く絵の ID と、読んだまま持つ部品の ID は重ならない）。木だけなら `Worksheet::drawing_tree()` |
| リレーションの先（`drawingml::model::Relationship { rel_type, target }`） | `Target::Part(RelatedPart { name, data, relationships })`: モデルの絵（`name` は `xl/media/<名前>`、`data` はモデルから借りる）と、アンカーが読んだまま持つ部品（グラフ・chartex・SmartArt のデータと描画・`a14:imgLayer` の写真など。`name` は読んだ名前、`data` は書く中身、`relationships` はその部品自身のリレーションの先。再帰）。`Target::External(アドレス)`: ブックの外（リンクした絵・ハイパーリンク）。`name` はファイルの部品の名前ではない（同じ名前の部品が 2 つあり得る）。SmartArt のデータは、描画を「シートの描画のリレーションの ID」で指す（`dsp:dataModelExt/@relId`。書くときと同じく、振り直した ID に直してある）。グラフの部品は `WorksheetDrawing::chart_xml`（フレームの ID で引く）でも読める |
| シートの VML（メモ・埋め込みオブジェクト・コントロールの枠。書くときの番号つき）の木と、`o:relid` が指す絵 | `Worksheet::vml_parts() -> Option<TreeParts<'_>>`。木だけなら `Worksheet::vml_tree()` |
| シートのコントロールと埋め込みオブジェクト（`Control`） | `drawingml::controls::controls_of(&Worksheet) -> Vec<Control>`。名前・アンカー・フォームコントロールのプロパティ・ActiveX の部品（木）とデータは `Worksheet::sheet_controls` から、枠とテキストはコントロールの VML の図形の木（`Worksheet::vml_controls`）から直に読む（VML を書いて読み直さない。埋め込みオブジェクトの図形だけは構造体なので、その 1 つを書いたものを読む）。埋め込みオブジェクトは `kind` が "Pict" で、名前（`progId`）・位置（`objectPr` のアンカー）・代わりの絵を `Worksheet::ole_objects` から入れる。図形の番号は書くときのもの（`drawingml::controls::embedded_shape_ids(&Worksheet)` が `ole_objects().ole_object()` の順に返す。プログラム ID・埋め込んだデータはそこから読む） |
| コントロール・埋め込みオブジェクトの代わりの絵（`Control::image`。ファイルの名前 `image1.emf`） | `Worksheet::picture(name) -> Option<Cow<'_, [u8]>>`（モデルの絵と、シートが読んだまま持つ絵＝ActiveX の `controlPr` の絵） |
| テーマの色（名前 → RRGGBB） | `Workbook::theme_colors()`（`Package::theme_colors` と同じ） |

木・リレーションの先・`Control` は、ブック全体を書いたファイルを読んだものと同じ（テスト `tests/drawing_parts.rs`: 木は ID も含めて書いた部品と同じ、リレーションの先は書いた部品の中身と同じ、コントロールは書いたブックを読み直したものと同じ、代わりの絵は `xl/media` の部品と同じ。SmartArt と埋め込みオブジェクトのあるブック `smartart_object.xlsx` も見る）。
`drawingml::controls::controls(pkg, part)`（ファイルの部品からコントロールを読む）と `Package::bytes`・`Package::sheet_element` はない。`Package` は、部品を名前で引く読み手（グラフの色 `AutoColors::of_chart`、xljs の印刷）のために `xml`・`rels`・`sheet_part`・`theme_colors` を残す。
埋め込みオブジェクトの図形の番号は、読んだ番号が空いていればそれで書く（`writer::xlsx::vml_drawing::ole_shape_ids`。コントロールの番号が先。前は並びの順に 1025 から振り、後から埋め込んだオブジェクトの番号がコントロールの番号と重なった）。
オブジェクトが約 230 個のシートで `drawing_tree` は 3.6 ms、`vml_tree` は 0.3 ms（2026-12-12 より前の数字）。

### 2.9 セルの持ち方（`Cells`）

シートのセルは、行ごと・列の順に持つ（RAS のロードマップの 76。計算エンジンが umya のセルを直に読むための土台）。

- 行は 64 行ずつの束（`[RowCells; 64]`）を順序付きマップに入れ、行の中は `(列, Box<Cell>)` を列の順に並べた `Vec`。セルの無い行は空の `Vec`、セルの無い束は行を消したときに外す。列ごとのセルの数（`columns`）を持ち、最後の列・空の列はそこから答える。
- セルは自分の座標を持たない（`Cell::coordinate` はない）。場所は置き場所そのもので、セルを読むものはセルと一緒に場所を返す（`(列, 行, &Cell)`）。セルを置くのは場所を渡して（`Worksheet::set_cell(座標, Cell)`。数式はそのまま。別の場所から写したセルは `Cell::move_formula(列, 行)` で数式の参照を動かしてから置く）。行・列の挿入と削除は、セルを新しい場所へ置き直す（`Cells::shift_lines`・`shift_within`。行のセルが揃ったまま順に並んでいれば（行・列まるごとの編集の後は必ずそう）、行ごと動かす）。読み込みは `<c>` の `r`（なければ前のセルの次の列）を場所にし、書き出しは場所から `r` を書く。
- 範囲を読むもの: `Cells::iter_block`（ブロックのセルを行・列の順に、場所付きで）、`Cells::visit_block`（同じことを素のループで。数式が範囲を読むときのように大量に読む側はこちら）、列の順は `iter_cells_by_range_sorted_by_column`（セルのある列だけを、行の束から引く）。シートからは `Worksheet::cell_collection`。
- `Cell` は値（`CellValue`）を `Box` に入れずに持つ（1 セルあたりの確保が 1 回減り、読むときの間接参照も 1 回減る）。
- **計算の状態もブックが持つ**（M7。計算するのは `spreadsheet-calc`。2.11）:
  - **スピル**は `Worksheet::spills()`・`spills_mut()`（`Spills`: 配列の先頭のセルごとの範囲 `areas()` と、先頭以外のセルごとの値 `values()`。位置と値は `gridcraft_core` の `CellRef`・`RangeRef`・`Value`）。ファイルにこの形はない: ファイルでは、配列が埋めたセルはそれぞれ値を持つ普通のセルで、先頭のセルの数式が範囲（`ref`）と動的配列の印（`cm`）を持つ。**読み込みはファイルのとおり**（値はセルに入り、`spills()` は空）。計算するプログラムが、計算する数式の分をセルから取り出して `spills` に移す（`spreadsheet_calc::load`。スピル先のセルは空になり、そこに入力された値とスピルした値を区別できる）。**書き出しは `spills` の値をセルとして書く**（`Worksheet::spilled_cells()`: 値も数式もない既存のセルにはその書式のまま値を入れ、セルがなければ行か列の書式のセルを作る。値か数式のあるセルはそのセルを書く。`<dimension>` もスピルを含む）。ブックは書き出しで変わらない（書き込んで後で戻す手順はない）。読んで保存するだけのブックでは `spills` は空なので、書かれるものは変わらない。
  - 行・列の編集（`edit_lines`）では、スピルはセルと一緒に動く。範囲がひとかたまりで動かない配列（範囲の中に行を挿入・削除した、先頭のセルが消えた）は範囲と値を忘れる（次の計算が並べ直す）。シートの複製はスピルも写す。
  - **ファイルが持てないエラー**（`#SPILL!`・`#CALC!`・循環参照など）は、セルがそのまま持つ（`CellRawValue::CalcError(gridcraft_core::CellError)`。`CellRawValue::of_error(e)` が、ファイルが持てるエラーなら `Error`、持てなければ `CalcError` にする。`calc_error()` で読む）。セルと一緒に動き、値を書き換えれば消える。ファイルには持てる形で書く（`CellRawValue::saved()`: `#VALUE!`、`#GETTING_DATA` は `#N/A`、循環参照は数値の 0）。`to_string()`・`data_type()`・`Cell::value()` も保存される形を答える。ファイルを読んだセルがこの値を持つことはない（読み直すと `#VALUE!`。計算し直せば元のエラーになる）。
  - **計算の設定**は `calcPr`（`CalculationProperties` の `calc_mode`・`full_precision`・`iterate` など）。
- `Worksheet::cell_mut`・`set_cell` は行と列の寸法を作らない（新しいセルは、行か列に書式があればそれを写す。セルに書いただけの列に `<col>` は出ない）。`Worksheet::existing_cell_mut` は、セルがあるときだけ返し、何も作らない（計算の結果の書き戻し用）。
- セルの文字列（`CellRawValue::String`）は `Arc<str>`。共有文字列から読んだセルは、同じ項目の文字列を 1 つだけ持って指し合う（`SharedStringItem` が最初に使われたときに作って覚える）。計算エンジンは文字列を写さずに参照を増やすだけで読める。
- 数式に、計算するプログラムのもの（解析済みの数式）を持たせられる（`CellFormula::parsed::<T>()` / `set_parsed` / `parsed_any` / `has_parsed`。`T` は `helper::formula::ParsedFormula` を実装する: 自分の木を返す `expr` と、書き換えた木から同じものを作る `rewritten`）。比較には入らず、セルと一緒に動き、写される。`Workbook::edit_lines`・`rewrite_formulas`・シートの名前の変更と削除は、これを持つ数式ではその木を書き換え、文字列と一緒に更新する（プログラムが同じ書き換えをもう一度かける必要はない）。RAS が、セルの写しをエンジンに持たずに計算するために使う（ロードマップ #76）。
- 数式の書き換えは 1 か所（`helper/formula.rs`）で、`gridcraft_formula` の木の上で行う: 行・列の編集（`Workbook::edit_lines` と `LineEdit` だけ。`insert_new_row` などはない）、シートの名前の変更（`set_sheet_name`）、シートの削除（参照は `#REF!` になる）、シートの複製（`copy_sheet`）、テーブルの名前の付け替え、ホストの書き換え（`Workbook::rewrite_formulas(&mut |host, expr| ...)`。木を受け取り、変えたときだけ新しい木を返す）。セルの数式・名前・条件付き書式・入力規則・グラフ・読んだまま持つ部品の数式を同じ巡回で通る。書き出すシートの名前は、必要なときだけ引用符で囲む（`gridcraft_core::addr::quote_sheet`。`元!$B$2`、`'1月'!A1`）。
- 共有数式は、読むときに各セルの `text` にばらし、書くときにまとめ直す（同じ `si` のセルのうち、先頭の数式を位置の差だけずらした形のものがメンバー。そうでないセルは普通の数式として書く）。`CellFormula` の数式は `text` だけ。
- 条件付き書式（`Formula`）・入力規則（`office::excel::Formula`）・名前の定義（`DefinedName`）の数式は文字列だけ（`text` / `set_text`）。
- セルの表示（`Cell::formatted_value`、列幅の自動調整）は `gridcraft-numfmt`、日付のシリアル値は `gridcraft_core::date`。
- `CellValue::formula_obj_mut`（数式をその場で変える）、`CellValue::set_raw_value`（値をそのまま入れる。数式は残る。共有済みの文字列を写さない）、`Cells::bounds_where`（条件に合うセルを囲む最小の範囲。行の両端から読む）。
- セルを全部たどるのは 1 つの形: `Worksheet::cells()`・`Cells::iter()` が `(列, 行, &Cell)` を行・列の順に返し、`Worksheet::cells_mut()` は `(列, 行, &mut Cell)`。行・列ごとの `Cells::iter_cells_by_row`・`iter_cells_by_column`・`iter_cells_by_range_sorted_by_column` も同じ形で返す。`Worksheet::spilled_cells()` は `(列, 行, Cell)`。`cells_sorted`・`collection*`・`*_to_hashmap` はない。
- 書き出し: シートは `Cells` の行を順に歩いて書く（行の寸法は引くだけ。寸法のない行は設定のない `<row>`）。共有文字列は書き手が書くたびに作る表（`SharedStrings`）で、ふりがなも装飾もない文字列はセルの `Arc<str>` をそのままキーにする。ブックの `SharedStringTable`（読んだ項目）は書き出しで変わらない。スタイルの重複は導出した `Hash` の表で引く。
- 列の寸法（`Columns`）は列番号の順序付きの表: `column_dimensions()` は列の順、変更は `column_dimension_by_number_mut`・`set_column_dimension`・`set_column_dimensions`・`retain_column_dimensions`。
- 書き出しの時間は `cargo run --release --example write_cells` で測る（60 万セルの組み立て・書き出し 3 回・読み込み）。2026-12-12: 書き出し 623〜672 ms（M4 の前は 728〜749 ms）。

以前は `HashMap<(row, col), Box<Cell>>` と、行の順・列の順の索引（`BTreeSet`）2 本だった。範囲を読むたびにセルごとにハッシュを引き、行・列の挿入と削除のたびにマップと索引を全部作り直していた。

測定（2026-12-11、60 万セル = 6 万行 × 10 列、リリースビルド。同じ機械で以前の形と比べたもの。括弧の中は gridcraft-model の `CellStore`）:

| 操作 | 以前 | 今 |
|---|---|---|
| ランダムな 60 万回の読み取り | 143 ms | 180 ms（260 ms。この回は機械が全体に 1.6 倍ほど遅かった） |
| 1 列の走査 × 20 | 113 ms（列の索引） | 47 ms（59 ms） |
| 4 列のブロックの走査 × 5 | 268 ms | 29 ms（`visit_block`）・98 ms（`iter_block`）（42 ms） |
| 全セルを行の順に | 111 ms | 9 ms（9 ms） |
| シートの複製 | 308〜499 ms | 162 ms |
| `edit_lines` で先頭に 1 行挿入（数式は書き換えない） | 463〜596 ms | 110〜122 ms |
| ブックのメモリ | 197 MB | 169 MB |

### 2.10 数式の計算エンジン（`gridcraft/`）

[GridCraft](https://github.com/storytold/gridcraft) の計算エンジン（数式の解析・関数・表示形式・再計算・ファイルでの数式の書き方）を写し、日本語の Excel に合わせて直したもの。7 つのクレート（`gridcraft-core`・`-formula`・`-functions`・`-numfmt`・`-model`・`-calc`・`-xlsx-formulas`）を、このリポジトリのワークスペースのメンバーとして置く。出どころ・変えたところ（`xljs:` の印）・更新の手順は `gridcraft/README.md`。

- xljs の `vendor/gridcraft` にあったものを 2026-12-11 に移した（RAS が xljs のリポジトリに依存しないようにするため）。xljs の `book.calculate()`・`cell.calc()` と、RAS の互換レイヤー・シートプレビュー・RAS on web の計算が使う。
- umya-spreadsheet はエンジンのトレイトに依存せず、エンジンは umya-spreadsheet に依存しない（エンジンはホストのブックを `BookInfo`・`BookRead`・`BookWrite` トレイトで読み書きする。2.9 と RAS のロードマップの 76）。umya-spreadsheet のブック向けのトレイトの実装は別のクレート（`spreadsheet-calc`。2.11）。
- 深く再帰してスタックの使用量を測るので、開発ビルドでも最適化する（このリポジトリ・xljs・RAS の `Cargo.toml` の `[profile.dev.package.gridcraft-*]`）。

### 2.11 計算エンジンとブックをつなぐクレート（`calc/` = `spreadsheet-calc`）

計算エンジンのブックのトレイト（`gridcraft_calc::BookInfo`・`BookRead`・`BookWrite`）を、umya-spreadsheet の `Workbook` に実装したもの。xljs と RAS がそれぞれ書いていた部分で、RAS の `book/grid.rs`・`book/beside.rs` から移した。umya-spreadsheet と計算エンジンの両方に依存するのは、このクレートだけ（umya-spreadsheet はトレイトに依存せず、エンジンは umya-spreadsheet に依存しない）。使い方は 1.3。

計算の状態はすべてブックが持つ（2.9）。ホストがブックの外に持つものはなく、`Grid`・`GridRef` はブックへの参照だけ。

| 名前 | 何か |
|---|---|
| `Grid<'a>(&'a mut Workbook)`・`GridRef<'a>(&'a Workbook)` | エンジンに渡すブック。`Grid` は読み書き（`BookWrite`。`Calc::recalc_all`・`cells_changed`・`calculate_changed`、`apply_legacy`）、`GridRef` は読むだけ（`BookRead`。`Calc::rebuild`・`evaluate*`、`save_as`）。結果はセルに（`existing_cell_mut`。セルも寸法も作らない）、スピルは `Worksheet::spills_mut()` に書く。`Grid::view()` で `GridRef` に、`info()` で `Info` に |
| `Info<'a>(&'a Workbook)` | セルでないもの（`BookInfo`）。シート、名前（`name`・`defined_name`）、テーブル（`table`・`table_at`・`table_of`・`in_table`）、`merged_in`、`row_hidden`・`col_hidden`・`row_filtered`、`number_format`、セルのふりがな（`phonetic`）、計算の設定など。そのつどブックから答え、変換して持っておくものはない |
| `load(&mut Workbook, &mut Shapes, &Supports, FunctionInfo) -> Vec<Key>` | 読んだブックの数式をエンジンのものにする（1 回）: 数式を解析して `CellFormula::parsed` に持たせ（同じ形の数式は木を共有。`Shapes` はホストが持つ共有の表）、エンジンが Excel と同じに計算できない数式（`unsupported`）はファイルの数式のまま保存された値の定数にし、配列数式が埋めた範囲を `Worksheet::spills` に入れてセルの値をそこへ移し、動的配列の印のない数式を旧来の読み方にする（`apply_legacy`）。返すのは保存された値のない数式（ホストが `Calc::rebuild` の後に計算する） |
| `Supports { function, name_outside }`・`unsupported(Info, sheet, &Expr, &Supports)` | 計算させない数式を決める規則。ホストが決めるのは、関数を計算させるか（`function`。既定はエンジンの関数 = `Supports::ENGINE`）と、名前の定義が他のブックを指すか（`name_outside`）だけ。ブックにない名前・テーブル、`[` を含むシート名（外部参照）は共通 |
| `read_formula(&Cell, CellRef) -> Option<(Formula, Kind)>`・`Kind` | ファイルの数式 1 つをエンジンの数式にし、どう保存されていたか（旧来・動的配列・配列数式と範囲）を返す |
| `save_formulas(&mut Workbook, FunctionInfo, &mut Names)` | 保存の前に、エンジンが計算する数式をファイルの形にする: 文字列（`_xlfn.` など）と、配列数式か・動的配列の印（`cm`）・範囲（`ref` = 今スピルしている範囲）。解析済みの数式は残るので、そのまま計算を続けられる |
| `take(&mut Worksheet, CellRef) -> Option<(Value, Option<Arc<Formula>>)>` | セルを空にして、持っていた値と数式を返す（書式は残る。書式もなければセルを消す） |
| `value_of(&Cell)`・`set_raw(&mut Cell, &Value)` | セルの値 ⇄ エンジンの値。数式のない空文字列は空、リッチテキストは同じ文字列なら保つ。ファイルが持てないエラーは `CellRawValue::CalcError` |
| `error_of` | umya-spreadsheet のエラー → エンジンのエラー（逆は `CellRawValue::of_error`） |
| `coord(CellRef) -> (列, 行)`・`at_of(列, 行) -> CellRef` | 位置の変換（エンジンは 0 から、umya-spreadsheet は 1 から） |
| `Parsed(Arc<Formula>)`・`kept`・`parsed`・`parsed_arc`・`file_formula`・`share` | エンジンの解析済みの数式を `CellFormula::parsed` に持たせる形（`helper::formula::ParsedFormula` の実装。行・列の編集で文字列と一緒に書き換わる）。`file_formula` は入力した数式をファイルの書き方（`_xlfn.` など）の `CellFormula` にする。`share` は同じ形の数式で木を共有する |
| `seen`・`stored_bounds`・`WHOLE` | セルをエンジンが見る形（`CellView`）で渡す、値か計算する数式のあるセルの範囲、シート全体の範囲 |
| `range_of`・`merges`・`tables`・`table_info`・`table_name`・`table_range`・`filters`・`filter_hides`・`names`・`name_formula`・`builtin_name`・`style_at`・`locked` | `Info` が答えるのに使う、umya-spreadsheet の型からの読み取り。ホストが自分の用（一覧を作る、など）で同じ読み方をするために公開している |

- **「持っているセル」**は、値か、エンジンが計算する数式（`CellFormula::parsed` に `Parsed` がある）のあるセル。書式だけのセルは数えない。`parsed` のない数式（ホストが計算させないと決めたもの: 外部参照、エンジンにない関数など）は、保存された値の定数として読む。
- **名前**は、Excel 自身の名前（`_xlnm.` で始まるもの）を除き、シートの番号がブックにないものはブックの名前として読む。同じ名前が 2 つあれば先のもの。定義は使うたびに `gridcraft_formula::file::from_file` でエンジンの書き方に直す（持っておかない）。
- **テーブル**は、名前と範囲のあるもの（`Table::is_ok`）。見出しの行は `header_row_count() > 0`、集計の行は `totals_row_shown()` か `totals_row_count() > 0`。`TableInfo::index` は `Worksheet::tables()` の中の位置。
- **フィルターで隠れた行**（`row_filtered`）は、非表示の行のうち、条件のある列を持つシートのフィルターの見出しより下の行か、条件のあるテーブルのデータの行。条件の中身は読まない（`FilterColumn::is_filtered`）。
- **計算の設定**（`calc_settings`）は `calcPr` から: 計算方法（`calc_mode`: `auto`・`autoNoTable`・`manual`）、反復計算（`iterate`・`iterate_count`・`iterate_delta`）、表示桁の精度（`full_precision` の逆）。**手動計算**はエンジンの `CalcMode::Manual`: `Calc::cells_changed` は渡された数式そのものだけを評価し（入力した数式はその場で計算される）、それに依存するものは待つ。待っている分を計算するのはホストが頼んだとき: 変えたセルを `Calc::calculate_changed`（計算方法に関わらず、依存するものまで計算する）に渡すか、`recalc_all`。変えたセルの一覧はホストが持つ。
- **ふりがな（`PHONETIC`）**: エンジンは参照のセルごとに `BookInfo::phonetic(sheet, セル)` で尋ね、`Info` はそのセルから答える（表もキャッシュも持たない）。答えは `PhoneticInfo`（`spans`: 文字列のどこからどこまで（UTF-16 の単位）に何という読みが付いているか、`kind`: ふりがなの種類 `PhoneticKind`）。読みはセルの文字列の `rPh`（`CellValue::phonetic_runs`。共有文字列でもリッチテキストでも）で、数式の結果とスピルした値にはない。種類は文字列の `phoneticPr`（`CellValue::phonetic_properties`）、なければシートの `phoneticPr`（`Worksheet::phonetic_properties`）、それもなければ全角カタカナ。読みも設定もないセルには `None` を返し、エンジンは文字列のかなを全角カタカナにして返す（漢字はそのまま）。同じ文字列で読みが違う 2 つのセルはそれぞれの読みになり、文字列を書き換えたセルの読みは消える（`CellValue` がふりがなを「その文字列である間」だけ持つ）。ふりがなだけを変えたとき（`set_phonetic_runs`・`set_phonetic_properties`）は、値を変えたときと同じくホストがそのセルを `Calc::cells_changed` に渡す（シートの `phoneticPr` を変えたときは `recalc_all`）。
- **まだ答えないもの**: ブックのファイル名（`CELL("filename")` は空。`Workbook` はファイルの場所を持たない）、ピボットテーブル（`GETPIVOTDATA` は `#REF!`）。
- **テスト**（`calc/src/tests.rs`）: エンジン自身のテストの筋書き（`gridcraft/calc/src/story.rs`。`gridcraft-calc` の feature `story`）を、エンジンのブックと umya-spreadsheet のブックの両方で走らせ、全ステップでセルの値とエンジンの報告（変わったセル・循環・評価した数）が同じことを確かめる（上の「まだ答えないもの」に当たる 2 つのセル E17・E20 を除く）。ほかに、名前・テーブル・フィルター・結合セルをブックで変えたら次の計算が新しいものを読むこと、値とエラーの往復、保存しない評価、数式の書き換えで配列数式の範囲が残ること、スピル・`#SPILL!`・配列数式のあるブックを保存して読み直すこと（ファイルではセル、読み直して `load` するとスピル。もう一度保存しても同じファイル）、読んで保存するだけのブックでスピル先のセルが残ること、手動計算と表示桁の精度がブックの設定で決まり保存して読み直しても同じこと、行の挿入・削除でスピルが動くこと。
- 再帰の途中でセルを読むので、開発ビルドでも最適化する（`[profile.dev.package.spreadsheet-calc]`）。

## 3. 保存で落ちないようにしたもの

仕組みは 4 つ:

1. **モデルに足す**: 読み書きする値として持つ。
2. **読んだまま持つ**: 中身を見ずに読んだ XML や部品のまま持ち、保存で書き戻す。
   - 部品: `kept_parts.rs` の `KeptContent`（ブック・シート・テーブル・パッケージのリレーションごと）。
   - 要素や属性: 構造体が読まない子要素と属性は `tree::Unknown`（5 章。属性は `Unknown::attribute` / `set_attribute` で読み書きできる）。要素を読んだまま持つもの。
3. **モデルから書く**: 読んだものとモデルの 2 つを持って比べるものはない（以前は描画のアンカーとメモの枠が、モデルの `Debug` のハッシュで比べていた）。
   - メモの枠と埋め込みオブジェクトの VML の図形（`vml::Shape`）は、2026-12-12 からいつもモデルから書く。モデルが読まない属性と子要素（`o:allowincell`・`v:stroke` の矢印・`o:lock`・`x:TextHAlign` など）は `Unknown` に持つ。テストのブックのメモの枠 60 個と埋め込みオブジェクトの図形 8 個で、モデルから書いたものが読んだものと同じ要素・属性・文字になるのを確かめた（5 個は `v:fill`・`v:stroke`・`v:shadow` の順だけが違う。書く順は決まっている）。
   - 描画のアンカーと `mc:AlternateContent` は、2026-12-12 からいつもモデルから書く（モデルは読んだとおりに書ける: テストのブックの 1392 個のアンカーで確かめた）。アンカーが持つのは、モデルが読まない中身が参照する部品（グラフ・SmartArt・リンクなど）のリレーションだけ（`AnchorParts`）。
   - テーマは、読んだ部品の木を書く。名前・色（`a:clrScheme`）・フォント（`a:fontScheme`）だけはモデルのものを木に入れてから書く（`Theme::written_tree`）。ほか（書式のスキーム・既定の図形のスタイル・拡張）は木のもの。ほかの部品を参照するテーマと、ここで作ったテーマはモデルから書く。
   - 行・列の挿入と削除では、モデルと読んだものの両方を動かし、変えていない扱いのままにする。
   - 画像のアンカーの画像の部品はモデルが書く（同じ部品を 2 つ持たない）。
4. **本家の修正を取り込む**。

### 3.1 部品や描画ごと落ちていたもの（読んだまま持つ）

- グラフ（chartEx も）、ピボットテーブルとキャッシュ、外部リンク、スライサー、タイムライン、フォームコントロールのプロパティ、カスタム XML
- ActiveX コントロール（`xl/activeX`）。以前はシートが残ったコントロールの `r:id` を指したまま部品だけが落ちていて、Excel が修復を求めた。コントロールの代わりの絵（`controlPr` の `r:id`）も残る
- フォームコントロールと ActiveX コントロールの VML の図形（`vmlDrawing*.vml`。保存はメモの枠だけを書いていた）と、その絵（ActiveX の代わりの絵の `o:relid`）・図形の種類（子のない `v:shapetype` も）。
  メモの枠の番号はコントロールの番号を避けて付け、`o:idmap` にコントロールの番号の区切りも書く。行・列の挿入と削除で `x:Anchor` が動き、
  リンクするセル・項目の範囲（`x:FmlaLink`・`x:FmlaRange` など）はシートの名前の変更と数式の書き換えで変わる。シートの `controls` の位置（`from`・`to`）も動く。
  OLE オブジェクトの図形とは、シートの `oleObjects` の `shapeId` で見分ける（以前はシートに OLE オブジェクトとコントロールがあると、順番で取り違えた）
- SmartArt（`xl/diagrams`）
- グラフシート（`xl/chartsheets`。グラフや Excel のキャンバスだけのシート）。以前はワークシートとして書き、Excel では空のワークシートの上のグラフになった。2026-12-20 から、読んだグラフシートはグラフシートとして書く（`Worksheet::is_chart_sheet`）。タブの色・表示（`zoomToFit` など）・保護（`content`・`objects`）・余白・ページ設定・ヘッダーとフッター・描画を、グラフシートのスキーマの属性と順序で書き、`docProps/app.xml` にはワークシートとグラフを分けて数える
- VBA プロジェクトの署名（`vbaProjectSignature*.bin`）
- 色のパレット（`styles.xml` の `colors`）、ブックのテーブルスタイル
- 外部データの接続（`xl/connections.xml`）とクエリ（`xl/queryTables`。テーブルとシートから）、データモデル（Power Pivot）
- パッケージが参照する部品（`_rels/.rels`）: 秘密度ラベル（`docMetadata/LabelInfo.xml`）、リボンのカスタマイズ（`customUI`）、作業ウィンドウのアドインなど。
  ブックとそのプロパティ・サムネイル・デジタル署名（書いた中身と合わない）は除く
- SmartArt の描画のキャッシュ（`xl/diagrams/drawing*.xml`）。データの `dsp:dataModelExt` の `relId` が指すので、描画のリレーションを読んだ id で書く（5 章の「リレーションの id」）
- モデルが読まないアンカー（2026-12-10 まではシートのアンカーも）の、絵を持つ図形・絵・グループ（2026-12-10 まで）。絵をモデルが書く分として数え、アンカーごと捨てていた。今は絵をアンカーの部品として持って、読んだまま書く（`AnchorParts::read` が、モデルが読まない絵をアンカーの部品にする）。シートのアンカーはモデルが読む
- ほかのアプリの文書の埋め込み（Word・PowerPoint・マクロ付きブック）。以前は `.xlsx` と `.bin` しか書かず、`oleObject` の `r:id` が画像を指していた

### 3.2 一部が落ちていたもの

- **セル・数式**: 配列数式とスピル、セルの画像（リッチ値）、データテーブルの `ref`、数式の `ca`、計算の設定
- **書式**:
  - 縮小して全体を表示、文字の方向（`readingOrder`）、均等割り付けの最後の行
  - 差分書式の「オフ」（`<b val="0"/>`）
  - `quotePrefix`、`pivotButton`
  - セルのスタイル（`xfId`。保存で常に標準になっていた）、セルのスタイルの `hidden` / `customBuiltin`
  - 日本語版の組み込みの表示形式（ID だけのもの）
- **テーブル**:
  - 名前付きスタイルのオプション（縞模様が消えていた）
  - 見出し行の数（見出しのないテーブルに見出しが付いた）
  - 書式の番号、集計行の数式
- **シート**:
  - 表示の設定、ウィンドウ枠（列だけを固定すると `activePane="TopRight"` という Excel にない値を書いていた）
  - 印刷の枠線・行列番号
  - 先頭ページと偶数ページのヘッダー・フッター
  - オートフィルターのボタンを隠した列
  - フィルターの日付のグループ・色・アイコン
  - 行と列のグループ
  - ふりがな（セルの `rPh`、シートと文字列の `phoneticPr`、行の `ph`・列の `phonetic`）
- **ブック**: シート見出し・スクロールバーの表示、シートの名前の変更に付いてくる参照
- **入力規則**: 2 つの数式の条件、停止・注意・情報の種類、IME の設定。メッセージを文字参照（`&#25968;`）で書いたものが二重にエスケープされていた
- **描画**:
  - 空の `<a:ln w="0"/>` と空の `<a:prstGeom/>`（どちらも Excel で開けなくなっていた）
  - ワードアートの文字の変形、フリーフォーム
  - 印刷しない図形、代替テキスト
  - 線の始点の矢印、図形の文字の下線・上付き
  - 反射などの効果、画像とコネクタのマクロ
  - 図形・画像・グラフの重なり順（描画の中の順。保存でグラフ・画像・図形の種類ごとに並べ直していた）。描画は、アンカーと `mc:AlternateContent` を文書の順の 1 本の並びで持ち（`DrawingItem`）、その順に書く。足したものは最後（最前面）。グラフのリレーションの id は、描画の中でグラフを書いた順に付ける（グラフを先頭に書く前提で 1 から付けていた）
  - 図形・画像のモデルにないもの（色の名前 `a:prstClr`、文字の段落の 2〜9 段目 `a:lvl2pPr`〜、Excel 2010 の互換用の隠した塗り・線・効果
    `a14:hiddenFill` など、グラデーション）。アンカーを読んだまま書く（3 の仕組み）。フォームコントロールと ActiveX コントロールの写し
    （`mc:AlternateContent` の中の `a14:compatExt` のある図形）も同じ。以前は `mc:AlternateContent` と `a14:compatExt` が落ちてただの隠した図形になっていた。
    モデルで変えたものは `NonVisualDrawingProperties::control_shape_id` から同じ形で書く
- **コメント**: スレッド形式のコメントの作者・返信・解決済み。メモの枠の書式（塗り・線の矢印・文字の配置）と、Excel のテキストボックス以外の形の定義（`v:shapetype`）
- **テーマ**: 新しく描く図形の既定のスタイル（`objectDefaults`）、グラデーションの形（`fillToRect`・`path`）、拡張。読んだまま書く（3 の仕組み）
- **ブック（`workbook.xml`）**: `fileVersion`・書き込みのパスワードと読み取り専用の推奨（`fileSharing`。どちらも 2.1 のとおりモデルから設定できる）、`workbookPr` の属性（`showObjects`・`backupFile`・`codeName` など）、
  ユーザー設定のビュー（`customWorkbookViews`）、`oleSize`、スマートタグ、Web 公開、`fileRecoveryPr`
- **シート**: 計算の設定（`sheetCalcPr`。モデル）、範囲の編集の許可（`protectedRanges`）、シナリオ、並べ替え（`sortState`）、統合（`dataConsolidate`）、
  ユーザー設定のビュー（`customSheetViews`。ビューごとのプリンターの設定も）、エラーチェックを無視するセル（`ignoredErrors`。モデル）、スマートタグ、
  ユーザー設定のプロパティ（`customProperties`）、ウォッチ、ヘッダー・フッターの画像（`legacyDrawingHF` とその VML）、背景の画像（`picture`）、Web 公開、`sheetPr` の属性と `outlinePr`（グループの集計行の位置）、
  マクロのないブックのシートの `codeName`
- **保護のパスワード**: シート・ブック・変更履歴の保護のパスワードのハッシュが Excel と違い、このクレートで設定したパスワードを Excel が受け付けなかった
  （SHA-512 を繰り返す各回で、前の回のハッシュではなく全部を 1 つのハッシュに足していた）。Excel が書いた `sheet_lock.xlsx` のハッシュで確かめる
- **名前の定義**: `function`・`vbProcedure`・`comment` などの属性（マクロを名前として登録したもの）。`DefinedName::set_address`（今の `set_text`）が前の参照を消さずに足していた
  （範囲でない数式は最後の部分だけが残った）。シートを削除すると、後ろのシートの名前の `localSheetId` がずれて別のシートの名前になり、ブックの名前のうち
  そのシートに持っていたものが消えていた。Excel と同じく、削除したシートの名前は消し、ほかの名前はそのシートへの参照を `#REF!` にする
- **ハイパーリンク**: `display`。範囲のハイパーリンク（`ref="A1:C3"`。Excel が範囲に付けるリンク）は左上のセルだけに縮んでいた: シートが範囲ごとに持つ（`Worksheet::hyperlinks`。下の 2.1）。読むと、ハイパーリンクのあるセルの列にファイルに無い列の幅（8.38）が付いていた
- **入力規則・条件付き書式**: 演算子のないもの（Excel は書かない）を「次の値より小さい」と読んでいた（Excel と同じく「次の値の間」）。種類「すべての値」（`none`）を
  別の値で書いていた。`SequenceOfReferences::set_sqref` が前の範囲を消さずに足していた
- **接頭辞の付いた `workbook.xml`**（`<x:workbook>`。Open XML SDK で作ったもの）: シートを 1 枚も読まず、シートの無いブックを書いていた。シートと同じく名前空間で読む
- **行・列の挿入と削除、シートのコピー**: Excel と同じように参照を付け替える（`Workbook::edit_lines` / `copy_sheet`）

詳しい中身と理由は xljs の `docs/design/pdf-design.md` 7 章（フォークで直したもの）と `docs/design/save-fidelity.md` にある。

## 4. まだ足りないもの（保存で落ちるもの）

2026-11-22 に、xljs・RAS・このクレートのテスト用のブック 107 冊を開いて保存し、部品と要素と属性を比べた結果（2026-11-23 に直したものを除いた）。比べ方は 6.5。
優先度は、起きやすさと、気づかずに業務のブックを壊す度合いで付けた。

| 優先 | 落ちるもの | 中身 |
|---|---|---|
| — | `.xlsb` | 読めない。RAS の `crates/ras-ovba` が VBA の部分だけを読む |
| — | 部品の欠けたブックの、参照先のない SmartArt（`layout`・`quickStyle`・`colors` の部品が無い）・どこからも参照されない埋め込み・メモの無い VML の図形 | `tests/round_trip_drops.txt` に残る唯一のブック `activex_controls.xlsm`（手で作ったテスト用のもの）。Excel が保存するブックでは起きない |

2026-12-10 から、テストのブックをすべて読み書きして落ちる要素と属性を数えるテスト（`tests/round_trip_drops.rs`。6.5）が、上の表の残りを `tests/round_trip_drops.txt` に持つ。
同じ日に、その一覧にあったものを直した（列の幅の `customWidth`、配列数式の `aca`、書式のある行の空のセル、空の共有文字列、前後に空白のある `str` の値の `xml:space`、`r` の無い行とセル（前の行・列の次として読む）、文書のプロパティの `lastPrinted`・`language`・`contentStatus`・`identifier`、ブックの表示の `firstSheet`、差分の書式の空の `alignment`、`srgbClr` の知らない属性 `a14:legacySpreadsheetColorIndex`、UTF-8 以外で宣言した部品（UTF-8 に直して読む）、終了タグ付きで書いた空の要素のスタイルとリレーション）。
新しく落ちるものが出たら失敗し、直して落ちなくなったものはその一覧から消す。

読んだまま持つシートの要素は、行・列の挿入と削除で範囲とセルが動く（`KeptContent::shift_elements`。`Workbook::edit_lines`）:
範囲の編集の許可・ウォッチ・スマートタグ（範囲がすべて消えたら要素ごと消す）、並べ替え、シナリオ、
ユーザー設定のビューのウィンドウ枠・選択範囲・改ページ（消えた行・列の改ページは消し、数を数え直す）・フィルター（範囲と、列の番号 `colId`。
消えた列のフィルターは消す）。コントロールの位置（`controls` の `from`・`to`）は `SheetControls::move_anchors` が動かす。統合（`dataConsolidate`）の参照元はほかのシートのことが多いので動かさない。

### 4.1 落ちても害のないもの

比較には出るが、直さなくてよい。

- `xl/calcChain.xml`（Excel が作り直す）、サムネイル（`docProps/thumbnail.*`）、空の描画。
- 既定値と同じ属性（`b val="1"`→`<b/>`、`quotePrefix="0"`、`headerRowCount="1"`、LibreOffice の `hidden="false"` など）、ほかで決まる属性（`col@style` の無い列、`cellStyleXfs` の `xf@xfId`、`cellStyle@builtInId`）、前後に空白の無いテキストの `xml:space`。
- 同じ設定の隣り合う列が 1 つの `col` にまとまること（列の数で数える）、同じ id の VML の `shapetype` の重複。
- 空の要素（`dxfs`、`numFmts`、`definedNames`、`evenHeader` など）。
- 接頭辞の違い（`x:sheet`→`sheet`、`wsDr`→`xdr:wsDr`）、部品の名前の番号（`theme.xml`→`theme1.xml`）。
- インライン文字列（`<is>`）が共有文字列になること。
- 共同編集の ID（`xr:uid`、`a16:creationId`）、コメントの `shapeId`。
- 中身のないユーザー設定のプロパティ（`docProps/custom.xml`）、`date1904="false"`。
- Id も Target もないリレーション（Google スプレッドシートがピボットキャッシュに書く `externalLinkPath`）。
- どこからも参照されない部品（参照のない埋め込み・テーマの `theme.xml` の名前の違いなど）。

## 5. 木（`tree`）と、構造体が読まないものの欄（`Unknown`）

RAS の ROADMAP の「ブックのモデルの一本化」（項目の 73）の土台。読んだまま持つものを文字列ではなく木で持ち、位置や参照を木の上で書き換える。

- **`Tree`**: ブックの部品のために作った木。1 回読み、数か所を書き換え、保存のたびに書き、モデルと一緒に複製する。十数ノードの図形（1 つのブックに数千個ある）から、数百万ノードの部品まで持てる。初めは xot（`indextree` のアリーナと、接頭辞・名前空間・ローカル名の登録）の形を取っていたが、その形をやめて作り直した（`indextree` への依存も外した）。
  - ノード: 1 つの `Vec` に 32 バイトずつ、読んだ順に並べる。親・前の兄弟・次の兄弟・最初の子の番号、ノードの種類か要素名の番号、文字列の位置と長さ、世代を持つ。最後の子は「最初の子の前」にある（兄弟は後ろ向きに輪にしてあるので、最後の子の番号を別に持たない）。
  - 文字列（名前・属性の値・テキスト）: 1 つの `String` に続けて置き、位置と長さで指す。書き換えた値は、元の場所に収まれば上書きし、収まらなければ末尾に足す。どこからも指されない分が半分を超えたら詰める。
  - 属性: 1 つの `Vec` に、要素ごとのリストで持つ。名前空間の宣言（`xmlns:a`）も属性の 1 つとして、読んだ位置に持つ。
  - 名前: 書かれた形（`a:xfrm`）で 1 回ずつ持ち、番号 1 つで比べる。接頭辞は読んだまま持ち、そのまま書く（Excel は `mc:Ignorable="x14ac"` や `mc:Choice Requires="a14"` のように値の中で接頭辞を名指しするので、書くときに付け替えられない）。7 バイトまでの名前（`c`・`v`・`a:xfrm`・`xdr:col` など大半）は、長さと中身を 64 ビットの鍵 1 つにして比べる。名前が 64 個までは表を作らず鍵を順に比べ、超えるとハッシュ表にする。
  - 木 1 つのメモリの確保は、大きさによらず 4 回（名前が 64 個を超えると 5 回）。読み込みでノードごとの確保はしない。複製はメモリのコピー 4 回。
  - `Node` は場所の番号と世代。ノードを消すと、その場所の世代が進み、古い `Node` は何も指さなくなる（読めば `None`、書き換えは何もしない）。消した場所を新しいノードが使っても、古い `Node` はそれに届かない。モデルが `Node` を持ったまま（絵の `o:relid` を持つ要素、アンカーの `col`・`row`）利用者が木を書き換えても、別の要素を書き換えることが無い。
  - 読んだままの木（ノードを足したり動かしたりしていない木。消すことと値の書き換えは含まない）は、名前での検索を配列の走査でする。リンクをたどるより 3 倍速い。
  - 自分自身や自分の中のノードの下に移す操作は、何もしない。
  - DTD・実体の宣言・HTML の書き出し・Unicode の正規化は無い。パーサーは quick-xml だけ。
  - 読み方: 文書（`Tree::parse`）、流し読みの途中の要素 1 つ（`Tree::read_element`）。まわりで宣言された名前空間は `Context` で持つ（`Arc`。同じ場所で読んだ木が共有する）。VML の終了タグの無い `<br>` は `ReadOptions::lenient_br` で空要素として読み、`<br/>` で書く。
  - 書き方: リンクをたどって書く（再帰もスタックも使わないので、深い木でスタックが尽きない）。単独で書くときは、上（木の中の祖先と `Context`）で宣言された名前空間のうち使っているもの（要素・属性の接頭辞と、`Ignorable`・`Requires` の値）を先頭の要素で宣言する。部品の中に書くときは、部品のルートが宣言するもの（`WrittenScope`）を除く。
  - 値は読んだ文字（エスケープを解いたもの）で持ち、書くときにエスケープする。中身の無い要素は `<a/>`、終了タグ付きで読んだもの（`<a></a>`）はそのまま書く。
  - 比べるとき: `Tree::canonical_xml`（名前空間の宣言を先頭の要素に接頭辞の順でまとめた形）。
  - 確かめ方: 乱数で作った操作（追加・移動・削除・属性とテキストの書き換え・複製）を、素朴に作った木にも同じように行い、書き出した XML・親子と兄弟・検索の結果が一致することを見る（`tree::tests::random_changes`）。
  - 速度（リリースビルド。`cargo test --release --lib tree::tests::speed -- --ignored --nocapture`。かっこの中は作り直す前の同じ測定）:
    - 60 万セルのシートの形の 23 MB（186 万ノード、属性 126 万個）: 読み込み 0.17 秒（0.61 秒）、書き出し 0.045 秒（0.10 秒）、複製 0.03 秒、メモリ 87 MB。名前での検索は 60 万要素で 0.01 秒（30 万要素で 0.09 秒）、60 万要素の属性を読む 0.02 秒、6 万要素の属性の設定 0.007 秒（0.012 秒）・追加 0.005 秒（0.02 秒）、3 万要素の削除 0.012 秒（0.05 秒）・移動 0.001 秒（0.004 秒）。quick-xml の流し読みだけで 0.09 秒かかるので、読み込みはその 2 倍弱。
    - 827 バイトの絵のアンカー 2 万個: 読み込み 0.115 秒（0.36 秒）、複製 0.03 秒（0.21 秒）、書き出し 0.04 秒（0.055 秒）、それぞれ 2 か所を探して書き換える 0.025 秒（0.028 秒）。1 個のメモリは 2.9 KB（40 ノード、属性 16 個、名前 40 個）。
    - セルのあるシートは木にしない（型付きの構造体のほうが小さく速い）。
- **`Unknown`**: 型付きの構造体の欄。構造体が読まない子要素を、元の位置（構造体が知っている子要素の何番目の後か）と一緒に木で持ち、書くときに戻す。知らない属性も持てる。
  - 読むとき: `UnknownReader`。読み込みのループで、子要素をすべて `seen` に見せ、どの腕も読まないものを `keep` に渡す。
  - 書くとき: 元の位置に戻す `Unknown::writer`（`after`）と、スキーマの順に置く `Unknown::ordered`（`before`）。モデルが子要素を足したり消したりする要素（塗りを付ける、効果を足す）は、Excel がスキーマの順でしか読まないので後者を使う。
  - 名前空間: 部品を読む側がルートで `NamespaceScope::enter` を、書く側が `WrittenScope::enter` を呼ぶ（描画と VML）。呼ばれていないときは、Office の決まった接頭辞（`a`・`r`・`xdr`・`a14` など）で補い、使う名前空間をその要素で宣言する。
  - 入れたところ（描画の図形と画像。ROADMAP の 74 の 1 段目）: テストのブックの図形・画像・グループのアンカー 631 個と、Excel 2021 の形で図形が持てるものを書いた描画（`tests/test_files/drawings/rich_shapes.xml`）が、モデルから書いても読んだとおりになる（`tests/drawing_model_gaps.rs`。読んだまま持つアンカーを捨てて、モデルから書いて比べる）。
    - `xdr:spPr`（`ShapeProperties::unknown`: `a:pattFill`・`a:grpFill`・`a:scene3d`・`a:sp3d`・`a:effectDag`・`a:extLst`・`a:custGeom`）、`a:effectLst`（`EffectList::unknown`）。モデルで塗りを設定すると、読まない塗り（`a:pattFill`・`a:grpFill`）は消える。
    - `xdr:cNvPr`（`NonVisualDrawingProperties::unknown`: `a:hlinkClick`・`a:hlinkHover`・`a:extLst` の `a16:creationId`・`adec:decorative`。コントロールの写しの `a14:compatExt` は読んだものの `spid` を書き換える）。
    - 文字: 段落（`Paragraph::unknown`: `a:br`・`a:fld` を元の位置に）、`a:pPr`（`ParagraphProperties::unknown`: 行間・箇条書き・タブ。`marL` などの属性）、`a:rPr`（`RunProperties::unknown`: 強調表示・リンク・効果。スキーマの順に書くようにした。`a:ln` の前に `a:solidFill` を書いていた）、`a:lstStyle` の各段（`TextParagraphPropertiesType::unknown`。空の段・`a:extLst` も）。`a:lstStyle` が無かったものには書かない。
    - 色: `a:solidFill` とスタイルの参照（`a:lnRef` など）の、モデルにない種類の色（`a:prstClr`・`a:scrgbClr`・`a:hslClr`）。色の変換（`a:lumMod` など）は読んだ順に書き、モデルにない変換（`a:hueMod`・`a:gamma` など）も持つ（`SchemeColor::unknown`・`RgbColorModelHex::unknown`）。変換は書く順に効くので順を変えると色が変わる。
    - 効果: `a:glow`・`a:outerShdw` のモデルにない色と属性（`Glow::unknown`・`OuterShadow::unknown`。`a:glow` の `a:prstClr`・`a:srgbClr` はモデルが読む）、反射（`Reflection`。属性はスキーマの順に書く）、`a:prstClr` の `a:alpha` 以外の変換（`PresetColor::unknown`。中身の無い `<a:prstClr/>` を読めず、図形ごとモデルに入らなかった）。
    - 線（`Outline::unknown`: `a:pattFill`・`a:custDash`・`a:extLst`）。スキーマの順に書くようにした（`a:prstDash` を矢印の後に書いていた）。
    - 画像の `a:blip`（`Blip::unknown`: 透明度・グレースケール・明るさ・アート効果 `a14:imgProps`）。読んだものには `a14:useLocalDpi` を足さない。`xdr:blipFill`（`BlipFill::unknown`: 並べて敷く `a:tile`、属性の `dpi`。`a:stretch` の無かったものには書かない。モデルで `stretch` を設定すると `a:tile` は消える）。
    - 文字の `a:bodyPr`（`BodyProperties::unknown`: `a:scene3d`・`a:sp3d`・`a:flatTx`・`a:extLst`。スキーマの順に書く）。`xdr:txBody` はスキーマ上 `a:bodyPr`・`a:lstStyle`・`a:p` だけなので欄は無い。
    - グループ: 中身を描く順の 1 つの列で持つ（`GroupShape::items`、`GroupItem`: 図形・画像・コネクタ・グループ・モデルにないもの）。コネクタと入れ子のグループが落ち、図形と画像の順が変わっていた。`xdr:cNvGrpSpPr`（`a:grpSpLocks` を読んでいなかった）、`xdr:grpSpPr` の塗りと効果も。
    - コネクタ: `xdr:cNvPr` に子があると読んでいなかった（id と名前が落ちた）。`a:cxnSpLocks`。
    - グラフの枠: `xdr:graphicFrame` は読んだまま木で持つ（2026-12-12 から。型付きの `GraphicFrame` はない）ので、`macro` 以外の属性も `a:graphicFrameLocks` も落ちない。
    - 図形の属性: `textlink`（`Shape::text_link`）・`fLocksText`（`Shape::locks_text`）。読んだものに無い `macro`・`textlink`・`xdr:style`・`a:avLst` は書かない（新しく作ったものには Excel のように書く）。
    - 属性の値の改行とタブは文字参照（`&#xA;`）で書く（そのまま書くと読む側で空白になる。画像の代替テキストの改行が消えていた）。
  - リレーション: モデルが読まない木の中の `r:id` など（図形のリンク `a:hlinkClick`、グループの中のグラフ）は、アンカーが持つ部品（`AnchorParts`）のリレーションを指す。アンカーはモデルから書き、そのリレーション（と部品）を書いて、木を書くときに属性の id を書き出す id に置き換える（下の「リレーションの id」）。以前は変えた図形のリンクが消えていた。
- アンカー（2026-12-10 から）: 2 つのセル・1 つのセル・シートのアンカー（`TwoCellAnchor`・`OneCellAnchor`・`AbsoluteAnchor`）は、位置だけが違い、中身（図形・コネクタ・画像・グループ・グラフの枠・`clientData`）を同じ型（`AnchorContent`）で持つ。モデルが読まないオブジェクト（SmartArt・インク・1 つのセルやシートのアンカーのグラフなど）は、アンカーごとではなく、そのオブジェクトだけを木（`AnchorContent::other`）で持ち、アンカーはモデルが読む。木の中の `r:id` などは、図形のリンクと同じく、アンカーが持つ部品（`AnchorParts`）のリレーションを指す。以前はシートのアンカーと、モデルが読まないオブジェクトのアンカーを、アンカーごと木で持っていた。
  - `mc:AlternateContent`（2026-12-10 から）: `AlternateContent`（`WorksheetDrawing::alternate_content_collection`）。`mc:Choice` ごとに `Requires` と宣言する名前空間とアンカー、`mc:Fallback` のアンカー（`AlternateAnchors`）を持ち、アンカーは上のアンカーの型（`DrawingAnchor`）で読む（中のグラフの枠はモデルに読まず `other` に）。コントロールと埋め込みオブジェクトの写し、スライサー・タイムライン・新しい種類のグラフなど。ほかのプログラムが `mc:AlternateContent` で包まずに書いた写し（`a14:compatExt` のある図形のアンカー）は、読むときに Excel の形（`Requires="a14"` の `mc:Choice` と空の `mc:Fallback`）に包む（`AlternateContent::mirror_of`。読んだ形では書かない）。オブジェクトの編集（2.3）、コントロールの写しの書き換え（2.5）、行と列の挿入と削除は、`Choice` と `Fallback` のアンカーすべてにかける。アンカーは図形と同じくいつもモデルから書く（`Choice` の外の名前空間の宣言の位置などは読んだままにならない）。以前は `mc:AlternateContent` をアンカーごと木で持ち、木の上で変えていた。
  - 埋め込みオブジェクトの写し: 読んだものは描画の `mc:AlternateContent` の 1 つとして、描画の中の位置（重なり順）のまま持つ。以前はシートの `OleObjects` が持ち、描画の最後にまとめて書いていた。埋め込みオブジェクト（`OleObject`）は写しを持たない（2026-12-12 から。`OleObject::two_cell_anchor` はない）: モデルで作るときは、写しを `AlternateContent::mirror_of(アンカー)` で作って `WorksheetDrawing::add_alternate_content` で描画に足す。写しが指す VML の図形の番号は、写しの `cNvPr` が持つ（`NonVisualDrawingProperties::control_shape_id`・`set_control_shape_id`）。
  - 接頭辞（2026-12-10 から）: 描画は名前空間で読む。`xdr`・`a` などでない接頭辞（既定の名前空間も）で書かれたものは、読む前に Office の接頭辞に直す（`helper::prefixes::office_prefixes`。要素・属性の名前と `Requires`・`Ignorable` などの値。ほかの接頭辞と重なるものは `nsN` に）。以前はそうしたアンカーをモデルが読めず、アンカーごと木で持っていた。
  - グラフ: 枠（`AnchorContent::other` の木の `xdr:graphicFrame`）をアンカーが持ち、グラフの部品はアンカーの `AnchorParts` が持つ（型付きのモデル `Chart` は 2026-12-12 に消した）。アンカーはモデルから書き、枠の `c:chart` は書くときにその部品のリレーションを指す。部品の差し替えは `set_chart_xml`、追加は `add_object`。以前はアンカーごと木で持っていた。
- 文字列から木にしたもの: フォームコントロールと ActiveX コントロールの VML の図形（`VmlControlShape`）。`add_object` が作る図形・線・テキスト ボックス・絵のアンカーは構造体を直に組み立てる（XML の文字列を作ってモデルに読ませない。グラフの枠と、テキスト ボックスのスタイルの `a:scrgbClr` だけは、モデルが木で持つものなので、決まった断片を木にする）。位置（`x:Anchor`）と数式（`x:FmlaLink` など）は木の要素を書き換え、リレーションの id は、それを持つ属性に書くときに設定する。2026-12-10 から、次のものも木で持つ:
  - シートとブックの、読んだまま持つ要素（`KeptContent`: `extLst`・`controls` の外の要素・ユーザー設定のビュー・範囲の編集の許可など）。部品のルートで宣言された名前空間を `Context` に持って読み、書くときは部品のルートが宣言するもの（`WrittenScope`）を除く。リレーションの id は下の「リレーションの id」のとおり。行・列の挿入と削除（`KeptAreaXml`）とシートの名前の変更は `helper/rewrite.rs` の `rewrite_xml`・`remove_marked_tree`・`remove_emptied_tree` が木の上で行う。
  - 読んだ `v:shapetype`。VML の `v:shape` は 1 回だけ木に読み、メモの枠と埋め込みオブジェクトの図形はその木から `vml::Shape` を作る（`Shape::read_node`）。コントロールの図形は木をそのまま持つ（`VmlControlShape::from_tree`）。
  - テーマ（`Theme` の木）、スタイルの `colors`・`tableStyles`・`extLst`、フィルターの条件（`FilterColumn`。`read_raw_element` から）。
  - 読んだまま持つ部品（`KeptPart`: グラフとそのスタイル・色、ピボットテーブルとキャッシュの定義、スライサー・タイムライン、コントロールのプロパティ、ActiveX のパート、SmartArt、外部リンク、接続とクエリ）。XML の宣言とその後の空白は読んだまま持ち（木にすると改行が正規化されるため）、数式の参照の付け替え（`c:f`）・シートの名前の変更・範囲の書き換えは木の上で行う。XML の部品は大きさによらず木にする。ピボットのキャッシュのレコード（大きく、値だけで、何も書き換えない）、XML でないもの（ActiveX のデータ、埋め込み）、整形式でない XML はバイト列のまま持ち、書き換えない。以前は 4 MiB を超える XML もバイト列で持ち、参照の書き換えを流し読みでも書いていた（木の上と同じ書き換えを 2 通り。2026-12-10 まで）。テストのブックの部品は大きいもので 32 KB（グラフ）。
- シートの `controls` 要素は、モデル（`SheetControls`）が書くときに木を組み立て（`to_tree`）、読んだまま持つ要素と同じく `write_tree` で書く（2026-12-10 まで文字列で組み立て、名前空間の宣言とリレーションの id を文字列の置き換え `finish_xml` で直していた）。
- まだ文字列やバイト列のもの: 上の大きい部品、ふりがな（`read_raw_element`。文字列ごとに木を作るほどではなく、形を変える編集もない）、フォームコントロールのプロパティの部品（`FormControlProperties::to_xml`）。
- リレーションの id（`writer/relationships.rs` の `PartRelationships`）: 部品（パッケージ・ブック・シート・描画・VML・テーブル・読んだまま持つ部品）ごとに 1 つの表を持ち、部品を書きながら id を決め、最後にその表を `.rels` として書く。
  - 先に予約: 読んだまま書くもの（`KeptContent` の要素、アンカーの `AnchorParts`、コントロール、`KeptPart` の中身）が参照するリレーションを、部品を書き始める前に読んだ id で取る（`add_read`。空いていればその id、取られていれば新しい id）。`SmartArt` のデータ（`dsp:dataModelExt` の `relId`）のように、読んだままの部品が描画のリレーションの id を名前で持つものも、ふつうは読んだ id のまま書ける。違う id になったとき（別の描画から写したアンカーと重なったとき）だけ、データの部品の `relId` を書き換えて書く。
  - そのほか（モデルが書くハイパーリンク・印刷設定・描画・テーブル・OLE・画像・グラフ）は、XML に書くところで `add` が `rId1` から空いている番号を出す（同じ種類・同じ行き先なら同じ id）。
  - 読んだままの木の中の id（接頭辞の付いた属性の値）は、書くときに予約で変わったものだけ書き出す id に置き換える（`renamed` → `tree::RelationshipIds`）。シートとブックは部品全体で 1 つ、描画はアンカーごと（別の描画から写したアンカーは読んだ id が重なりうる）。コントロールの木も読んだ id で組み立てるので、同じ置き換えで済む。ここで作ったもの（コントロールの追加）は `rIdNew…`（`MADE_ID`）を読んだ id の代わりに持ち、必ず新しい id で書く。
  - 以前（2026-12-10 まで）は、元の umya がシートとブックの XML と `.rels` で別々に番号を数え（順がずれると参照がずれる）、描画と VML は `rel_list`（`"CHART"`・`"IMAGE"`・`"KEPT"` の文字列の印）で数え、読んだままのものは `rIdKept…`・`rIdCtrl…`・`rIdDgm…` の名前の id と、アンカーごとの属性の場所の一覧（`uses`）・コントロールの文字列の置き換えで書いていた。
- アンカーが持つ部品（`AnchorParts`）: 読んだときに、アンカーが参照するリレーションのうちモデルの画像でないもの（グラフ・SmartArt のデータ・リンク・モデルが読まない絵）があれば、そのリレーションと部品を持つ。アンカーそのものはモデルだけが持つ。読んだときにモデルから書いてみて比べる処理（`written_alike`）、保存のたびのハッシュ、行・列の編集でモデルと木の両方を動かす処理は 2026-12-12 になくした。
- 描画の読み込みの入口は 1 つ（`read_drawing`）。描画を 1 回流し読みし、ルートの子要素ごとに、モデルがファイルのバイト列のまま読む。グラフと図形のアンカー、`mc:AlternateContent` は、そのバイト列から木も作り、参照する部品を調べる（`AnchorParts`）。モデルが読まないオブジェクトを持つもので、ファイルに無い部品を参照するものは捨てる（モデルから書くと、別のリレーションを指す id になる）。子要素の種類を先に調べる前読み（`ChildKind`）はやめた。以前は、`take_anchors` がグラフと図形のアンカーを切り出して木にし、残りのバイト列を組み直してモデルに読ませ、切り出したアンカーは木を XML に書き直してからモデルがもう 1 度読んでいた（2026-12-10 まで）。

## 6. 開発

### 6.1 方針

**ブックの編集はこのクレートのモデルの上で作る。** RAS の `patch`（書き出したブックの XML をその場で書き換える仕組み）に新しい編集を足さない。
`patch` でしかできない編集を見つけたら、`patch` を広げるのではなく、このクレートのモデルとその編集の API を足して、RAS はそれを呼ぶ。
編集のためにブックを書き出して読み直すこと（モデルにかけられない編集を書き出したファイルにかけ、そのシートをモデルに読み直す、など）もしない。
モデルにかけられない編集は、理由を返して断る（何も変えない）。`patch` は、まだモデルに移していない編集と、移した編集が同じ結果になることを比べるテストのために残る。

**リレーションは 1 つの仕組みだけで扱う。** 部品のリレーションの id は、部品ごとに 1 つの表（`writer/relationships.rs` の `PartRelationships`。5 章の「リレーションの id」）で決める。
それとは別の経路（id の対応表、仮の名前を付けて書いた後に id を付け替えること、部品ごとの独自の採番など）を新しく作らない。
読んだ id を保ちたいものは、書く前にその表に読んだ id で入れ（`add_read`・`reserve`）、読んだままの木の id は表の `renamed` で置き換える。表で足りないことが出てきたら、表のほうを広げる。

### 6.2 ブランチ

| ブランチ | 中身 |
|---|---|
| `main` | 本流（既定のブランチ）。xljs と RAS はどちらもこのブランチを使う |
| 作業ブランチ | xljs・RAS の作業ブランチと同じ名前で作る。できたら `main` に取り込み、消す |

### 6.3 xljs と RAS から使う・CI

- xljs・RAS は crates.io の `umya-spreadsheet = "3.1"` を `Cargo.toml` の `[patch.crates-io]` でこのフォークの `main`（`git = "https://github.com/cool0707/spreadsheet-core", branch = "main"`）に差し替える。`Cargo.toml` は書き換えない。
- 両方の CI は、自分のブランチと同じ名前のブランチがこのフォークにあればそれで組み立てる。xljs は `tools/core-branch.sh`、RAS は `.github/scripts/core-branch.sh`。RAS のビルドは `--locked` なので、その場で `cargo update -p umya-spreadsheet` もする。
- 数式の計算エンジン（`gridcraft/`。2.10）と `spreadsheet-calc`（`calc/`。2.11）も、xljs・RAS はこのフォークの `main` から git で取る（`gridcraft-core = { git = "https://github.com/cool0707/spreadsheet-core", branch = "main" }` など 7 つと `spreadsheet-calc`）。同じ名前のブランチで組み立てるときは、上の 2 つのスクリプトがそのブランチを `.cargo/spreadsheet-core` に取り出し、umya-spreadsheet（`[patch.crates-io]`）と 8 つのクレート（`[patch."https://github.com/cool0707/spreadsheet-core"]`）をどちらもパスで差し替える（Cargo は git の依存を同じリポジトリの別のブランチで差し替えられない）。
- `spreadsheet-calc` は umya-spreadsheet にパス（`path = ".."`）で依存する。git で取ったときのそのパッケージの出どころは、このリポジトリの同じブランチ・同じコミットで、ホストが `[patch.crates-io]` で差し替えた umya-spreadsheet と同じものになるので、umya-spreadsheet は 1 つだけ組み立てられる（パスで差し替えたときも、同じフォルダーになるので 1 つ）。ホストの `[patch.crates-io]` と `spreadsheet-calc` の依存は、同じブランチを指しておく。
- 手元で試すとき: `cargo test --config 'patch.crates-io.umya-spreadsheet.path="../spreadsheet-core"'`。`Cargo.lock` が書き換わるのでコミットしない。
  - 計算エンジンも手元のものにするときは、`.cargo/config.toml` に一時的に `[patch."https://github.com/cool0707/spreadsheet-core"]` を書き、7 つのクレートを `gridcraft-calc = { path = "../spreadsheet-core/gridcraft/calc" }` のように並べ、`spreadsheet-calc = { path = "../spreadsheet-core/calc" }` も足す。
  - RAS のテストには中で `cargo build` を走らせるもの（`crates/ras/tests/offline.rs`）がある。`--config` は引き継がれないので、`.cargo/config.toml` に同じ `[patch.crates-io]` を一時的に書く。
- 作業ブランチを `main` に取り込んだら、xljs と RAS の両方で `cargo update -p umya-spreadsheet -p gridcraft-core`（同じリポジトリなので、計算エンジンの 7 つも一緒に進む）を実行し、`Cargo.lock` だけを進めてコミットする。遅れていると両方の CI が警告する。
- このフォークの CI（`.github/workflows/ci.yml`）: テスト（Ubuntu・Windows）、clippy（`-D warnings`。RAS と同じ Rust 1.97）、rustfmt（`rustfmt.toml` が nightly の設定を使うので、日付を決めた nightly）、`rust-version` の Rust での `cargo check`、計算エンジンと `spreadsheet-calc` のテスト（`cargo test --workspace --exclude umya-spreadsheet`）、RAS のブックを読み書きして数式を計算するクレート（`ras-workbook`・`ras-ovba`・`ras-book`）のテストをこのコミット（umya-spreadsheet と計算エンジン）で。RAS は同じ名前のブランチがあればそれ、なければ既定のブランチ。

### 6.4 整形とテスト

- `cargo test` は umya-spreadsheet だけを、`cargo test --workspace --exclude umya-spreadsheet` は計算エンジンと `spreadsheet-calc` をテストする。
- `cargo clippy --all-targets -- -D warnings`。
- 整形は `cargo +nightly fmt -p umya-spreadsheet`（`rustfmt.toml` が nightly の設定を使う。CI は日付を決めた nightly）。計算エンジンは GridCraft の整形のまま（更新を比べやすくするため）。
  `format_strings` が `\r\n` の途中で文字列を折って中身を変えることがあるので、改行を含む長い文字列は `concat!` で行ごとに分けておく。

### 6.5 調べ方

- 部品・要素・属性の比較は、xljs の `tools/excel-verify/partdiff.py`（`py -I partdiff.py 元.xlsx 保存後.xlsx`）。手元のブックをまとめて調べるなら、`examples/roundtrip.rs` で開いて保存してから（`cargo run --release --example roundtrip -- 元1.xlsx 保存後1.xlsx 元2.xlsx 保存後2.xlsx ...`）、1 冊ずつ比べる。
- Excel で開けるか、Excel から見て同じかは、Windows の実機の Excel で xljs の `tools/excel-verify/features.ps1` などを使う（xljs の `docs/design/excel-verify.md`）。
- 直したものには、元に戻ったら分かるテストを付ける:
  - `tests/excel_compat.rs`: Excel で開けるか、描画。
  - `tests/excel_features.rs`: Excel が作ったブックの機能、ActiveX、SmartArt。
  - `tests/format_fidelity.rs`: モデルから読めるもの、属性。
  - `tests/vba_project.rs`: VBA と署名。
  - `tests/defined_names.rs`: 名前の定義の編集。
  - `tests/workbook_settings.rs`: ふりがな・`fileVersion`・`fileSharing`・`ignoredErrors`・`sheetCalcPr` の設定。
  - `tests/kept_as_read.rs`: 読んだまま持つもの（接続とクエリ、パッケージの部品、ユーザー設定のビューとシート・ブックの要素、ヘッダー・フッターの画像、図形・画像・テーマ・メモの枠、埋め込み）。
  - `tests/unknown_elements.rs`: 構造体が読まない子要素（図形の `spPr`・`effectLst`）が、モデルから書いても残ること。
  - `tests/drawing_model_gaps.rs`: 描画の図形と画像のアンカーをモデルから書いて、読んだとおりになること（テストのブックのすべてと `drawings/rich_shapes.xml`）。重なり順と、グラフの参照するリレーション。
  - `tests/round_trip_drops.rs`: テストのブックをすべて読み書きして、部品ごとに要素（局所名の経路）と属性の数が減ったものを数える（並び・スタイルと共有文字列の番号・リレーションの id・`mc:AlternateContent` で包むかどうかに左右されない。4.1 のものは数えない）。減ったものは `tests/round_trip_drops.txt` にあるものだけであること。一覧を書き直すときは `UPDATE_ROUND_TRIP_DROPS=1`、1 冊だけの落ちるものを見るときは `ROUND_TRIP_ONLY=ファイル名`。
  - `tests/tree_round_trip.rs`: テストのブックを読み書きして、描画のアンカーとコントロールの VML の図形が変わらないこと（要素ごとに `canonical_xml` で比べる。属性の順と空の要素の書き方は問わない）。
  - `tests/form_controls.rs`: フォームコントロールと ActiveX コントロールの VML と描画の写し、シートの `controls` と部品、行・列の挿入と削除、数式の書き換え。
  - `tests/drawing_add.rs`: 図形・絵・グラフの追加（id・名前・アンカー・部品とリレーション）、グラフの部品の書き換え、グループの複製（id の振り直し・名前・つなぎ先・置き場所）、オブジェクトの一覧（順・文字・左上のセル）。
  - `tests/control_edit.rs`: コントロールの編集（位置・削除・文字・設定・プロパティ・表示とマクロ・重なり順・名前、ActiveX のキャプションと大きさ）が 4 つの部品に書かれること。フォームコントロールの追加（4 つの部品、断ったときは変えない、読み直した一覧と文字）。
  - `tests/edit_lines.rs`: 行・列の挿入と削除、シートのコピー、ピボットのキャッシュが 1 つの部品であること。
  - `tests/model_fixes.rs`: モデルの読み方・設定の直し（ハイパーリンクの列の幅など）。

## 7. 本家との関係

- 本家の 3.1.1 から分かれ、3.1.1 の後の本家の直しのうち、このフォークに要るものは取り込んである（3 章の仕組みの 4）。
- 本家の 4.0 系（4.0.0-beta.1 とその後）の直しは、ほぼすべて取り込んである（shrinkToFit、calcPr、数式の `ca`、データテーブルの数式、`activeCellId`、VML の線、テーブルのスタイル、範囲のハイパーリンク、`_xHHHH_`、clippy の直し）。
- 取り込んでいないもの: エラーの作り直し（本家 #271。`XlsxError` を不透明にし、`Workbook::active_sheet` などが `Result` を返す）と zip 9 への移行（本家 #384）。
  どちらも API を変え、版も 4.0 になるので、xljs・RAS（`umya-spreadsheet = "3.1"`）の差し替えが効かなくなる。取り込むときは両方を合わせて直す。
- 以前は本流を `excel-compat`、本家を追うものを `master` と分けていた。2026-12-11 に `excel-compat` を `main` にし、`master` はやめた。
- [CHANGELOG.md](CHANGELOG.md) は本家の 3.1.1 までの変更の記録。

## ライセンス

MIT（[LICENSE](LICENSE)）。計算エンジン（`gridcraft/`）は MIT OR Apache-2.0（[gridcraft/README.md](gridcraft/README.md)）。

## フォーク元: umya-spreadsheet

このライブラリは [umya-spreadsheet](https://github.com/MathNya/umya-spreadsheet)（MathNya さん作）のフォーク。
umya-spreadsheet は、xlsx を読み書きする pure Rust のライブラリで、セルの値と書式・行と列・グラフ・画像・ピボットテーブル・パスワード付きのファイルなどを扱える（[crates.io](https://crates.io/crates/umya-spreadsheet)・[docs.rs](https://docs.rs/umya-spreadsheet)）。
ここにある読み書きの土台はすべて umya-spreadsheet とその貢献者によるもの。本家の使い方・貢献者・本家を使うプロジェクトは本家の README を見る。
