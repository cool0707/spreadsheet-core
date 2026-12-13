# ロードマップ: モデルを正にする

2026-12-12 のコードレビューで決めた整理の道筋。
方針は 1 つ: **ブック（umya-spreadsheet の `Workbook`）を正とし、読み込み・編集・計算・書き出しをすべてその上で行う。**
同じものをモデルの外に二重に持たない。モデルの前後でファイルのバイトや XML を直に触らない。

行数は 2026-12-12 時点の概数。「ホスト」は xljs と RAS。

## 決めたこと

| # | 決定 |
|---|---|
| D1 | umya-spreadsheet は `gridcraft-core`・`gridcraft-formula`・`gridcraft-numfmt` に依存する。数式の解析と書き換え・A1 参照・表示形式はそこに 1 つだけ持つ。 |
| D2 | GridCraft 本家の変更（取り込み元 `8bde636`・2026-11-14 より後）を取り込んでから、追従をやめる。以後 `gridcraft/` は自分のコードとして削り、変える。 |
| D3 | umya のブックに対する `Cells`/`Outline` の実装（アダプタ）を、このリポジトリの 1 つのクレートにする。解析済みの数式・計算結果・スピルはブックが持つ。 |
| D4 | 遅延読み込み（`lazy_read`）は廃止する。 |
| D5 | 型付きのグラフのモデル（`structs/drawing/charts/`・`structs/chart.rs`）は消す。グラフは「枠のアンカー + グラフの部品の木」の 1 つの形で持つ。作成と変更は RAS の `patch/chart.rs` を移した API（XML を作って `add_object`・`set_chart_xml`）で行い、RAS もそれを使う。既存の `new_chart` との互換は取らない。 |
| D6 | 今の `new_chart` で作れて RAS の実装で作れないもの（3-D・バブル・補助円付き円・軸のタイトルなど）は、型付きのモデルを消す前に、移した API に足す（M5）。旧い出力とテストを比べる相手にできるのは消す前だけなので。 |
| D7 | xljs は後から合わせる。RAS は各段階で一緒に直す。 |

## 進め方

- 作業は統合ブランチ（`model-first`）で進め、段階ごとに `main` に入れるかはその都度決める。
  xljs は `main` を見ているので、公開 API を消す段階（M2 以降）を `main` に入れるのは、xljs が合わせられるときにする（それまで xljs は今の `main` か、リビジョンの固定で動く）。
- RAS は同じ名前のブランチで一緒に直す（`tools/core-branch.sh` の仕組み）。
- 各段階の終わりに: `cargo test --workspace`、M0 の往復テスト、RAS のテスト。
- 命名の整理は、その領域を触る段階で一緒に行う（末尾の表）。
- 段階を終えたら README の該当する節と、この文書の状態を直す。

## 状態（2026-12-13）

ブランチ `claude/amazing-sagan-2t2fqw`。M0〜M5 と、M6 の 1〜6（5 の `xml_tree::Node` を消すことを除く）を実施し、M0・M2 から M6 に持ち越したものも片付けた（`helper/prefixes.rs` は調べた結果、残す。下の「M2 の 6（`helper/prefixes.rs`）を残す理由」）。M7 は 7（xljs）を除いて実施した（下の「M7 で決めたこと」の 3 つ）。RAS は同じ名前のブランチで M0〜M7 に合わせた（表示はモデルから描く。下の「M6 で決めたこと」の 6）。M0〜M7 は `main` に取り込んだ。M8 はブランチ `claude/magical-gates-ob0i17` で実施した（xljs を合わせたこと（D7・M7 の 7）も。下の「M8 の進み具合」）。

| 段階 | 状態 | 持ち越したもの |
|---|---|---|
| M0 | 済み | `#[deprecated] get_*` の別名（約 1,900。RAS の置き換えが先）。`extern crate` 2 行。`byteorder`。`OleObject::two_cell_anchor`・`ole_id` の引数・2 つの `vml_style` は M6 で片付けた。 |
| M1 | 済み | 本家 `a13d6261`（v0.20.0）まで取り込み、追従を終えた。`Calc::circular`・手動計算・表示桁の精度は残した。 |
| M2 | 1〜5・7 は済み | 6 の `helper/prefixes.rs` は残す（下の「M2 の 6（`helper/prefixes.rs`）を残す理由」）。往復テストの `SETTLES_LATER` の例外は M6 で外した。 |
| M3 | 済み | 5 の `Coordinate`・`Range`・`Address` は公開の型として残した（下の「M3 で決めたこと」）。 |
| M4 | 済み | 5 の `Cell.coordinate` は調べた結果、M8 へ回し、M8 で消した（下の「M4 で決めたこと」「M8 の進み具合」）。`Cell`・`CellValue` の `set_value_crate` など（公開の関数と動きが違うので別名ではない。名前の整理で）。 |
| M5 | 済み（Excel での確認を除く） | 完了の条件の「作った各種類のグラフを Excel が修復なしで開く」は確かめていない（Excel のない環境で実施した。`cargo run --example charts_all_kinds` が作るブックを Excel で開いて確かめ、結果のファイルを `tests/test_files` に置く）。 |
| M6 | 済み | 5 の `xml_tree::Node` を `tree::Tree` に寄せて消すことは M8 で行った（下の「M8 の進み具合」）。6 の `Sizes::of`・`DefaultFont` は残した（下の「M6 で決めたこと」）。RAS がページの編集をファイルの部品に対して行うこと（描画のファイルをブックとは別に読む理由）は RAS の側の課題。VML の図形の番号と `cNvPr` の id を型で分けることは M8 で行った（`ShapeId`・`ObjectId`。下の「M8 の進み具合」）。 |
| M8 | 済み | 1 の 5 つ（外部リンク・ヘッダー・フッターの絵・ファイルが定義する表示形式・セルの画像・列の幅と行の高さ＝`metrics::FontMetrics`、フォントの表は仮）と 3（xljs）は済み。2 は、保存の後処理（`write_saved_ops`・`deferred`）と読んだ後の zip の読み直しを外し、`ras book edit` のセル・行列・シート・ページ設定・保護・ウィンドウ・名前・入力規則・メモ・ハイパーリンク・テーブル・フィルター（詳細フィルターも）・セルのスタイル・スレッド形式のコメントの編集をモデルで行うようにした（ハイパーリンクはシートが範囲ごとに持つ形に変えた）。`patch` のバイト編集は消した（`patch::apply` はモデルで編集して書き出し、RAS on web のエディタはすべての編集を開いたままのブックで行い、元に戻すは `command::Command` と逆の編集で行う）。`xml_tree::Node` は `tree::Tree`（局所名で読む `tree::Element`）に替えて消し、VML の図形の番号と `cNvPr` の id は型（`ShapeId`・`ObjectId`）で分け、`Cell.coordinate` を消した（セルの場所は置き場所だけ）。フォントの表（数字の幅・行の高さ）は Excel で確かめるまで仮。下の「M8 の進み具合」。 |
| M7 | 済み | 7（xljs を合わせる。D7。下の「M7 でホストから見える名前と動きが変わったところ」）は M8 のブランチで行った。`spreadsheet-calc` がまだ答えないもの（ブックのファイル名、ピボットテーブル）は README の 2.11。RAS に残った (値, 数式) の組（`Held`）と保存しない評価用の `Calc`（`SIDE`）は下の「M7 で決めたこと」（2・3・6）。RAS の `Cargo.lock` は、このブランチを `main` に取り込んでから進める（`main` に `spreadsheet-calc` がまだないので、今のロックには入っていない）。 |

**M2 の 3（この段階で済ませた分）**:
- `PageSetup.object_data`・`OleObject.object_data` は `KeptPart`（読んだ名前と型のまま書く。`object_data()`・`set_object_data()` の公開の形は同じ）。`WriterManager::add_file_at_ole_object`・`add_file_at_excel`・`add_file_at_package`・`add_file_at_printer_settings` は消した。
- ピボットのキャッシュはブックが 1 つだけ持つ（`Workbook` の `kept_relationships`）。ピボットテーブルの部品は自分の複製を持たず、読んだ名前で指す（`KeptRelationship.shared`）。書き換えはブックの分の 1 回、書くのも 1 回で、`WriterManager.shared_parts` は消した。シートを複製すると、複製したシートのピボットテーブルも同じキャッシュを指す（Excel と同じ）。

**M2 の 6（`helper/prefixes.rs`）を残す理由**: `helper/prefixes.rs`（295 行）は、描画の部品を名前空間で読んで Office の接頭辞（`xdr`・`a`・`r`・`a14`…）に書き直す前処理で、呼ぶのは `kept_anchor.rs` の `read_drawing` の 1 か所。Office の接頭辞で書かれた描画（Excel の書くもの）は書き直さず、そのまま読む（`needs_renaming`）。M6 でアンカーの持ち方は 1 つになったが、型付きの読み手は接頭辞付きの名前との照合のままなので、消せなかった。消すのに要ること:
- `structs/drawing/` の読み手（`set_attributes` を持つ 96 ファイル。要素の名前を接頭辞付きのバイト列と比べているのが 81 ファイル・328 か所: `a:` 260、`xdr:` 65、`r:` 3）を、`quick_xml::NsReader` を受けて「名前空間 + ローカル名」で照合する形に変える（引数の型が変わるので、全部の読み手を一度に）。`r:embed`・`r:id`・`r:link` などの属性も同じ。
- 読まない子と属性（`tree::Unknown`・`AnchorContent::other`）は、読んだ名前のまま木に持ち、Office の接頭辞で書く要素の中に書く。読んだ接頭辞が Office のものと違う・重なるときに、木の側で付け替える（今 `prefixes.rs` がしていること）か、宣言を持って書く必要がある。`AnchorParts::read` が属性の接頭辞（`r:`）でリレーションの id を探すところ、`a14:compatExt` を探すところ、`mc:AlternateContent` の `Requires`・`Ignorable` の接頭辞の並びも同じ。
- つまり、接頭辞の付け替えはなくならず、読み手と木に移る。シートの読み手も同じ形（`reader/xlsx/worksheet_namespace.rs`: 名前空間を解決して、旧来の読み手に接頭辞のない名前で渡す。Excel の書いた名前ならそのまま読む）なので、描画だけを変える理由は薄い。型付きの描画の読み手を書き直すとき（木から読む形にするなど）に、名前空間での照合と一緒に行う。

往復テストの `SETTLES_LATER` の例外（`drawing_picture.xlsx`）は外した: アンカーをいつもモデルから書く（M6 の 2）ので、1 回目と 2 回目の書き出しが同じになった。

**M3 で決めたこと**:
- **数式の書き換えの形**: ホストに渡すのは文字列ではなく木（`helper::formula::FormulaFn = dyn FnMut(Option<&str>, &Expr) -> Option<Expr>`）。`CellFormula::parsed` に持たせるものは `ParsedFormula`（`expr`・`rewritten`）を実装し、書き換えはその木と文字列を一緒に更新する。
- **`gridcraft-formula` に移したもの**: ファイルでの数式の書き方（`gridcraft_formula::file`。`xlsx-formulas` の `fmla`・`tables` は再エクスポート）。字句解析は外部ブックへの参照（`[1]Sheet1!A1`・`[1]!名前`）を読み、`#REF!$A$1` を `#REF!` として読む。
- **`Coordinate`・`Range`・`Address` は残す**: `$` の有無と `A:C`・`1:3` のような片側だけの参照を文字のまま往復させる型で、`gridcraft_core` の `CellRef`・`RangeRef` はそれを持たない。解析は 1 つ（`helper::coordinate::index_from_coordinate`。`rewrite::parse_point`・`is_address` もこれを呼ぶ）、シート名の引用の規則も 1 つ（`gridcraft_core::addr::quote_sheet`。`helper::address::join_address`・`Address::address` が呼ぶ）。型を `RangeRef` に替えるのは M5（範囲の型に `gridcraft-core` を使う）で行う。
- **消したもの**: `helper/formula.rs` の旧トークナイザ、`helper/sheet_rename.rs`、`traits.rs`（`AdjustmentCoordinate` など 4 つ）、`kept_parts::Shift`・`CellRef`・`adjust_formula`・`adjust_range`、`helper/number_format*`、`helper/date.rs`、`SheetAreas`・`Worksheet::areas`・`restore_areas`（RAS は使っていなかった）、`Worksheet` の名前の欄、`insert_new_row*`・`insert_new_column*`・`remove_row*`・`remove_column*`、`Workbook::ref_error`、依存の `fancy-regex`・`jiff`。

**M3 でホストから見える動きが変わったところ**（xljs を合わせるときに見る）:
- シートを消したときの参照は `#REF!`（前は `#REF!$B$2` の形）。
- 書き換えた数式のシート名は、必要なときだけ引用符で囲む（前は常に `'元'!$B$2`）。書き換えた数式は `gridcraft_formula` の印字の形になる（`1E+3` → `1000` など）。解析できない数式はそのまま残す。
- `Cell::formatted_value` は Excel の表示のとおり（`_)`・`_ ` の空白を残す、`AM/PM` は大文字、`[$-411]ggge` は元号）。
- `DefinedName::address`・`set_address`、`Formula::address_str`・`set_string_value`、`office::excel::Formula::value` は `text`・`set_text` に。`Worksheet::defined_names*` はない（`Workbook::defined_names*` と `local_sheet_id`）。
- `Workbook::edit_lines(sheet, &LineEdit)`・`rewrite_formulas(&mut FormulaFn)` の引数。`helper::date` は `gridcraft_core::date`。
- 共有数式のメンバーの `text` は空ではなく、ばらした数式。

**M4 で決めたこと**:
- **共有文字列**: ブックの `SharedStringTable` は読んだ項目の並びだけ（読むときにセルが引く）。書き手は自分の表（`SharedStrings`）を書くたびに作り、ふりがなも装飾もない文字列はセルの `Arc<str>` をそのままキーにする（項目を作らない）。リッチテキスト・ふりがな付きは項目の XML をキーにする。書き出しはブックを変えない。
- **スタイル**: `Style` とその中の型は `Hash` を導出する（`f64` を持つ `DoubleValue`・`Color` は手書き）。`Stylesheet` はスタイルのハッシュ → `maked_style_list` の位置の表（`style_index`）を持ち、候補を `==` で確かめる。フォント・塗りつぶし・罫線・dxf の表は `==` で探す（数が少ない）。md5 の `hash_code`・`get_hash_code`・`hash_string`・`md5_hash` と依存の `md-5` は消した。
- **行と列の寸法**: `cell_mut`・`set_cell` は行・列の寸法を作らない（新しいセルは、行か列に書式があればそれを写す）。書き手は `Cells` の行を順に歩き、行の寸法は引くだけ。寸法のない行は何も設定のない `<row>` として書く。寸法だけの行（セルなし）は間に挟んで書く。列（`Columns`）は列番号の順序付きの表。
- **セルの反復**: セルは行・列の順に持っているので、`cells()`・`Cells::iter`（前の `iter_collection`。M8 から `(列, 行, &Cell)`）がその順で返す 1 つの形。`cells_sorted`・`collection`・`collection_sorted`・`collection_mut`・`collection_by_row`・`collection_by_column`・`*_to_hashmap`・`iter_cells_sorted_by_*`・`iter_coordinates_sorted_by_*`・`iter_rows_with_cells_by_column`・`iter_columns_with_cells_by_row`・`cell_by_range`・`set_fast`・`Cells::set`・`Cell::set_obj` は消した。`_crate` の別名のうちシートのセル・行・列のもの（`cells_crate`・`row_dimensions_crate`・`column_dimensions_crate`）は消した。
- **`Cell.coordinate`（5 の調べた結果）**: 置き場所（行の束と `(列, Box<Cell>)`）から求められるので、持たなくてもモデルは成り立つ。ただ `Cell::coordinate()` はセル単体から座標を読む公開の関数で、core 37・RAS 13・xljs 27 か所が使い、`set_cell(Cell)` もセルの座標で置き場所を決める。消すには反復を `(列, 行, &Cell)` で返し、`set_cell` に場所を渡す形にホストごと変える必要がある。xljs を合わせる M8 で行う。それまでは今のとおり（行・列の編集で座標を書き換えてから `Cells::reindex`。呼ぶのは `Cells` の中の 2 か所だけ）。`$` の固定の欄（セルあたり 2 バイト＋詰め物）もそのとき消える。→ M8 で消した（下の「M8 の進み具合」）。

**M4 でホストから見える動きが変わったところ**（xljs を合わせるときに見る）:
- セルに書いただけの行・列は寸法を持たない: `row_dimension(n)`・`column_dimension_by_number(n)` は `None`、書き出しに `<col>` が出ない（前は触った列がすべて既定の幅で出ていた）。
- `column_dimensions()` は列の順の `Vec<&Column>`、`column_dimensions_mut()`・`cells_mut()` は反復子（`Vec` ではないので `retain`・`push`・代入はできない）。列を入れ替えるのは `set_column_dimensions(列の並び)`、1 つ置くのは `set_column_dimension(Column)`、間引くのは `retain_column_dimensions(|c| ...)`。
- `Worksheet::active_cell`・`set_active_cell`（選択は `sheet_views` の `Selection`）、`sheet_state`・`set_sheet_state`（書き出されていなかった。`state`・`set_state` を使う）はない。
- `cells_sorted()` は `cells()`、`collection_by_row` などは `cell_collection()` の `iter_cells_by_row`・`iter_cells_by_column`・`iter_block`。
- `has_sheet_data()` は、行の寸法かセルがあれば真。

**M5 で決めたこと**:
- **API の名前**: `drawingml::chart_spec` の `ChartSpec`・`ChartKind`・`ChartSeries`・`ChartTitle`・`SeriesName`・`Categories`・`ChartPoint`・`SourceCell`・`series_of_source`、`Workbook::add_chart`・`set_chart`・`chart_xml`・`chart_points`、`Worksheet::chart_spec(id)`（`chart(id)` は消す前の型付きの関数と名前が重なったので `chart_spec`）。言語は引数（`"ja-JP"`）。
- **種類は 39**: RAS の 25 に、3-D の縦棒・横棒（集合・積み上げ・100%）・折れ線・円・面（積み上げ・100%）、バブル、補助円付き円・補助縦棒付き円を足した。旧い `new_chart` の出力は不正確（バブルに系列がない、3-D 円の系列に `c:smooth` など）だったので基準にせず、スキーマの子要素の順序で書いた。
- **足した設定**: 縦軸・横軸のタイトル（`category_title`・`value_title`）、系列の名前を文字列で（`SeriesName::Text`）、データ点の名前（`Categories::Texts`）、バブルの大きさ（`ChartSeries::sizes`）。
- **キャッシュの値**: `Workbook::chart_points` がモデルのセルから埋める。まだ保存していない計算結果を持つホスト（RAS）は、`ChartSpec::xml` に値を答える関数を、`series_of_source` にセルの種類を答える関数を渡す。
- **枠の型も消した**: 4 の一覧に加えて、グラフの枠の型付きのモデル（`GraphicFrame`・`Graphic`・`GraphicData`・`NonVisualGraphicFrameProperties`・`NonVisualGraphicFrameDrawingProperties`・`spreadsheet::Transform`）と、それだけが使っていた型（`drawing::Offset`・`Extents`・`PatternFill`・`ForegroundColor`・`BackgroundColor`、`office2010::drawing`、`SByteValue`・`UInt16Value`、`ChartType`）も消した。グラフの枠は、読んだものも作ったものも `AnchorContent::other` の木で、グラフの部品はアンカーの `KeptAnchor` が持つ。読むときに「型付きで読めるか」を試して読み直す分岐（`is_support`・`charts` の引数）はない。
- **読み戻しのタイトル**: 複数の段落は改行でつなぐ（RAS は続けてつないでいた）。

**M5 でホストから見える動きが変わったところ**（xljs を合わせるときに見る）:
- `structs::Chart`・`ChartType`・`drawing::charts::*`、`Worksheet::add_chart(Chart)`・`chart_collection*`・`chart`・`charts`、`WorksheetDrawing::chart_collection*`・`graphic_frame_collection*`、`TwoCellAnchor::graphic_frame*`・`is_support` はない。グラフは `chart_frames()`・`chart_xml(id)`・`chart_spec(id)` で読み、`Workbook::add_chart`・`set_chart`（か `add_object`・`set_chart_xml`）で作る・変える。
- 読んだグラフの枠は、どれも `AnchorContent::other`（前は、型付きで読めるグラフだけ `graphic_frame` で、描画とは別の `chart_collection` にあった）。重なり順・位置・名前の変更は `edit_object`。
- グラフの複製（`duplicate_object`）は前と同じく `AddError::NotCopied`。

**M6 で決めたこと**（1〜4）:
- 描画は、アンカーと `mc:AlternateContent` を文書の順の 1 本の並びで持つ（`WorksheetDrawing::items()` の `DrawingItem::{Anchor, Alternate}`）。並びの順が描く順で、足したものは最後。`Place`・`Slot`・`ToWrite`・`Model`・`Image` の構造体はない。画像は「絵かグループを持つアンカー」で、`DrawingAnchor` の関数（`new_image`・`change_image`・`image_name` など）で扱う。
- アンカーはいつもモデルから書く。読んだときにモデルから書いてみて比べる処理（`written_alike`）、`Debug` のハッシュ、行・列の編集で木も動かす処理（`adjust_both`・`move_both`）はない。消す前に、テストのブックのアンカー 1392 個（部品を参照するもの 61 個を含む）をモデルから書いて読んだものと比べ、違いが 1 個（比べ方の都合: 自分で `xmlns:a` を宣言する `a:blip`）だけなのを確かめた。
- アンカーが持つのは、モデルが読まない中身が参照する部品だけ（`AnchorParts`: グラフの部品・SmartArt・リンク。`KeptShape` はない）。`KeptAnchor` はない（読むときは `AnchorParts::read` が、アンカーの参照する部品を集める）。
- 効果（影・光彩・反射）は構造体の上で変える（3）。`EffectList` は反射を型で持ち（`Reflection`。属性 14 個は書いたままの文字列）、`Glow` は `a:prstClr`・`a:srgbClr` も型で読む。色の変更は `EffectColor::recolor` の 1 か所（`Glow::color_mut`・`OuterShadow::color_mut`）で、モデルの色か、読んだままの色（`a:sysClr`・`a:hslClr`・`a:scrgbClr`。`Unknown` の木）の上で行う。透明度（`a:alpha`）はほかの変換の後に書く（`SchemeColor`・`RgbColorModelHex`・`PresetColor` の `set_alpha_last`、`Transforms::put_last`）。前の実装（一覧を書いて木で変えて読み直す）と書くものを比べ、違うのは 3 つ: 反射の属性がスキーマの順になる（前は足した属性が最後）、読んだままの子（`a:innerShdw`・`a:sysClr` など）に余分な `xmlns:a` が付かない、光彩にぼかし・角度・距離を与えても書かない（`a:glow` に無い属性で、前は書いていた）。
- コントロールの写しの文字の書式（`format_text`）は `TextBody` の上の 1 実装（3）。前の `format_tree_text` は、`TextBody` を書いた木を変えて読み直すためのもので、木で持つ文字はなかった。`RunProperties` に `set_other_attribute`（下線 `u`）・`remove_fill`・`remove_fonts`、`Paragraph` に `run_mut` を足した。書くものは前と同じ。
- `add_object` は `TwoCellAnchor` と `Shape`・`ConnectionShape`・`Picture` を直に組み立てる（3）。XML の文字列、`KeptAnchor::made`・`made_with_part`・`into_model_shape`・`into_model_frame`、絵のための偽の `PartStore`（`of_parts`・`relationships_made`・`Held`）はない。グラフの枠（`AnchorContent::other`）とテキスト ボックスのスタイルの `a:scrgbClr`（`StyleMatrixReferenceType::unknown`）は、モデルが木で持つので、決まった断片を木にする。グラフの部品は `AnchorParts::of_part` で持たせる。足したもの: `Blip::set_plain`（`a14:useLocalDpi` を書かない。前の `add_object` の絵と同じ形にするため）、`NonVisualShapeProperties::set_text_box`。図形・線・矢印・テキスト ボックス・絵・グラフと、その複製について、書いた描画・リレーション・[Content_Types] が前と 1 バイトも違わないことを確かめた。`duplicate_object` は前から構造体の複製で、変えていない。
- テーマは、読んだ木を書き、名前・`a:clrScheme`・`a:fontScheme` はモデルのものを入れる（`Theme::written_tree`）。モデルの書式のスキーム（`format_scheme`）を変えても、木のあるテーマでは書かれない（読んだテーマのそこを変えるホストはない）。`clrScheme` と `fontScheme` の中でモデルが読まない子（Excel は書かない）は落ちる。
- `Workbook::theme_colors` はモデルの色のスキーム（`ColorScheme::color_map`）から答える（テーマを書いて読み直さない）。
- メモの枠と埋め込みオブジェクトの図形（VML の `Shape`）はいつもモデルから書く（4）。読んだ木とハッシュ（`KeptVml`・`set_kept`・`kept_unchanged`・`kept_type`・`model_hash`）はない。モデルが読まない属性と子要素は `Unknown` に持つ（`Shape`・`Fill`・`Stroke`・`Shadow`・`Path`・`ImageData`・`TextBox`・`ClientData`）。消す前に測ったところ、前のモデルが読んだとおりに書けたのは 61 個のうち 24 個（違いは `style` の改行、読まない属性と子要素、空の `v:textbox`）。`Unknown` を足した後は 60 個のうち 55 個が同じで、5 個は `v:shadow`・`v:fill`・`v:stroke` の順だけが違う（書く順は `v:fill`・`v:stroke`・`v:shadow`・`v:path`・`v:textbox`・`v:imagedata`・`x:ClientData`）。埋め込みオブジェクトの図形は 8 個とも同じ。
- VML の `v:shape` は 1 回だけ木に読む（`reader/xlsx/vml_drawing.rs`）。`x:ClientData` を見て、メモの枠と埋め込みオブジェクトの図形はその木から `Shape::read_node` で作り、コントロールは木をそのまま `VmlControlShape::from_tree` に渡す。
- VML の図形の番号は `writer::xlsx::vml_drawing::shape_ids`（決めたときの名前は `shape_numbers`）の 1 か所で決める（書き手と、コントロールを足すときの空き番号・`o:idmap` のブロックが同じものを見る。前は `control_add.rs` が、メモの枠の読んだ番号を見ない別の計算を持っていた）。
- テーマの色の表は `ColorScheme` の 1 つ（5。`ColorScheme::NAMES`＝テーマの番号の順の名前、`OFFICE`＝Office の既定のテーマの色、`office_color(name)`）。`drawingml::color::office_color`、`Workbook::theme_colors` の名前の並び、既定のテーマ（`Theme::default_value` は `ColorScheme::office()` を入れる）がこれを見る。`office_color` は `hlink`・`folHlink` にも答えるようになった（前は `None`。テーマに無い `a:schemeClr val="hlink"` が Office の色になる）。
- 色合いの計算は 2 つのままにした（5）。調べたところ式の違う別物で、同じ計算の重複はなかった: セルの色の `tint`（`helper::color::calc_tint`。Excel の 240 段階の HLS で、明るさを整数に切り捨てる。`Color::argb_with_theme` が使う）と、DrawingML の色の変換（`drawingml::color::modified`。`lumMod`・`lumOff` は実数の HSL、`shade`・`tint` は RGB の各成分）。`gridcraft-model` には、テーマの色の表も色合いの計算も残っていない（`773cab5` でエンジンが使わないものを切ったときになくなった。`Color::Theme` は番号と色合いを持つだけ）ので、`gridcraft-core` に移すものはなかった。
- `controls_of` は書いた VML を読み直さない（5）。コントロールの図形は `VmlControlShape` の木を、ActiveX の部品は `ActiveXPart` の木（`ActiveXPart::tree`）を、`xml_tree::Node::of_tree` で読み手の木にして読む（境界での変換で、XML の文字列にはしない。`parse_lenient` が読むものと同じになるよう、`br` の中身は後ろに出す）。M8 で読み手の木を `tree::Tree` にしてからは、その木を `tree::Element` で直に読む（変換もない）。埋め込みオブジェクトの図形（VML の `Shape`）は構造体で木を持たないので、その図形 1 つを書いたものを読む（`writer::xlsx::vml_drawing::ole_shapes_xml`。番号は書き手と同じ `ole_shapes`）。テストのブックのコントロール 16 個（埋め込みオブジェクト 5 個を含む）で、前の実装と `Control` が同じことを確かめた。
- MS-OFORMS のストリームの解析は `structs/activex_stream.rs` の 1 本（5）。`Stream::read` は書き直すためのもの（レコードを最後まで読めたときだけ）、`Stream::control`・`Stream::font` は表示のためのもの（クラスの知らないプロパティが続くレコードは、知っているところまで読む）で、どちらも同じ `Stream::record` を通る。`drawingml::controls::read_activex_stream` は `Stream::control` から `ActiveX` を埋める（公開の形は同じ）。前の 2 つの違いはこの「最後まで読めたか」の扱いだけで、表示の側の結果は変わらない（テストのブックのストリームを 1 バイトずつ切ったもの・1 ビットずつ変えたものと、作ったストリーム 24 万個で、前の実装と同じ `ActiveX` になることを確かめた）。`Stream::read` は、レコードの長さがデータより長いときに `None` を返す（前は範囲外の添字で止まることがあった）。`ActiveX::msforms_type` の表は `forms_type` を見る。
- 描く側への窓口は、木と「木の中のリレーションの ID が指すもの」の組（6。`Worksheet::drawing_parts`・`vml_parts` の `drawingml::model::TreeParts`。README 2.8）。ID は書き手と同じ手順（`AnchorParts::add_relationships`・`PartRelationships`）で振り、部品は書かずに持つ（`PartSink` の実装が `WriterManager` と `HeldParts` の 2 つ。手順は 1 つ）。前の `drawing_tree` は、捨てる `PartRelationships` で番号を振っていたので、モデルが書く絵の ID と読んだまま持つ部品の ID が重なり得た。
- `controls_of` は、代わりの絵（`Control::image`。ファイルの名前で、中身は `Worksheet::picture`）と、埋め込みオブジェクトの名前（`progId`）・位置・絵も入れる（6）。埋め込みオブジェクトの図形の番号は `embedded_shape_ids`。
- 埋め込みオブジェクトの図形の番号は、読んだ番号が空いていればそれで書く（6。`writer::xlsx::vml_drawing::ole_shape_ids` の 1 か所: VML の図形、シートの `oleObject` の `shapeId`、`shape_ids`、`controls_of` が同じものを見る）。前は並びの順に 1025 から振っていて、コントロールの後に埋め込んだオブジェクト（1029 など）を 1025 に書き、コントロールの 1025 と重なった（RAS の表示をモデルに替えたときに、埋め込みオブジェクトがコントロールに混ざって見つかった）。
- RAS の表示はモデルから描く（6）。`view/drawing.rs` の `Parts` は、zip から読んだ部品の表ではなく、シート 1 枚の描画をモデルから読んだもの（`Parts::of(&Worksheet, テーマの色)`: `drawing_parts` の木とリレーションの先、`vml_tree`、`controls_of`）。描く処理は 1 つで、部品を引く口（`xml`・`bytes`・`rels`）も 1 つ。プログラムがオブジェクトを変えたシートはブックのモデルから、ほかのシートは「描画のファイル」をセル抜きで読んだモデル（`view::Drawings`）から描く。バイト列しかない入口（`view::controls_state`・`shapes_state`、`extras`、`patch/objects.rs` の `resolve`）も `Drawings` を読む。`Edited`・`Book::drawing_parts`・`drawing_bytes`・`Parts::read`・`sheet_shapes`・ファイルの部品からの `Controls::read` はない。
- RAS が、変えていないシートを自分のブックのモデルからではなく描画のファイルのモデルから描くのは、RAS on web がページでのオブジェクトの編集をファイルの部品に対して行い（`patch::live::edit_parts`、wasm の `Book.editObjects`・`takeDrawings`）、開いているブックのモデルにはそれを入れないため（ブックと描画のファイルは別のもの）。ブックのモデルだけから描くには、その編集をモデルに対して行うようにする必要がある（RAS の編集の経路の作り直し。ここではしていない）。
- `Sizes::of`・`DefaultFont` は残した（6）。呼ぶのはこのリポジトリのテスト（`chart_spec`・`chart_fidelity`・`integration_test`）と例（`charts_all_kinds`）で、`add_object`・`add_chart` に渡す `Sizes` を、ファイルのとおりの列幅を持つブックから作る唯一の入口。RAS の計算を移すことはしなかった: RAS は列幅を自分の形（`width_from_file` で直した値）でモデルに持ち、既定のフォントも自分で測るので、同じ計算にならない（移すなら列幅の持ち方をそろえるのが先）。
- 消したもの（6）: `writer::xlsx::write_drawing_parts`、`WriterManager::set_drawings_only`・`drawings_only` と書き手の分岐（`write_package` の `drawings_of`、シートの `sheetData` を書かない分岐）、`drawingml::controls::controls(pkg, part)`（と `activex(pkg, part)`・`read_vml`）、`Package::bytes`・`Package::sheet_element`、`writer::xlsx::drawing::xml`。`Package` トレイトは残した（`xml`・`rels`・`sheet_part`・`theme_colors`。`AutoColors::of_chart` と xljs の `ChartParts` が使う）。テストは、書いたファイルをテストの中で読んで比べる（`tests/drawing_parts.rs`）か、書いたブックを読み直して `controls_of` で比べる（`tests/form_controls.rs`、`drawingml/controls.rs` の単体テスト）。
- 埋め込みオブジェクトは写しを持たない（M0 からの持ち越し）。`OleObject::two_cell_anchor` は、モデルで作った埋め込みオブジェクトの写しを描画の最後に書くための欄で、読むときには入らず（読んだ写しは描画の並びの `mc:AlternateContent`）、入れるホストもなかった。`ole_id` の引数（`WorksheetDrawing`・`TwoCellAnchor`・`AnchorContent`・`Shape`・`NonVisualShapeProperties`・`NonVisualDrawingProperties` の `write_to`）は、その写しの `a14:compatExt` に書く図形の番号を渡すためのもので、M6 の後はどこも 0 を渡していた。番号は写しの `cNvPr` が持つ（`control_shape_id`）ので、欄も引数も、`WorksheetDrawing::write_to` の `ole_objects` の引数も消した。モデルで作るときは、写しを描画に足す（`NonVisualDrawingProperties::set_control_shape_id`、`AlternateContent::mirror_of`、`add_alternate_content`）。`Worksheet::listed_objects` は描画の並びだけを返す。
- `vml_style` は 1 つ（`control_edit.rs`。スタイルの文字列に箱の位置と大きさを入れる: あれば置き換え、なければ後ろに足す）。`control_add.rs` のもの（決まった先頭の後ろに足すだけ）は、位置も大きさもない文字列を渡した場合の同じ結果なので消した。
- VML の図形の番号と `cNvPr` の id の呼び方: 図形の番号は `shape_id`（ファイルの `shapeId`、公開の `SheetControl::shape_id`・`Control::shape_id`・`embedded_shape_ids`・`control_shape_id` と同じ言葉）、`cNvPr` の id は `id`。クレートの中の名前をこれにそろえた: `vml::Shape` の `read_number` → `shape_id_read`（`OleObject::shape_id_read` と同じ）・`number_of` → `shape_id_of`・`spid`（真偽値）→ `has_spid`、`VmlControlShape` の欄 `spid` → `shape_id`、`NewShape` の欄 `id` → `shape_id`、書き手の `ole_numbers` → `ole_shape_ids`・`shape_numbers` → `shape_ids`・`ShapeNumbers` → `ShapeIds`、`OleObject::write_to` の `ole_id` → `shape_id`。`spid` は、属性そのもの（`o:spid`・`a14:compatExt` の `spid`。値は `_x0000_s1025`）を指すときだけ使う（`spid_attribute`・`spid_number`）。
- 型では分けなかった（M8 で分けた。下の「M8 の進み具合」）。図形の番号も `cNvPr` の id も公開の関数が `u32` で受けて返す（`edit_control(id)`・`edit_object(Which::Id)`・`SheetControl::shape_id`・`Control::shape_id`（公開の欄）・`control_named`・`control_text`・`embedded_shape_ids`・`ListedObject::id`・`add_object`・`duplicate_object` の戻り値）。RAS はこれを 30 か所あまりで使うので、型を分けるのは公開の形の変更になる。クレートの中だけの型にすると、公開の境界のすべてで包んで外すだけになり、取り違えを防ぐ場所（ホストの呼び出し）には届かない。コントロールの写しは、`cNvPr` の id に図形の番号と同じ値を持つ（Excel がそう書く。`new_shape` が両方の空きを見て番号を決める）ので、値の上でも重なる。xljs を合わせるとき（M8）に公開の型として入れる。
- 「写し」（`mirror`）は、コントロールと埋め込みオブジェクトの、描画の中の代わりの図形だけを指す。英語の説明で写しを copy と書いていたところ（`NonVisualDrawingProperties` の 3 か所）を mirror に直した。オブジェクトの複製（`duplicate_object`・`CopyOf`）、シートの複製、作業用の複製は「複製」・copy と書く（README とこの文書の「写し」も見直した）。

**M6 でホストから見える動きが変わったところ**（xljs を合わせるときに見る）:
- `controls_of` の埋め込みオブジェクト（`kind` が "Pict"）の `name` は、描画の写しの名前（Excel が付ける「Object 1」など）。写しがないとき（Excel 2007 のファイル）だけ progId。前は progId だった。
- `OleObject::two_cell_anchor`・`two_cell_anchor_mut`・`set_two_cell_anchor`（と `get_*` の別名）はない。増えたもの: `NonVisualDrawingProperties::set_control_shape_id`、`AlternateContent::mirror_of`（公開にした）。
- `structs::Image` はない。`Worksheet::image_collection()`・`image(…)`・`images(…)` は `DrawingAnchor`（`Vec<&DrawingAnchor>`・`Option<&DrawingAnchor>`）を返す。`add_image` は `DrawingAnchor::new_image(path, marker)`・`new_image_with_dimensions(…)` の値を受ける。`image.two_cell_anchor()`・`one_cell_anchor()` の代わりに `DrawingAnchor::Two(…)`・`One(…)` で分ける。`Worksheet::get_image*` の別名はない。
- `WorksheetDrawing` の `*_collection()` は見方（`Vec<&T>`）で、`one_cell_anchor_collection()`・`two_cell_anchor_collection()` は絵のアンカーも含む。`*_collection_mut()` は `Vec<&mut T>`（足すのは `add_anchor`・`add_two_cell_anchor_collection` など）。`get_*` の別名、`forget_kept_shapes` はない。
- `drawingml::controls::sheet_controls(ws)` は `controls_of(ws)`（`Worksheet::sheet_controls()` と名前が同じだった）。
- `KeptAnchor` はない（`xml()`・`tree()` も。アンカーの XML は `Worksheet::drawing_tree`）。
- `Worksheet::drawing_tree` の木のリレーションの ID は、書くときの ID（前は、モデルが書く絵に 1 から振り、読んだまま持つものは読んだ ID のままだった）。指す先は `Worksheet::drawing_parts`。
- `Control::image` は部品の名前（`xl/media/image1.emf`）ではなく絵のファイルの名前（`image1.emf`）。`controls_of` が埋め込みオブジェクトにも名前・位置・絵を入れる。
- 埋め込みオブジェクトの図形の番号（VML の `_x0000_sNNNN`、`oleObject` の `shapeId`）は、読んだ番号のまま書く（前は 1025 から振り直した）。
- `Worksheet::vml_tree`・`vml_parts` は書くときの VML: コメントのないメモの図形（ファイルの VML に `ObjectType="Note"` の図形だけが残っているもの）は出ない。番号のないメモの図形（LibreOffice の書いたもの）には、書くときの番号（1025 から）が付く。
- 消した公開の名前: `writer::xlsx::write_drawing_parts`、`drawingml::controls::controls`、`Package::bytes`、`Package::sheet_element`。xljs（`src/`）はどれも使っていない（`Package` は `xml` だけを実装し、`rels`・`sheet_part`・`theme_colors` を使う: そのまま）。
- `EffectList` の反射は `reflection()`（`Reflection`）で、`unknown()` の木にはない。`Glow` の `a:prstClr`・`a:srgbClr` も `preset_color()`・`rgb_color_model_hex()` で、`unknown()` にはない。`edit_object` の光彩（`ObjectEdit::glow`）は、ぼかし・角度・距離を与えても書かない。

**M7 で決めたこと**（4 と命名の整理）:
- **トレイトは 3 段**: `BookInfo`（セルでないもの: シート・名前・テーブル・書式・設定。前の `Outline`）← `BookRead`（セルとスピルの読み取り）← `BookWrite`（計算結果の書き込み: `set_value`・`set_formula`・`set_spill`・`remove_spill`・`clear_spills`）。前の `Cells` を読む側と書く側に分けた。`Calc::rebuild` と `Calc::evaluate*` は `BookRead`、`recalc_all`・`cells_changed`・`apply_legacy` は `BookWrite` を受ける。読むだけのホストは書き込みを実装しない。
- **保存しない評価は `Calc` のメソッド**: `Calc::evaluate(&self, book, sheet, at, formula)`・`evaluate_expr(&self, book, sheet, at, &Expr) -> Value`・`evaluate_inner_expr`・`evaluate_bounded`（文字列）・`evaluate_expr_bounded`（解析済み。参照を返す数式は `Bounded::Areas`。`work` に `u64::MAX` を渡すと再計算の 1 セルと同じ上限）。`Calc` は変えない（`&self`）。時刻は `Calc::fixed_now`、ユーザー関数は `Calc::user_functions`、全角のバイト数は `Calc::dbcs`、乱数は `Calc` の乱数の今の状態から引く（評価では進めないので、再計算か `Calc::seed` までは同じ数が出る。前は固定の種で、いつも同じ数だった）。
- **`dbcs` は `Calc` の欄**（`pub dbcs: bool`。既定は `false`）。プロセス全体のスイッチ（`gridcraft_functions::set_dbcs`）はない。関数には `Ctx::dbcs()`、評価器には `Pass::dbcs()` で渡る。
- **`eval::Host` は `eval::Pass`**（評価器が周りに求めるもの: ブック・セルの値・時刻・乱数・ユーザー関数）。「ホスト」はエンジンを使うアプリ（xljs・RAS）だけを指す。ブックを指す名前は `book`（`Pass::book()`、引数・変数の `book`）。エンジン自身の実装は `recalc::pass::BookPass`（前の `PassHost`）。
- **2 つの意味があった名前**: 「ブロック」は範囲の値を計算の間持つもの（`gridcraft_functions::Block`）だけにし、スピルの索引の 16 × 16 の升目は「タイル」（`spill_index.rs` の `TILE`・`tiles`）。「カバー」は列の帯の持ち方（`recalc/blocks.rs` の `Cover`）だけにし、セルを覆うスピルの答えは `Covering`。`functions/src/block.rs` の `Table` は `ArgRows`（テーブルはシートのテーブル `gridcraft_model::Table` だけ）。
- `gridcraft/calc/src/tests.rs` など元の GridCraft のテストも変数の `wb` を `book` にした（GridCraft にはもう追従しない。`gridcraft/README.md`）。`gridcraft_core` の `to_number_in`・`days_in_month_in`・`parse_number_text_in`（「この日付方式で」の意味）と、`merged_in`・`spill_errors_in`・`stored_spill_in`（「この範囲の中の」の意味）はそのまま。

**M7 で決めたこと**（1 と 5）:
- **アダプタは `calc/`（`spreadsheet-calc`）**。ワークスペースのメンバーで、umya-spreadsheet（`path = ".."`）と `gridcraft-core`・`-formula`・`-model`・`-calc`・`-xlsx-formulas` に依存する。公開するものと使い方は README の 2.11・1.3。
- **移したもの**（RAS の `book/grid.rs`・`book/beside.rs`・`book.rs` から）: トレイトの実装（`Grid`・`GridRef`）、セルの値とエラーの変換（`value_of`・`set_raw`・`error_of`・`error_to`・`kept_by_file`・`coord`・`at_of`）、ファイルが持てないエラー（`Errors`。前の `Extra`）、スピル（`Spills`。前の `Beside` の `spill`・`spill_ranges`）、解析済みの数式の持ち方（`Parsed`・`kept`・`parsed`・`parsed_arc`・`file_formula`・`share`）、セルでないものの読み取り（`Info`。前の `About` と `info!` マクロ: 名前・テーブル・結合セル・フィルター・行と列の非表示・書式・保護・列の幅・反復計算の設定）、`locked`。
- **RAS に残したもの**: `Book` の状態と、`Book` のメソッドとしてのセルの読み書き（`stored`・`store_cell`・`unstore`・`set_parsed`・`share_again` など。`gm::Cell` を作る `taken` を含む。6 で消す）、シートの id（`Beside::uid`。`Beside` は `Borrow<Spills>` を実装して `Grid` の `sheets` にそのまま渡る）、VBA に見せるフィルターの条件の変換（`file_criterion`・`filter_of`。色の条件が差分書式を引く）、名前の一覧（`defined()`・`set_defined`。`gm::DefinedName` の `Vec` を編集して書き戻す RAS の流儀）、数式を読み込むときの解析（`make`・`unsupported`。計算させない数式を決めるのはホスト）、保存のときのスピルの書き込み（`store`）、保存しない評価の設定（`SIDE`）。
- **`BookInfo` の答えは `NameInfo`・`TableInfo`**（`gridcraft-calc` の `book_info.rs`）。`name` は `NameInfo { formula: Cow<str>, scope }`、`table`・`table_at` は `TableInfo { sheet, index, range, header_row, totals_row, columns（数） }`（`Copy`。`data_range()`）、テーブルの列は `table_column(&TableInfo, name)` で尋ねる。`gridcraft_model::DefinedName`・`Table` を作って返す必要がなくなった。`TableInfo::index` はホストの数え方（エンジンは `table_column` に返すだけ）。
- **変換のキャッシュはなくなった**。`spreadsheet-calc` は名前・テーブル・結合セル・フィルターを、尋ねられるたびに umya-spreadsheet の型から答える（結合セルとテーブルの範囲は数値のまま読む。名前の定義だけ、使うたびに `from_file` でエンジンの書き方に直す: エンジンも使うたびに解析し直すので、それより軽い）。RAS の `Shape`（結合セル・フィルター・テーブルの写し）・`names_read`（名前の写し）と、それを捨てる `reshaped`・`reshaped_all`・`renamed`・`relayout`、写しとファイルを比べる `check_read` も消した。RAS 自身が使う一覧（`merges`・`filter`・`defined`）は、呼ばれたときにファイルから作る。
- **残るキャッシュ**: なし。`PHONETIC` のふりがなも、エンジンがセルごとに尋ね（`BookInfo::phonetic(sheet, セル)`）、アダプタがそのセルから答える（README の 2.11）。
- **テーブルの見出しの行**は `header_row_count() > 0` で答える（RAS の前の実装はいつも「ある」としていた。見出しのないテーブルの構造化参照が 1 行ずれていたのが直る）。同じ名前が大文字・小文字（ASCII 以外）だけ違う 2 つの名前は、前は 2 つ目を捨てていたが、今は別の名前として読む。
- **エンジンのテストの筋書きを共有する**: `gridcraft/calc/src/story.rs`（`Edit`・`story`。`book_tests.rs` から分けた）を feature `story` で公開し、`spreadsheet-calc` のテストがエンジンのブックと umya-spreadsheet のブックで走らせて比べる。完了の条件の「エンジンのテストがアダプタでも同じ結果になる」は、表示桁の精度（N1・N2。3 で）、ファイル名（E17）、ふりがな（E20）の 4 つのセルを除いて満たしている。
- **umya-spreadsheet は 1 つだけ組み立てられる**: `spreadsheet-calc` は umya-spreadsheet にパスで依存する。ホストが git で取ると、その umya-spreadsheet の出どころはこのリポジトリの同じブランチで、ホストの `[patch.crates-io]` の差し替え先と同じパッケージになる（README の 6.3）。
- **次の段（2・3・6）への備え**: `Spills` と `Errors` は 2 で `Worksheet` に移り、`Grid`・`GridRef` は `Workbook` への参照だけになる（型引数 `S` と `sheets`・`errors` の欄がなくなる）。`Parsed` は `CellFormula::parsed` に入れる形のまま。`Info::calc_settings` は 3 で `calc_mode` と `full_precision` を入れる。

**M7 で決めたこと**（2・3・6）:
- **スピルは `Worksheet` が持つ**（`Worksheet::spills()`・`spills_mut()`、`umya_spreadsheet::Spills`。前の `spreadsheet_calc::Spills` を移し、欄は関数にした: `values()`・`areas()`・`value(at)`・`area(anchor)`・`anchor_of(at)`・`bounds()`・`walk`・`set`・`set_area`・`set_value`・`remove`・`clear_values`・`clear`）。位置と値は `gridcraft_core` の型（umya-spreadsheet は M3 から `gridcraft-core`・`-formula` に依存している。`gridcraft-calc` には依存しない）。
- **ファイルとの対応**: ファイルでは、スピル先は値を持つ普通のセル、先頭のセルの数式が `t="array"`・`ref`（範囲）・`cm`（動的配列の印）を持つ。**読み込みは変えない**（値はセルに入る。`spills` は空）。計算するホストが `spreadsheet_calc::load` を呼ぶと、計算する数式の分だけセルから `spills` に移る（計算させない数式が埋めたセルは定数のまま）。**書き出しが `spills` の値をセルとして書く**（`Worksheet::spilled_cells`）。読み込みで移さないのは、計算しない使い方（読んで `cell.value()` を見る）でスピル先のセルが空に見えないようにするため。読んで保存するだけなら `spills` は空で、書かれるものは前と同じ（往復テストは変わらず通る）。
- **ファイルが持てないエラーはセルが持つ**（`CellRawValue::CalcError(CellError)`）。シートの外の表（前の `Errors`）にしなかったのは、セルと一緒に動き・写され、値を書き換えれば自動で消えるから（「書き換えたら知らせる」約束 `Errors::note` と、行・列の編集で表を捨てる処理がなくなった）。保存の形（`#VALUE!`・`#N/A`・循環参照は 0）は `CellRawValue::saved()`。`to_string()`・`data_type()`・`value()` は保存の形を答えるので、書き出しとこの値を知らない読み手は前と同じものを見る。`gridcraft_core::CellError` に `PartialOrd`・`Ord` を付けた（`CellRawValue` が `PartialOrd`）。
- **行・列の編集**（`edit_lines`）: スピルはセルと一緒に動く。ひとかたまりで動かない配列は範囲と値を忘れる（次の計算が並べ直す）。
- **`Grid`・`GridRef` はブックへの参照だけ**（`Grid(&mut Workbook)`・`GridRef(&Workbook)`。型引数 `S`、`sheets`・`errors` の欄、`Errors`、`error_to`・`kept_by_file` はない）。
- **読み込みのときの解析をアダプタに移した**（`load`・`read_formula`・`Kind`・`unsupported`・`Supports`・`take`。RAS の `make`・`unsupported`・`settle` と `from_file` の中の処理）。ホストが決めるのは `Supports` の 2 つ（関数を計算させるか、名前の定義が他のブックを指すか）と、木を共有する表（`gridcraft_model::Shapes`。ブックの状態ではなくホストのキャッシュ）。**保存の前の数式の整形も移した**（`save_formulas`。RAS の `store` の数式の部分）。
- **計算の設定はブックから**: `calc_settings` が `calc_mode`（→ `CalcMode`）と `!full_precision()`（→ `precision_as_displayed`）を入れる。エンジンの筋書きの N1・N2 がアダプタでも同じになった（除くのは E17・E20 だけ）。
- **手動計算**: エンジンに `Calc::calculate_changed` を足した（`cells_changed` と同じことを、計算方法に関わらず依存するものまで行う。「再計算実行」用）。`cells_changed` は手動なら渡された数式そのものだけを評価する（前からの動き）。エンジンは「待っているセル」を覚えない（一覧はホストが持つ）。
- **RAS**: `Book::manual`（フラグ）をなくし、`Application.Calculation` はブックの `calc_mode` を読み書きする。手動のときに入力した数式は `Calc::cells_changed`（エンジンの手動計算）が評価し、RAS 自身の評価はなくなった。`Application.Calculate` は `calculate_changed`、シートなどが変わっていれば `recalc_all`。ユーザー関数の結果が届いたときと読み込みのときの計算は、前と同じく計算方法に関わらず行う（`calculate_changed`）。**見える違い**: (1) 手動のときに入力した動的配列の数式は、その場でスピルする（前は先頭の値だけ。Excel はスピルする）。(2) `Application.Calculation` を変えると、保存するブックの `calcMode` も変わる（前はファイルの値のまま。Excel もアプリの計算方法を保存する）。(3) 「表示桁で計算する」で保存されたブックは、その精度で計算される（前は無視）。
- **RAS から消えたもの**: `Beside.spills`、`Book::extra`（`Errors`）・`spills_stored`・`manual`、`store` のスピルの書き込みと `unspill`、`make`・`Kind`・`unsupported`・`settle`、`grid.rs` の `taken`・`gm::Cell`。**RAS に残したもの**: `grid.rs` は `Book` のメソッドとしてのセルの読み書き（入力・消去・移動。木の共有 `Book::shapes` と、新しいセルが行・列の書式を継ぐこと）と、ブックの外に取り出したセルの中身 `Held { value, formula }`（並べ替え・切り取り・元に戻すが動かす単位。`gm::Cell` ではない RAS の型）、保存しない評価用の `Calc`（`SIDE`。`dbcs` だけを持ち、ユーザー関数を呼ばない: 条件付き書式などの評価で `@udf` を `#NAME?` のままにするため、計算用の `Calc` と分けたまま）。`beside.rs` はシートの id（`Beside::uid`）、VBA に見せるフィルターの条件、名前の一覧（`defined`・`set_defined`）、非表示の行・列の一覧。
- **決めなかった・残したもの**: `CELL("filename")`（E17）はアダプタが答えないまま（README の 2.11）。スピルの値を `rich value` のエラー（`_error`。Excel が `#SPILL!` などを `vm` で持つ形）として書くことはしていない（Excel で開くと再計算されるまで `#VALUE!`）。

**M7 でホストから見える名前と動きが変わったところ**（xljs を合わせるときに見る。一覧は `gridcraft/README.md` の「Names」にも）:

| 前 | 今 |
|---|---|
| `gridcraft_calc::Outline`（`gridcraft_calc::outline`） | `BookInfo`（`gridcraft_calc::book_info`。`book_info::name_reference`） |
| `gridcraft_calc::Cells`（`gridcraft_calc::cells`） | `BookRead`（読み取り）と `BookWrite`（書き込みの 5 つ）。`gridcraft_calc::book` |
| `Calc::rebuild_in`・`recalc_all_in`・`cells_changed_in` | `Calc::rebuild`・`recalc_all`・`cells_changed` |
| `recalc::evaluate_in`・`evaluate_expr_in`・`evaluate_inner_expr`・`evaluate_bounded_in`（関数） | `Calc::evaluate`・`evaluate_expr`・`evaluate_inner_expr`・`evaluate_bounded`・`evaluate_expr_bounded`（`&Calc` のメソッド） |
| `gridcraft_xlsx_formulas::apply_legacy_in` | `apply_legacy` |
| `gridcraft_functions::set_dbcs(on)` | `calc.dbcs = on` |
| `gridcraft_calc::eval::Host`・`Evaluator::host` | `eval::Pass`・`Evaluator::pass`（`Pass::dbcs()` が増えた。既定は `false`） |

| `BookInfo::name` → `Option<Cow<DefinedName>>` | `Option<NameInfo>`（`formula: Cow<str>`・`scope`） |
| `BookInfo::table` → `Option<(usize, Cow<Table>)>`、`table_at` → `Option<Cow<Table>>` | `Option<TableInfo>`（`sheet`・`index`・`range`・`header_row`・`totals_row`・`columns`） |
| 答えの `Table::column_index(name)` | `BookInfo::table_column(&TableInfo, name)`（必須のメソッド） |
| `BookInfo::phonetic(text)` → `Option<Cow<PhoneticString>>`（文字列から引く） | `BookInfo::phonetic(sheet, セル)` → `Option<PhoneticInfo>`（`spans`・`kind`。セルで尋ねる）。モデルは `Workbook::phonetics`（文字列ごと）をやめて `Sheet::phonetics`（セルごと）。`spreadsheet-calc` はセルの `rPh`・`phoneticPr`（なければシートの `phoneticPr`）から答える |
| ホストの自前のアダプタ（RAS の `book/grid.rs` の `Grid`・`GridRef`・`Extra`・`Parsed`、`beside.rs` の `About`・`Shape`） | `spreadsheet_calc::Grid`・`GridRef`・`Parsed`・`Info`（`Shape`・`Extra` に当たるものはない） |
| ホストが持つシートごとのスピル（xljs の `SheetState`、RAS の `Beside.spills`） | `Worksheet::spills()`（`umya_spreadsheet::Spills`）。`Grid(&mut book)`・`GridRef(&book)` に渡すのはブックだけ |
| ホストが持つ「ファイルが持てないエラー」の表 | セルの `CellRawValue::CalcError(CellError)`（`CellRawValue` を `match` しているところは腕が 1 つ増える。保存の形は `saved()`） |
| 保存の前にスピルした値をセルへ書き、後で戻す（xljs の `store()`・`pending`） | 要らない（書き出しが `spills` をセルとして書く）。数式の整形は `spreadsheet_calc::save_formulas` |
| 読み込みのときの数式の解析と、計算させない数式の判定（ホストごと） | `spreadsheet_calc::load`（`Supports` で関数と外部の名前だけを決める） |
| `CalcSettings` は反復計算だけ（手動計算・表示桁の精度はホストのフラグ） | `calcPr` の `calc_mode`・`full_precision` がそのまま効く。手動で待たせた分は `Calc::calculate_changed` |

- xljs が `spreadsheet-calc` に替えるとき: `Cargo.toml` に `spreadsheet-calc = { git = "https://github.com/cool0707/spreadsheet-core", branch = "main" }` を足し、`tools/core-branch.sh` の差し替えに `spreadsheet-calc = { path = "$dir/calc" }` を足す。`xlsx_calc.rs` の `Look`・`LookSheet`・`look_sheet`・`outline!`・`Outlined`・`style_at`・`error_of`・`error_to`・`kept_by_file`・`at_of`・`coord`・`SheetState::clear_spill` は `spreadsheet-calc` のもので足りる。違うところ: xljs は「フィルターの範囲の中に非表示の行があれば、条件がある」と見ていた（`spreadsheet-calc` は列の条件 `FilterColumn::is_filtered` を見る）。名前はシートが持つもの（`Worksheet::defined_names`）も読んでいた（今のモデルはブックの 1 つのリスト）。ふりがなは `spreadsheet-calc` がセルから答えるので、文字列 → ふりがなの表（`Look::phonetics` とそれを作る `Look::phonetics()`、`BookInfo::phonetic(text)` の実装、`xlsxSetPhonetic` のあとの `calc_reset()`）は要らなくなる。`xlsxSetPhonetic` は書いたセルを変わったセルとして記録すれば足りる（`Book::cell_mut` を通っていれば記録済み）。自前の `BookInfo` を残す間は `phonetic(sheet, セル)` を `spreadsheet_calc::Info` に回す。同じ文字列で読みの違うセルが、前は先に見つかった読みになっていたのが、それぞれの読みになる。`pending`・`filled`（保存された値を `book.calculate()` まで見せる仕組み）は 2 の後で決める。
- xljs で要らなくなるもの: `GridRef` の書き込みの空実装 5 つ（`BookRead` だけを実装する）、`Reader`（自前の `Host`。`Engine::eval`・`eval_value` は `calc.evaluate_expr_bounded(&view, si, at, e, u64::MAX)`・`calc.evaluate_inner_expr(…)` に替わる）、`engine()` の `set_dbcs` の呼び出し（`calc.dbcs` に入れる）。`PictureHost`（セルの値を差し替える評価）は `eval::Pass` の実装として残る。
- 保存しない評価の動き: `NOW()`・`TODAY()` は `Calc::fixed_now`（入っていれば）、ユーザー関数は `Calc::user_functions` を呼ぶ（前は `#NAME?`）、`LENB` などは `Calc::dbcs` に従う。

**命名の整理の状態**（下の表。2026-12-12 に見直した）:
- 直したもの: `chart_parts` → `parts`、`KeptRelationships` → `KeptContent`（`kept_content`・`package_kept`）、`rewrite_parts`・`rewrite_elements` → `rewrite_xml`・`rewrite_kept_elements`、`*_crate`（`set_result*`・`type_code`・`merged_ranges`・`set_*_opt`・`*_as_read`・`add_sheet_as_read`）、VML の `adjustment_*`（削除）、`Place`（なくなった）、`KeptShape`・`KeptAnchor`（なくなり、部品の持ち主は `AnchorParts`）、`KeptVmlShape` → `VmlControlShape`、`sheet_controls(ws)` → `controls_of(ws)`、VML の図形の番号の呼び方（クレートの中は `shape_id` に。`read_number`・`ole_id`・`ole_numbers`・`shape_numbers` はない）、`mirror`・copy・写し（写しは `mirror`。複製は copy）、2 つの `vml_style`（1 つに）。
- 残っているもの: `other_attributes`（8 ファイル。`Unknown` に替えるのは型の変更）、`Worksheet::value()`・`cell_value()`・`raw_value()` と `cells()`・`cell_collection()`（ホストから見える名前。xljs を合わせるときに）、`shift_ranges`・`shift_cells_within`・`shift_within`・`shift_elements`・`shift_ignored_errors` と `Coordinate::offset_col_num`・`offset_row_num`（`edit_lines` から呼ぶ補助）、`xml_tree::Node` と `tree::Node`（M8 で `xml_tree` を消した）。VML の図形の番号（`shape_id`）と `cNvPr` の id は M8 で型（`ShapeId`・`ObjectId`）に分けた。`PartStore.overrides` は [Content_Types] の Override そのものなので残す。

M4 の計測（リリースビルド、`cargo run --release --example write_cells`。6 万行 × 10 列 = 60 万セル、文字列 1,000 種・数値・数式・2 列に書式）: 書く時間 728〜749 ms → 623〜672 ms。読む時間は 532〜600 ms で変わらない。

M2 の計測（リリースビルド、M0 の時点 `a794fcd` と比べる）:

| ファイル | 読む時間 | 読んだ後のメモリ | 書く時間 | 書くときのメモリ |
|---|---|---|---|---|
| `aaa_large_string.xlsx` | 613–623 ms → 612–621 ms | 199 MB → 199 MB | 1,085 ms → 1,110 ms | 207 MB → 223 MB |
| `issue_188_2.xlsx` | 122 ms → 83 ms | 32 MB → 28 MB | | |

書くときの +16 MB は、共有文字列の表を書くたびに作り直すことの代価（セルごとに項目を作っている）。M4 で書き手の表が `Arc<str>` を共有するようにした（メモリは測り直していない）。

出力の変わったところ（往復は安定）: `xl/sharedStrings.xml` の並びとセルの `<v>` の番号。運んだ部品の `.rels` の Target は読んだときの形（相対）。セルの画像のメディアに Override が付く。`/_rels/.rels` への余分な Override は書かない。

### ホスト側で合わせるところ

umya-spreadsheet:

- `reader::xlsx::read_reader(reader)` は引数 1 つ（真偽値はない）。`lazy_read` は `read` に。
- なくなったもの: `read_sheet*`・`read_sheet_collection`・`sheet_collection_no_check`・`lazy_read_sheet_cells`・`read_sheet_by_name_stream`・`XlsxError::NotDeserialized`、`CellRawValue::Lazy`・`set_value_lazy`・`value_lazy`、`helper::html`、chrono の日付の関数（`excel_to_date_time_chrono`・`excel_to_date_time_object`）、旧い HLS の色の関数、`streaming_writer`、型付きのピボットの構造体、`structs::raw`、`Workbook::ribbon_xml_data`、`trait AnchorEdit`（`Model` のメソッドに）。
- `ARGB8` は `rgb` クレートの型ではなく自前の構造体。

gridcraft:

- `Cells`: `python_result`・`stored`・`has_formula` はない。`CellView.python` はない。
- `Outline`: `pivot_report`・`pivot_data` が増えた（既定の実装あり）。`name()` のシートに `usize::MAX` が来ることがある。
- `Host::outline()`・`note_volatile()`、`FnSpec::volatile` はない。
- `Calc::rebuild`・`recalc_all`・`cells_changed`、`recalc::evaluate`・`evaluate_expr`、`last_recalc_cells` はない（`_in` の付く方を使う）。`evaluate_bounded_in`・`Bounded` が増えた。
- `xlsx_formulas::apply_legacy`、`FormulaLocale`・`parse_input`・`print_input`、`gridcraft_core::region` はない。
- `gridcraft_model` の型は計算が読む欄だけになった（`Table`・`TableColumn`・`Sheet`・`Workbook`・`Style`。`CalcSettings` は `indirect_reference_syntax` が増え `r1c1` が消えた。serde の derive はない）。構造体リテラルで消えた欄を書いている所を直す（xljs `src/api/xlsx_calc.rs`、RAS `book/beside.rs`）。

## 段階の依存

```
M0 ─┬─ M1 ─── M3 ─┬─ M5 ── M6
    │             └─ M7 ──┐
    ├─ M2 ────────────────┼─ M8
    └─ M4                 │
                 M6 ──────┘
```

M2・M4 は M1・M3 と並行できる。M5 は M3 の後（範囲の型に `gridcraft-core` を使う）。M8 は最後。

---

## M0 安全網と、挙動を変えない削除

**目的**: 以降の段階を検証できるようにし、誰も通らないコードを先に除く。公開 API はホストが使っていないものだけを消す。

1. **往復テストを足す**: `tests/test_files` の全ファイルを 読む → 書く → 読む → 書く とし、2 回の出力で部品の一覧・各部品の XML・リレーション・Content Types が一致すること。Excel が保存したファイルを増やす（グラフ・SmartArt・コントロール・ピボット・外部リンク）。
2. `src/lib.rs` の `#![allow(dead_code, unused_macros)]` を外し、警告（130 件）をなくす。
3. 消すもの:
   - 型付きのピボット: 構造体 25 ファイル、`reader/xlsx/pivot_table.rs`・`pivot_cache.rs`、`writer/xlsx/pivot_table.rs`・`pivot_cache.rs`、`WriterManager` と `RawWorksheet` のピボットの欄、`Workbook.pivot_caches` と `reader/xlsx/workbook.rs` の `pivotCache` の分岐（約 4,500 行。ピボットは `KeptPart` で運んでいる）。
   - モジュールの木に入っていないファイル: `structs/tab_color.rs`、`structs/diagonal_border.rs`、`structs/drawing/pictures.rs`、`structs/drawing/spreadsheet/from_marker.rs`。
   - `helper/html.rs`、`helper/date.rs` の chrono 側と呼ばれない関数、`helper/color.rs` の旧い HLS、`helper/string_helper.rs`、`helper/time_zone.rs`、`version.rs`、`writer/streaming_writer.rs`、`reader/xlsx/rels.rs`。
   - `Workbook.ribbon_xml_data`、`CellRawValue::Lazy` と `set_value_lazy`、`handle_scientific_notation` の届かない分岐、`trait AnchorEdit`（実装は 1 つ）、`ControlMirror`（`Option<usize>` にする）、`OleObject::two_cell_anchor` と各 `write_to` の `ole_id` の引数。
   - 2 つずつある小さい関数を 1 つにする: `vml_anchor`・`vml_style`・`marker_xml`・`emu`・`EMU_PX`/`EMU_PT`・`CTRL_PROP_TYPE`・`ACTIVEX_BINARY`。
   - 依存: `thousands`・`chrono`・`rgb`・`num-traits`・`html5gum`。`extern crate` の行。
   - 本家 umya を指したままのもの: `USS.code-workspace`、`.github/FUNDING.yml`、`images/`。
4. `#[deprecated] get_*` の別名（約 2,200）: RAS の呼び出しを置き換えてから一括で消す（xljs の分は D7 により後で）。

**残すもの**: パスワード付きの書き出し（`helper/crypt/*`、`aes`・`cbc`・`hmac`）。パスワード付きのファイルの読み込みをいずれ実装するので、復号側の分岐（`algo.rs` の `encrypt: bool`）も残す。`byteorder` はその 1 か所のために残すか、`from_le_bytes` に替えて外す。

**完了の条件**: 警告 0。往復テストが全ファイルで通る。

## M1 GridCraft 本家の取り込みと、追従の終了

**目的**: 本家の修正を入れてから `gridcraft/` を自分のものにする（D2）。umya が依存する前に API を新しい方にそろえる。

1. 本家の HEAD までを取り込む（エンジンの部分で calc 86・functions 63・core 57・formula 12・numfmt 8 コミット）。
   - 中身: スピルの重なりの順と以前の範囲の扱い、LAMBDA の末尾呼び出しと名前の隔離、32,767 文字の上限、IRR・XIRR・XNPV・RATE、MINVERSE、INDIRECT、TRIMRANGE、GETPIVOTDATA、数式の参照の一括の書き換え（#4136）、出力の方言（#4135）。
   - 難所は `calc/src/recalc.rs`・`recalc/pass_host.rs`・`eval.rs`（こちらの変更が大きい）。本家のスピルの変更は `Cells` トレイト越しに書き直す。
   - `xljs:` の印の付いた変更（和暦・漢数字・バイト単位の関数・`Cells`/`Outline`・数式の木の共有・範囲のキャッシュ）が残っていることをテストで確かめる。
2. 追従をやめる。`gridcraft/README.md` を「取り込んだ最後のコミット」と「以後は自分のコード」に書き直す。`xljs:` の印は足さなくてよい。
3. 削る:
   - `gridcraft-model`: `macros.rs`・`python.rs`（使う定数を除く）・`preserved.rs`・`password.rs`・`b64.rs`・`cellmap.rs`・`math.rs`、`features.rs` のうち計算が読まないもの、`features/pivot.rs`、`style.rs` のフォント・塗り・罫線・テーマ、`store.rs` と `sheet.rs` の元に戻す系・`LineIndex`（約 4,000 行）。依存の `serde_json`・`sha2`。
   - `gridcraft-core/src/region.rs`、`gridcraft-formula/src/input.rs`（と lexer・parser の `locale` の引数）、`xlsx-formulas/src/fmla.rs` の Google スプレッドシート向けの部分。
   - Python セルの経路（`CellView.python`・`python_result`・`recalc.rs` と `pass_host.rs` の分岐）。
   - `FnSpec::volatile` と `Host::note_volatile`（揮発性は `eval/special.rs` の一覧だけにする）、`Host::outline()`（`book()` に 1 本化）、`Cells::stored`・`has_formula`、`recalc.rs` の空の `if full {}` と `GRIDCRAFT_PROFILE` の出力。
   - `DisplayedPrecision.formats`（`parse_cached` と同じキーのキャッシュ）。
4. **残すもの**: `gridcraft_model::Workbook` とその `Cells`/`Outline` の実装は、エンジンのテスト（約 4,700 行）の土台として残す。`_in` の付かない入口は消し、`_in` の付く方から接尾辞を取る（M7 で）。

**残すもの（M7 でブックの設定につなぐ）**: エンジンの手動計算（`CalcMode::Manual`）と表示桁の精度（`precision.rs`）。今はどちらのホストのアダプタも `CalcSettings` に反復計算の設定しか入れないので、エンジンのこの 2 つには届いていない。
- 手動計算: RAS は自前のフラグ（`Book::manual`）で、再計算を呼ぶかどうかを決め、手動のときに入力した数式だけを自分で評価している（`book.rs:2097`）。エンジンの `Manual` の分岐と同じ仕事の二重。
- 表示桁の精度: RAS は `PrecisionAsDisplayed` の名前を知っているだけで、実装はない。umya は `fullPrecision` を読んでいる（`CalculationProperties::full_precision`）。

`Calc::circular`（循環参照の一覧）も残す: RAS が後で循環参照の警告に使う。`last_recalc_cells` は消す。

**完了の条件**: `cargo test --workspace` が通る。RAS の計算のテストが通る。

## M2 読み込みと書き出しの一本化

**目的**: zip を読むのは 1 か所、各部品は 1 回、「読んだまま運ぶ」形は 1 つ。

1. **遅延読み込みを廃止する（D4）**: `lazy_read`・`read_sheet*`・`lazy_read_sheet_cells`・`read_sheet_by_name_stream`、`Worksheet.raw_data_of_worksheet` と `is_deserialized`、`Workbook` の `read_sheet_collection()` の確認、`sheet_collection_no_check`、生シートの書き出し（`writer/xlsx.rs` の `has_raw_sheets`）、`RawFile` の `source_file` と `add_raw_copy`、`Arc<RwLock<SharedStringTable>>`、`read_lite_from_reader`・`read_cells_stream*`。
2. **部品の入れ物を 1 つにする**: `PartStore` がリレーションをたどって各部品を 1 回だけ読む（フォルダ名での先読み `KEPT_FOLDERS` をやめる）。`RawWorksheet`・`RawFile`・`RawRelationships` はなくす（読み手は入れ物から部品を借りる）。読み終えたら生バイトを持ち続けない。
3. **「読んだまま運ぶ」は `KeptPart` だけ**: `RichData`、`Workbook.vba_signatures`、`PageSetup.object_data`、`OleObject.object_data` を移す。ピボットのキャッシュは部品のグラフの上で共有し、複製と `WriterManager.shared_parts` をなくす。
4. **`.rels`**: 読み手 1 つ、書き手は `PartRelationships` だけ（`vba_project_bin.rs` の文字列の連結もやめる）。
5. **Content Types**: 読むのは 1 回、書くときの解決は 1 通り（部品が自分の型を持つ）。`backup_context_types` と名前の先頭での推定の表をなくす。
6. `helper/prefixes.rs` を消す（描画の読み手を名前空間で読むようにする）。**残した**: 「状態」の「M2 の 6（`helper/prefixes.rs`）を残す理由」。
7. `write_zip_to_writer` と `write_drawing_parts` の書く順を 1 つの関数にする（`write_drawing_parts` 自体は M6 で消す）。

**完了の条件**: 往復テストが通る。読み込みの時間とメモリを M0 の時点と比べ、悪くなっていない。

## M3 数式・参照・編集の一本化

**目的**: 数式を扱うコードは `gridcraft-formula` だけ（D1）。行・列の編集の経路は 1 本。

1. `Cargo.toml` に `gridcraft-core`・`gridcraft-formula`・`gridcraft-numfmt` を足す。
2. **数式の書き換え**: 行・列の編集、シート名の変更、シートの削除（`#REF!`）、シートの複製、共有数式の展開を `gridcraft_formula::adjust` で行う。ホストがコールバック（`FormulaFn`）を渡す形をやめ、umya が自分で書き換える（`CellFormula::parsed` を持つ数式も、その木を書き換えて文字列と一緒に保つ）。
   - 消す: `helper/formula.rs`、`SheetRename` の走査、`ref_error`、`kept_parts::adjust_formula`・`adjust_range`・`CellRef`、`is_address` の正規表現（`fancy-regex` もここで外れる）。
3. **行・列の編集は `Workbook::edit_lines` だけ**: `insert_new_row*`・`insert_new_column*`・`remove_row*`・`remove_column*`、`AdjustmentCoordinate`・`WithSheet`・`With2Sheet` のトレイトと実装、`Worksheet::shift_kept_elements` を消す。編集の表現は `LineEdit` だけ（4 つ組の引数と `kept_parts::Shift` をなくす）。テストを `edit_lines` に移す。
4. **シート名の変更**を `rewrite_formulas` と同じ巡回に載せる（13 の型にある `rename_sheet` の系列を消す）。
5. **A1 参照**: セルと範囲の型は `gridcraft_core` の `CellRef`・`RangeRef` に寄せ、`helper/coordinate.rs`・`helper/range.rs`・`rewrite::parse_point` などの解析と、シート名の引用の 3 通りの規則を 1 つにする。`Coordinate`・`Range` は公開の型として残すか、この段階の最初に決める。
6. **数式の持ち方**:
   - 名前・条件付き書式・入力規則の数式は文字列だけ（`Address` との二本立てをやめる）。
   - 名前の定義は `Workbook` の 1 つのリストにスコープ付きで持つ（`Worksheet.defined_names` をなくす）。
   - `CellFormula` の文字列は `text` だけ。共有数式は読むときに展開し、書くときにまとめ直す。`text_view` をなくす。
7. **表示形式**: `Cell::formatted_value` と列の幅の自動調整を `gridcraft-numfmt` に替え、`helper/number_format*` を消す（`jiff` も外れる）。日付のシリアル値は `gridcraft_core::date` に寄せ、`helper/date.rs` の残りを消す。
8. `SheetAreas`・`areas`・`restore_areas`: M3 で消した（上の「消したもの」）。RAS のロードマップ 77 で逆のコマンドが消えるもの（削除した行のセル・範囲・図形など）を持つ仕組みは、そのときに作り直す。

**完了の条件**: 行・列の編集、シート名の変更、シートの削除・複製のテストが、ホストのコールバックなしで通る。RAS の `book/edit.rs` と `book.rs` から、同じ書き換えの二度がけがなくなる。

## M4 セル・スタイル・共有文字列の書き出し

**目的**: 同じものの索引を 2 つ持たない。書くたびの作り直しをやめる。M1〜M3 と独立。

1. **行**: 書き出しは `Cells` の行の束を歩き、行の寸法は引くだけにする。`cell_mut`・`set_cell` がセルごとに行と列の寸法を作るのをやめる。`Columns` の線形の検索を直す。
2. **スタイル**: 重複の除去は `Hash` を導出して `HashMap` で引く。md5 の `hash_code`・`get_hash_code`・`hash_string` と `maked_style_list` の線形の検索を消す（`md-5` が外れる）。使われない `Stylesheet` の設定の関数を消す。
3. **共有文字列**: 書き手のローカルな表にし、文字列そのもの（`Arc<str>`）をキーにする。ブックの表を書き出しで変えない。セルごとの `SharedStringItem` の作り直しをやめる。
4. **セル**: `Worksheet.active_cell` と `sheet_state` を消す（RAS は `state` を使う）。同じ結果を返す反復の API（`cells`・`cells_sorted`・`collection`・`collection_sorted`…）を 1 つにし、呼び出し元のないもの約 10 個を消す。`collection_mut` を `iter_mut` に替える。`set_fast`、`_crate` の付く双子を整理する。
5. `Cell.coordinate` を置き場所から求めるようにできるか調べる（できれば `Cells::reindex` の同期がなくなる。`$` の固定の欄はセルには要らない）。

**完了の条件**: 往復テストが通る。60 万セルの書き出しの時間が悪くなっていない（README 2.9 の測り方）。

## M5 グラフ（D5・D6）

**目的**: グラフの形を 1 つにする。作成と変更の API を RAS から移し、足りない種類を足してから、型付きのモデルを消す。

1. **移す**: RAS `ras-workbook/src/patch/chart.rs` の型（`Chart`・`ChartKind` 25 種・`ChartSeries`・`ChartTitle`）、XML を作る `xml()`、読み戻す `read()`、元データの範囲から系列を決める規則（`chart_doc()` の中身）。
   - 木は `tree::Tree`、キャッシュの値は `drawingml::chart` の型、範囲は `gridcraft_core::RangeRef` に替える。キャッシュの値はモデルのセルから埋める。
   - API（名前は仮）: `ChartSpec`、`ChartSpec::from_source(&Workbook, sheet, range, by_rows, kind)`、`Workbook::add_chart(sheet, &Sizes, &ChartSpec, place, name) -> id`、`Worksheet::chart(id) -> Option<ChartSpec>`、`Workbook::set_chart(sheet, id, &ChartSpec)`。言語（既定のタイトルと `c:lang`）は引数。
2. **足す（消す前に）**: 今の `new_chart` にあって移した API にないもの。
   - 種類: 3-D の縦棒・横棒・折れ線・円・面、バブル、補助円付き円（`ofPie`）。
   - 設定: 縦軸・横軸のタイトル、系列の名前を文字列で与える、データ点の名前。
   - 比べる相手: Excel が保存したファイルの XML（正）と、旧い `new_chart` の出力（要素の並びの確認用）。旧いテスト（`integration_test.rs` のグラフ、`chart_fidelity.rs`）を新しい API で書き直し、両方が通る状態を一度作る。
3. **RAS を替える**: `book/drawn.rs` のグラフの作成と変更を新しい API にし、`patch/chart.rs` の型と XML の生成を消す（`ChartEdit` からの変換だけ残る）。
4. **消す**: `structs/drawing/charts/`（147 ファイル）と `structs/chart.rs`（約 2 万行）、`reader/xlsx/chart.rs`・`writer/xlsx/chart.rs`、`chart_collection`、`is_support`、`kept_space` のハッシュ、`Slot::Chart`、README の `new_chart` の例。
   - 読んだグラフも作ったグラフも「枠の `TwoCellAnchor`（か `AlternateContent`）+ 部品の木」になる。

**完了の条件**: グラフのあるファイルの往復テストが通る。新しい API で作った各種類のグラフを Excel が修復なしで開く（手で確かめ、結果のファイルをテスト用に置く。**未実施**: 「状態」の M5 の行）。

## M6 描画とコントロール

**目的**: アンカーの持ち方を 1 つにし、型付きの構造体を XML に書いて直す往復をなくす。モデルを読む側はモデルを直に読む。

1. **アンカー**: 文書の順の `Vec<DrawingAnchor>` 1 本にする。画像・1 つのセル・2 つのセル・シート・`AlternateContent` の各コレクションと、`Place` での並べ替え（`to_write`・`slots`）、`Slot`・`ToWrite`・`Model` の選び分けをなくす。`Image` は「絵かグループを持つアンカー」の見方にする。
2. **「読んだまま」のハッシュ**: モデルが読まない中身（SmartArt など）の部品の持ち主としての役割だけを残し、名前を分ける。読むときの `written_alike`（書いて読み直して比べる）、保存のたびの 4 回のハッシュ、行・列の編集でのモデルと木の両方の更新（`adjust_both`・`move_both`）をなくす。`Theme` の `KeptTheme` も同じ方針で、型付きか木かのどちらか 1 つにする。
3. **型付きの編集**（済み）: `object_edit.rs` の効果（`effects`）と文字の書式（`format_text`・`format_tree_text`）を構造体の上で行う。`add_object` は XML の文字列と偽の `RawFile` を作らず、構造体を直に組み立てる。
4. **VML**: 1 つの `v:shape` を 2 通りに解析して片方を捨てるのをやめる。メモの枠の「型 + 木 + ハッシュ」を 1 つにする。図形の番号の割り当てを 1 か所にする（書き手と `control_add.rs` の両方にある）。
5. **モデルを読む側**:
   - `Workbook::theme_colors` は `ColorScheme::color_map` から返す。テーマの色の表と色合いの計算を 1 実装にする（`drawingml/color.rs`・`helper/color.rs`・`gridcraft-model` の 3 つある）。
   - `drawingml::controls::sheet_controls` は `VmlControlShape` と `ActiveXPart` の木を直に読む。MS-OFORMS の解析は `structs/activex_stream.rs` の 1 本にする。
   - 木の型は `tree::Tree` に寄せ、`xml_tree::Node` は検索の補助を移してから消す（ホストの再エクスポートも替える）。M8 で済み（`tree::Element`）。
   - `Worksheet::drawing_tree`・`vml_tree` は、描く側（RAS の表示、xljs の印刷）への窓口として残す。
6. **RAS を替えてから消す**（済み。`Sizes::of`・`DefaultFont` は残した）: 表示を `drawing_tree`・`vml_tree`・`sheet_controls`・`chart_xml` に寄せ、`view/drawing.rs` の `Parts::read`、`drawn.rs` の `write_drawing_parts` の経路をやめる。その後 `drawingml::controls::controls(pkg, part)`、`Package::bytes`・`sheet_element`、`writer::xlsx::write_drawing_parts` と `set_drawings_only` を消す。`Sizes::of`・`DefaultFont`（呼び出し元なし）は、RAS の `Sizes` の計算をこちらに移して生かすか、消す。

**完了の条件**: 往復テストと `tests/drawing_*.rs`・`control_*.rs` が通る。RAS の表示のテストが通る。

## M7 計算をモデルに載せる（D3）

**目的**: 読む → 編集する → 計算する → 書く が同じブックの上で完結する。

1. **アダプタのクレートを作る**（済み。上の「M7 で決めたこと」（1 と 5）。`calc/` の `spreadsheet-calc`。umya-spreadsheet と `gridcraft-calc` に依存する）: RAS の `book/grid.rs`・`book/beside.rs` を土台に、`BookInfo`・`BookRead`・`BookWrite`（前の `Outline`・`Cells`）の umya 向けの実装を置く。値とエラーの変換、名前・テーブル・フィルターの変換とそのキャッシュを含む。
2. **状態をブックに持つ**（済み。上の「M7 で決めたこと」（2・3・6））:
   - 解析済みの数式は `CellFormula::parsed`（M3 で編集に追従する）。
   - 計算結果はセルに直に書く（`existing_cell_mut`）。
   - スピルの範囲と値は `Worksheet` が持つ（保存では今と同じくセルの値として書く。保存の前に書き込み、後で戻す手順をなくす）。
   - ファイルが持てないエラー（`#SPILL!` など）もブックが持つ。
3. **計算の設定をブックから答える**（済み）: アダプタの `calc_settings` が、ブックの `calcPr` の計算方法（`calc_mode`）と表示桁の精度（`full_precision` の逆）も入れる。手動計算はエンジンの `CalcMode::Manual` に任せ、RAS の `Book::manual` と、手動のときに入力した数式を自分で評価する処理をなくす（`Application.Calculation` はブックの `calc_mode` を読み書きする）。
4. **エンジンの入口を直す**（済み。上の「M7 で決めたこと」）: `_in` の接尾辞を取る（M1 で `Workbook` 専用の入口を消した後）。`evaluate_expr` は読むだけのトレイトを受け、`Calc` の種・時刻・ユーザー関数を通す（ホストの書き込みの空実装 5 つと、xljs の自前の `Host` が要らなくなる）。`set_dbcs` は `Calc` の設定にする。
5. **`BookInfo`（前の `Outline`）の答えの型**（済み。`NameInfo`・`TableInfo`・`table_column`）: 名前・テーブルを `gridcraft_model` の型で返すために変換とキャッシュが要る。umya の型から直に答えられる形に変える（変換のキャッシュがなくなる）。
6. **RAS を移す**（済み。残したものは上の「M7 で決めたこと」（2・3・6））: 自前のアダプタ、`gm::Cell` を作る中間の表現（`grid.rs` の `taken()` など）を消す。
7. xljs は後で合わせる（D7）: `SheetState.formulas`・`pending`・`store()`・`calc_reset` が要らなくなる。`book.calculate()` まで保存された値を見せる仕様なら、その見せ方は xljs 側で決める。

**完了の条件**: RAS の計算・並べ替え・ユーザー関数のテストが通る。エンジンのテスト（`book_tests.rs`。前の `cells_tests.rs`）がアダプタでも同じ結果になる。

## M8 ホスト側の迂回をなくす

**目的**: ホストが zip や XML を自分で開く理由を、モデルの側でなくす。

1. **モデルに足す**（今、迂回の理由になっているもの）:
   - 外部リンクの型付きの API（RAS `book/ext_links.rs` が保存の後に書き足している）。
   - ヘッダー・フッターの絵（`legacyDrawingHF`。RAS `print.rs`）。
   - ファイルが定義する表示形式の一覧（RAS `book.rs` の `own_formats` が zip を開き直して探している）。
   - セルの中の画像（richData。xljs `xlsx_cellimage.rs`）。
   - 列の幅: RAS が読み込みの後と保存の前後で全列を書き換えている理由を調べ、モデルの側で吸収する。
2. **RAS から外す**:
   - 保存の後処理（`write_links`・`write_saved_ops`・`deferred`）と、読んだ後に zip を開き直す処理。
   - `ras-workbook/src/patch*`（約 3.3 万行）のバイト編集。`ras book edit` を `Book::edit_objects`・`edit_lines`・セルの編集に載せ替える。`patch/structure.rs`・`controls.rs`・`drawing.rs`・`headers.rs`・`styles.rs` の順に、対応するモデルの API があるものから外す。
   - `crates/ras-ovba` のバイトを保つ操作（`pack`/`unpack`、`.xlsb`）は対象外（README 2.2）。
3. **xljs（後で）**: `fresh_parts`（変更のたびにブック全体を書いて読み直す）を `drawing_tree`・`chart_xml`・`theme_colors` に替える。`vba/sheets.rs` は `Worksheet::code_name` に替える。`src/book/`（zip を自分で読む別の読み手、約 4 千行）は、残している理由を確かめてから決める。`api/numfmt.rs` は `gridcraft-numfmt` に替える。

**完了の条件**: RAS が `umya_spreadsheet::reader`・`writer` の前後でファイルのバイトを触らない（`ras-ovba` を除く）。

**M8 の進み具合（2026-12-13）**: ブランチ `claude/magical-gates-ob0i17`（3 つのリポジトリで同じ名前）。
- xljs を `main`（M0〜M7）に合わせた（D7・M7 の 7）。セルでないもの（名前・テーブル・結合セル・フィルター・ふりがな・シートの保護など）は `spreadsheet-calc` の `Info` が答える。xljs はセルの結果を保存するまで持つ（`book.calculate()` まで `cell.value` を変えない）ので、セルを読み書きする `BookRead`・`BookWrite` は自分で持つ。
- 1 で足したもの（README の 2.1）: `NumberingFormat::is_built_in`、`Worksheet::header_footer_pictures` / `set_header_footer_pictures`、`Workbook::external_links` / `set_external_links`、`Workbook::cell_pictures` / `rich_value_of`、`drawingml::model::SheetDrawing`（RAS の `view/drawing.rs` の `Parts` を移したもの。xljs の印刷と共用）。
- 列の幅（1 の 5 つ目）は調べた: RAS はモデルの列の幅を Excel の `ColumnWidth`（セルの余白を含まない文字数）で持ち、読み込みで全列をファイルの幅から変え、保存の前に戻して後でまた変える（`Book::widths_for_file` / `widths_back`。触っただけの列を落とし、既定の行の高さも足す）。モデルで吸収するには、既定のフォントの数字の幅（游ゴシック 11pt は 8 ピクセル、Calibri 11pt は 7）をモデルが知り、`ColumnWidth` で読み書きする API（`Column::column_width` / `set_column_width` のような）を持つ必要がある。フォントの寸法をこのクレートに持つかを決めてから行う（`drawingml::sizes` の `DefaultFont` が近い）。
- 列の幅の決定（2026-12-13）: フォントの数字の幅（と既定の行の高さ）はこのクレートが持つ。3 つのリポジトリで合っていないもの（調べた結果）:
  - 数字の幅（ピクセル）: core は `drawingml::sizes::DefaultFont` を呼び出し側から受け取るだけ（定数は `YU_GOTHIC_11` の 8 だけ）。RAS は `book/format.rs` の `DIGIT_WIDTH` = 8 をどのブックにも使う（Calibri・Arial のブックでも）。印刷の比（`book/pages.rs` の `column_ratio`）も画面の 8 を前提に、ページが測った数字の幅（`set_font_digits`）か表 `RATIOS` を使う。xljs は `xlsx_print.rs` で、フォント名が日本語らしければ 8、ほかは 7 に、大きさ/11 を掛けて丸める（Arial 10 は 6 になるが Excel は 7）。
  - 幅からピクセル: core `Sizes::of` は `(w × 幅 + 0.5)` の切り捨て、xljs は ECMA-376 の式 `((256w + ⌊128/幅⌋)/256 × 幅)` の切り捨て、RAS は `ColumnWidth` から `(文字数 × 幅 + 0.5)` の切り捨て ＋ 5（1 文字未満は余白ごと縮める）。256 分の 1 に丸めた幅では同じだが、任意の幅では 1 ピクセル違うことがある。
  - 既定の列の幅（`defaultColWidth` がないとき）: core は `8.43 + 5/幅`（`baseColWidth` を見ない）、xljs は ECMA-376 の `⌈(baseColWidth × 幅 + 5)/8⌉ × 8`、RAS は 72 ピクセル（8.38 文字）固定、gridcraft の `model` は 64 ピクセル（Calibri）固定で `points_to_chars` も Calibri の 7。
  - 単位: core の `Column::width` はファイルの幅（余白を含む）。RAS は読み込みで `ColumnWidth`（余白を含まない、Excel の「列の幅」の値）に変え、保存の前後で戻す。xljs の `columns().width` はファイルの幅のまま読み書きするが、d.ts は「半角の文字数」と書いている（Excel の「列の幅」より余白の分だけ大きい）。`autoFit` は文字の幅 × 1.1 ＋ 2 をファイルの幅として書く。
  - 幅のない列: xljs は 9.140625（Calibri の 64 ピクセル）として読み、書式を付けるとき（`column_mut`）にその幅を書く。游ゴシックのブックでは 73 ピクセルになり、既定の 72 より 1 広がる。RAS の `patch` も同じ 9.140625 を書く（上のモデルとの違い）。core の `calculation_auto_width` は空の列に 8.38 を書く。
  - `CELL("width")`: `spreadsheet-calc` の `Info::column_width` は、幅のある列ではファイルの幅（余白込み）、ない列では 8.43 を返す。Calibri の 12 文字の列（ファイルでは 12.7109375）は 13 になる（Excel は 12）。RAS はモデルが `ColumnWidth` なので合うが、xljs はずれる。
  - 既定の行の高さ: core は新しいシートに 13.5、書くときに値がなければ 14.25。RAS は 18.75 固定（`DEFAULT_ROW_HEIGHT`、ない時は保存で書く）。xljs はフォント名から（游 18.75/11、ＭＳ 13.5/11、Calibri 15/11、ほかは 15/11）大きさに掛ける。新しいブックのフォント（`ras-ovba` の `DefaultFont::for_language`: 游ゴシック 11・맑은 고딕 11・等线 11・新細明體 12・Calibri 11）は名前と大きさだけで、寸法を持たない。
- 列の幅・行の高さを入れた（2026-12-13、仮実装。README の 2.1）: `metrics::FontMetrics`（数字の幅・余白・行の高さと換算）。換算の式は RAS のもの（Excel で確かめた游ゴシック 11 の式）。フォントの表は游ゴシック 11（8・18.75）と Calibri 11（7・15）のほかは仮（ＭＳ 系 8・13.5、メイリオ 9・18.75、맑은 고딕 8・16.5、等线 8・14.25、新細明體 12pt 8・15、Arial 10pt 7・12.75 など。表にないフォントは名前が ASCII なら Calibri、そうでなければ游ゴシックとして、大きさに比例させる）。余白は `2⌈幅/4⌉+1`（7・8 で 5）。既定の行の高さはシートの `customHeight` があればシートのもの、なければフォントのもの（Excel はファイルの `defaultRowHeight` ではなくフォントで行を描く、という xljs の調べ）。モデルの側: 新しい列は幅を持たない（これまでは 8.38 を持ち、游ゴシックでは 67 ピクセルと狭く書かれた）、何も持たない列は書かない、シートに既定の行の高さがなければフォントのものを書く（これまでは新しいシートに 13.5、なければ 14.25）。`spreadsheet-calc` の `CELL("width")` は「列の幅」の値で答える。RAS はモデルの幅をファイルの単位のまま使い（`widths_for_file` / `widths_back` と読み込みの変換を外した）、`Workbooks.Add` のブックを游ゴシック 11 にした（印刷の倍率も画面の数字の幅から）。xljs は印刷・既定の行の高さ・`columns().width`（「列の幅」の値になった）をこれに替えた。後で Excel で確かめること: 游ゴシック・Calibri 以外の数字の幅と行の高さ、大きさを変えたとき（9pt・12pt など）、数字の幅 9 以上の余白、ファイルの `defaultRowHeight` を Excel が使う場合。
- 2 で外したもの: `own_formats`（zip の `styles.xml` を読み直していた）、`read_header_pictures`・`page_extras`（zip）とヘッダー・フッターの絵の保存の後の書き込み（`set_saved_op` の `pageSetup`）、`write_links` の zip の編集（保存の前に `set_external_links`。`ras book edit` の `links` は編集した結果をモデルで読み直して書く）。
- 2 で外したもの（続き）: 保存の後処理（`write_saved_ops`・`deferred`）。`Book::save` / `to_bytes` は書いたバイトを触らない（コントロールのリンク先のセルは編集のときにモデルへ書く。`setSavedOp` は使われていなかったので消した）。読んだ後の zip の読み直し: 描画（`view::Drawings`）・外部リンク（`external::link_parts`）・シートとブックの保護・見出しの非表示・詳細フィルター・入力規則（`view.rs` の `Extras`、`extras.rs`、`patch/live.rs` の読み戻し）は、セルを読まないモデル（`reader::xlsx::read_reader_without_cells`）か開いているブックから読む。このために足したもの: `read_reader_without_cells`（書こうとすると `XlsxError::CellsLeftOut`）、`Worksheet::filter_mode`、`SheetProtection` の属性のないフラグを ECMA-376 の既定値にした（`formatCells` などは true）、セルの文字列の CR を `_x000D_` で書く（そのまま書くと CR LF が LF で読まれる）。
- `ras book edit` をモデルに載せ替え始めた（`patch::on_model` / `edit_book` / `apply_on_model`。CLI の `edit_on_model` が、図形・コントロールの編集に加えてこれらをモデルで行い、モデルで書く。ほかが混じる編集は従来どおりファイルで）: セルの値・数式・消去・コピー・移動・貼り付け・フィル・オートフィル・書式（セルのスタイル `style` を除く）・結合・行列の挿入・削除・幅と高さ・非表示・自動調整・標準の幅・並べ替え・重複の削除・区切り位置・グループと詳細の表示（集計の位置を除く）・入力規則の検査・フィルター（色・アイコンとテーブルのものを除く）・見出しの色・シートの非表示・移動・印刷範囲・ページ設定・改ページ・シートとブックの保護・ウィンドウ枠の固定・分割・表示（倍率・改ページプレビューなど）・名前（定義・変更・削除。名前を変えると使う数式も付いてくる）・入力規則（付ける・外す）・メモ（新しいメモは Excel と同じく 9pt の文字（日本語のブックは MS P ゴシック、ほかは Tahoma）で、セルの右上に 128 × 79 ピクセルの枠）。`patch/tests/model.rs` が両方の経路で行って読み戻した結果（セル・書式・結合・行・列・フィルター・名前とそのコメント・シート・ウィンドウ・ページ設定・改ページ・保護・入力規則・メモの文字と枠）を比べる。列の幅の違い（幅のない列をファイルの経路が 9.140625 で書いていた）は、列の幅をモデルに入れて（下）なくなった。違いが残るのは 2 つで、どちらもモデルのほうが Excel に近い: 固定を外したときのアクティブセル（ファイルの経路は A1 に戻す）と、名前を変える・消したときの、名前を使うセルの値（ファイルの経路は前の値のまま書き、Excel が開くときに計算し直すのに任せる。モデルは計算した値を書く）。モデルで名前を書き戻すとき、名前のコメントなどの属性を落としていた（`set_defined` が名前を作り直していた）のも直した。
- ハイパーリンクをシートが範囲ごとに持つようにした（2026-12-13。README の 2.1）。これまではセルが持ち、範囲のリンク（`ref="A1:C3"`）は読むと左上のセルだけに縮んでいた（開いて保存するだけで残りのセルのリンクが消えた）。RAS: `Book::hyperlinks` はリンクごとに範囲を返し（`LinkInfo::range`）、VBA の `Hyperlink.Range` はリンクの範囲、`Hyperlinks` は範囲に重なるリンク、`Delete` はリンクを丸ごと外して範囲の見た目を戻す。`Hyperlinks.Add` は今までどおり `Anchor` の最初のセルに付ける（範囲を渡したときに Excel が範囲に 1 つ付けるかは Excel で確かめる）。画面にはリンクの範囲のセル（使っている範囲の中）ごとに渡す。`ras book edit` の `link` もモデルで行う（比較のテストつき）。
- `ras book edit` のモデルへの載せ替え（続き、2026-12-13）: テーブル（作る・サイズ変更。サイズ変更はテーブルが持っていたもの（範囲・見出しの行・集計行・列の名前）をファイルの経路は部品から、モデルは `Table` から読み、列の見出しと計算列の続きの求め方は共用。足したもの: `Table::truncate_columns`）、すべてのフィルター（テーブルのもの、色・アイコンのもの）、詳細フィルターと「クリア」（`showAll`）、集計の位置、セルのスタイル（`style`。足したもの: `Workbook::hyperlink_style`＝組み込みのスタイル「ハイパーリンク」を Excel と同じ形で足す）、スレッド形式のコメント（横に置くメモはファイルの経路と同じ形）。シートの固有の名前（`_xlnm._FilterDatabase`・`Criteria`・`Extract`）と `filterMode`（足したもの: `Worksheet::set_filter_mode`）もファイルの経路と同じに持つ（オートフィルターを外したときに `_FilterDatabase` を消すのも）。比較のテスト（`patch/tests/model.rs`）にフィルター・テーブルのフィルター・`filterMode`・集計の位置・スレッド（id を除く）・スタイルの部品を足した。
- 外部リンク（切る・変える・更新）とマクロの登録もモデルで行う（2026-12-13）。マクロの登録: ボタン・図形・グラフ・コントロールに `Book::edit_objects` の `macro` で付ける。直したもの: マクロの名前は Excel と同じく `[0]!` を付けて書く（`ControlEdit`・`ObjectEdit`・コントロールを足すとき。名前に `!` があればそのまま）、グラフの枠（`graphicFrame`）にも `macro` を付ける（`DrawingAnchor::set_macro`）。RAS のファイルの経路も `[0]!` を付けるようにそろえた。
- 条件付き書式もモデルで行う（2026-12-13）: ルールを付ける（新しいルールが優先順位の先頭、データ バーは Excel 2010 の半分つき、Excel 2010 のアイコン セットは `extLst` だけ）・セルから外す・「ルールの管理」（`conditionalRules`。id はファイルの経路と同じく、シートのルールの順の `m<n>` と Excel 2010 のルールの順の `x<n>`）。RAS の `book/rules/conditions.rs`。比較のテストは、ファイルの経路の条件付き書式のテストの編集をすべて両方で行い、画面に渡すルールの一覧（書式・データ バーの見た目・優先順位・id）を比べる。
- メモ（2026-12-13）: モデルが新しく書くメモを Excel の「新しいメモ」と同じにした（`Worksheet::put_note` / `Workbook::put_note`・`Comment::new_note`・`Comment::set_note_text`。文字は 9pt のメモのフォント（日本語のブックは MS P ゴシック、ほかは Tahoma）、枠は 128 × 79 ピクセルでセルの右上、位置は列の幅・行の高さから）。これまで `Comment::new_comment` の枠は大きさも位置も固定で、文字にフォントがなかった。RAS の代役（`AddComment` など）・`ras book edit`・xljs の `cell.note` とスレッドの横に置くメモがこれを使う。
- `patch` の削除に向けて（2026-12-13 の調べ）: `patch::apply` を、モデルで行える編集（`on_model`）は `apply_on_model` で行うようにしてファイルの経路のテスト（`patch/tests.rs`・`patch/tests/live.rs`）を流すと、285 のうち 57 が通らない。内訳: 書き換えた部品の一覧を確かめるもの 27（ファイルの経路は変えた部品だけを書き、モデルはすべてを書き直す）、部品の XML の文字列を確かめるもの 20（属性の順・書き方の違い）、エディタ（`patch/live.rs`）の部品ごとの差分と元に戻す仕組みに関わるものと、そのほか 10（`what_the_file_cannot_follow_is_refused`＝ファイルの経路が断る編集をモデルが行う、`rows_deleted_take_what_belongs_to_them`＝メモの部品の名前、ヘッダー・フッターとブックの保護の属性の順など）。進め方: (1) テストを、XML の文字列や部品の一覧ではなくモデルから読んだ結果で確かめるものに書き換える、(2) そのほかの違いをモデルの側で直す、(3) `apply` をモデルにして、ファイルの経路の編集のコードを消す、(4) エディタ（`patch/live.rs`・`ras-wasm`）の部品ごとの差分による元に戻す仕組みを、RAS のロードマップ 77（編集をコマンドにする）の形に替える: コマンドは `Op` をもとにした ID と確定した値だけを持つもので、spreadsheet-core が適用して逆のコマンドを返し、消えるもの（削除した行のセル・範囲・図形など）は逆のコマンドに持たせる（M3 で消した `SheetAreas` に当たるものを作り直す）。元に戻す・やり直しは逆のコマンドで行い、ブックの写しや部品の差分は持たない（読み直しも書き直しもしない）、(5) グラフ・図形・コントロール・ActiveX の `Op` を `edit_objects` に寄せる、(6) `Sheet`（`ras-ovba`）。
- `patch` の削除（続き、2026-12-13）: (1) と (2) は済み、(3) は途中。(1) テスト（`patch/tests.rs`）は部品を Excel と同じく読み書きした形（属性の順・空の要素の書き方をそろえた `Xml`）で比べ、書式はモデルから読んで確かめる。(2) モデルの側で直したもの（どれも Excel の書き方に合わせた。既定値を書かないものは、編集が既定値にしたときに属性を外す形にし、ファイルから読んだものはそのまま書く＝`tests/round_trip_drops.rs`）: 書き出しが毎回同じになる（メモの作者を最初に出てきた順に。`tests/deterministic_write.rs`）、差分の書式が自分で持つ表示形式に番号を振る、新しいメモの図形の番号をシートごとの番号の区切り（1024 ずつ）で振る（`Workbook::new_vml_block`・`put_note` の引数）、フォントの名前を変えるとテーマのフォントを外す、行・列の大きさが変わったときに「セルに合わせて移動する」図形の位置を置き直す（`WorksheetDrawing::keep_placed`）、固定を外したときの選択範囲、左上が A1 のときの `topLeftCell`、グループがないときの `outlineLevelRow` / `outlineLevelCol`、表示中のシートの `state`、最初のシートの `activeTab`、シートを隠したときと動かしたときのアクティブなシートと最初に見えるタブ、既定のページ設定（倍率 100%・1 ページ。足したもの: `PageSetup::remove_scale` などの `remove_*`）、`fitToPage` が偽の `pageSetUpPr`、既定の `printOptions`・`headerFooter` の属性と空のヘッダー・フッター、既定の表示（`view` の標準・枠線・見出し・ゼロ。足したもの: `SheetView::remove_zoom_scale` などの倍率の `remove_*`）、パスワードのないブックの保護の空の属性。RAS の側: 入力規則・名前・条件付き書式の既定値を書かない、ヘッダー・フッターの空の区画を書かない、テーブルの見出しの行だけを消す行の削除を断る（列名と見出しのセルが食い違う）。テーブルの途中への列の挿入はモデルでは Excel と同じく列が増える（ファイルの経路は断っていた）。(3) `patch::apply` は、モデルで行える編集だけのときはモデルで行う（`apply_on_model`）。エディタ（`patch/live.rs`）は、ファイルの経路が編集の後のブックを持ち続ける仕組み（`apply_keeping_book`）と部品の差分で元に戻すので、(4) までファイルの経路（`patch::apply_file`）のまま。
- `patch` の削除（終わり、2026-12-13）: (3) と (4) は済み（(5)・(6) は前に済んでいた）。(3) `patch::apply` はモデルで編集して書き出すだけになり、ファイルの部品を書き換えるコード（`apply_file`・`apply_group`・`apply_parts`・`apply_objects`・`apply_keeping_book` と、部品ごとの書き換え・部品の読み取り・`Pack`）を消した（RAS の `ras-workbook` で約 1 万 7 千行）。`ras book edit` もモデルの経路だけ。ブックが日本語か（新しいコントロール・メモの既定のフォント）は `styles.xml` ではなくモデルの既定のフォントで決める。(4) エディタ（`patch/live.rs`・`ras-wasm`）は、すべての編集を開いたままのブックのモデルで行う。元に戻すは RAS のロードマップ 77 の形: 編集の前に、その編集で変わるもの（セル・行と列の大きさ・結合・フィルター・参照の動いた数式、またはシートとブックの部品・シートの出し入れ＝このリポジトリの `command::Command`。`Workbook::run` が適用して逆のコマンドを返す）か、逆の編集（挿入した行の削除・名前の変更の戻し）を取って持ち、戻すたびにやり直しの分が返る。ブックの写し・部品の差分・読み直しはしない。足したもの: `Command::InsertSheet` / `TakeSheet` が名前の定義をそのまま戻す（`names`）、`Workbook::sheet_removal_undo`・`remove_sheet_undoable`、`MediaObject` の中身を `Arc<[u8]>` に（取っておくときに写さない）。ファイルを書くのは保存などで要るときだけ（`Live::write` は `Book::to_bytes`）。表示も図形・画像・コントロールをモデルから読む（`--drawings` などファイルの中身を渡す引数は使わなくなった）。テストは、編集の列を行い、元に戻す・やり直すたびに `patch::apply` のファイル・編集の前のファイルと比べる（`patch/tests/live.rs`）。残り: RAS on web でマクロを有効にしている間の、セル・図形以外の編集（ファイルを書いてプログラムに読み直させる）と、コマンドの列を記録して再生する仕組み（RAS のロードマップ 77）。
- 2 で残っているもの: なし（`patch*` のバイト編集はすべて消した。上の「`patch` の削除（終わり）」）。RAS の側に残る課題（マクロを有効にしている間のセル・図形以外の編集、コマンドの列の記録と再生）は RAS のロードマップ 77。
- 3（xljs）: `fresh_parts` は `SheetDrawing` に、`vba/sheets.rs` は `Worksheet::code_name` に（読めない `.xlsb` は zip から `vbaProject.bin` だけ）、`api/numfmt.rs` は `gridcraft-numfmt` に替えた（xljs が Excel で確かめた表示＝標準の 11 文字に符号を数えない・1E-4 未満の小数・分数の近似を `gridcraft/numfmt` に `// xljs:` で入れた）。`src/book/` は残す: 開いていないブック（`xljs vba --include`、ドロップ、開発モードのウィザード）の数式・入力規則・名前・条件付き書式・グラフ・表の列を AI への説明文にするもので、(1) セルを読まずに必要な部品だけを読む（大きなブックでもモデルを作らない）、(2) ファイルに書かれた形（共有数式の範囲・x14 の拡張）をそのまま同じ形の数式・規則のまとめに使う、(3) 壊れた XML も読めたところまで説明する（`parse_partial`）、のため。モデルで同じことをするとブック全体を読むことになる。
- `xml_tree::Node` → `tree::Tree`（M6 の 5 から持ち越したもの、2026-12-13）: 読むだけの部品も、保存に使う木 `tree::Tree` で読む。検索の補助は、木の中の 1 つの要素を局所名で見る `tree::Element`（`Copy` な見方。子・属性・`val`・`val_flag`・`path`・`find`・`find_all`・`text`・`all_text`・`rich_text`）に移した。読み方は `Tree::read`（整形式だけ）・`read_partial`（読めたところまで。xljs の壊れた部品の説明）・`read_lenient`（VML）で、どれも深さ 256 より下を捨てる（`ReadOptions::max_depth`・`bounded`）。xljs の `src/book` がシートを流し読みしながら読む要素は `Tree::read_subtree`・`Tree::of_start`（条件付き書式・入力規則の要素はシートごとの木と要素の番号 `tree::Node` で持つ）。`drawingml` の `Package::xml`・`TreeParts`・`SheetDrawing`・`drawing_tree`・`vml_tree` は `Tree` を返し、`drawingml::geometry` の図形の定義も `Tree` から引く。コントロールの VML と ActiveX の部品は、持っている木をそのまま読む（読み手の木への変換 `of_tree` がなくなった）。RAS（`view/xml.rs`）と xljs（`src/xml.rs`）は `tree::Element` を再エクスポートする。
- VML の図形の番号と `cNvPr` の id の型（M6 から持ち越したもの、2026-12-13）: 公開の型 `ShapeId`（VML の図形の番号）と `ObjectId`（描画のオブジェクトの id）を入れ、コントロールを指す関数（`edit_control`・`control_named`・`control_text`・`SheetControls::get` など、`Control::shape_id`・`embedded_shape_ids`・`spid_number`・`add_form_control` / `add_activex_control` の戻り値）は `ShapeId`、描画のオブジェクトを指す関数（`Which::Id`・`ListedObject::id`・`add_object`・`duplicate_object`・`chart_xml`・`chart_frames`・`chart_spec` など）は `ObjectId` で受けて返す。`ListedObject::control` は真偽値から、写しのコントロールの `ShapeId` に（RAS はこれでコントロールの文字を読む。前は写しの id を図形の番号として渡していた）。`NonVisualDrawingProperties::control_shape_id` は写しでなければ None。ファイルの属性をそのまま映す構造体の値（`NonVisualDrawingProperties::id`・`EmbeddedObjectProperties::shape_id` など）と、番号を振る内部の計算（図形の番号と `cNvPr` の id の両方の空きを見る）は `u32` のまま。RAS: `patch` の `Op`（`Macro`・`Shape`・`Picture`・`Object` の `shape` と `id`、`NewControl::shape`、`ChartEdit::id`）と `find` の結果も型で持ち、編集が足したものは `Added::Object(ObjectId)` か `Added::Control(ShapeId)`（前は 1 つの `u32`）。JSON（`ras book edit`・画面）では数のまま。
- core の CI（clippy の pedantic と nightly の rustfmt）が、このブランチの M8 の途中から落ちていたので直した（2026-12-13）。
- `Cell.coordinate` を消した（2026-12-13。M4 の 5 から持ち越したもの。README の 2.9）。セルは自分の場所を持たず、場所は `Cells` の置き場所だけ: 反復はセルと一緒に場所を返す（`Worksheet::cells()`・`Cells::iter()`（前の `iter_collection`）・`iter_cells_by_row`・`iter_cells_by_column`・`iter_cells_by_range_sorted_by_column` が `(列, 行, &Cell)`、`cells_mut()` が `(列, 行, &mut Cell)`、`spilled_cells()` が `(列, 行, Cell)`）、`Worksheet::set_cell(座標, Cell)` は場所を受け取る。`Cell::set_coordinate`（場所と一緒に数式を動かした）は `Cell::move_formula(列, 行)`（数式の参照だけを動かす）に替えた。行・列の編集は座標を書き換えてから置き直す（`Cells::reindex`）のをやめ、新しい場所へ直に置き直す。読み込みは `<c>` の `r` を場所に、書き出しは場所から `r` を書く。`$` の固定の欄もセルから消えた。`spreadsheet-calc` の `at_of(列, 行)`・`read_formula(&Cell, CellRef)` も場所を受け取る。RAS・xljs はセルを読む所で場所を受け取るように変えた。

---

## 命名の整理（触る段階で一緒に）

| 今 | 直す先 | 段階 |
|---|---|---|
| `Workbook.chart_parts`・`set_chart_parts`（中身は読んだまま運ぶ全部品） | 部品の入れ物の名前（`parts`） | M2 |
| `backup_context_types`・`make_context_type_override`・`overrides`・`content_types` | `content_types` に統一 | M2 |
| `Raw*`・`Kept*`・`Unknown`・`backup_*`・`other_attributes`（どれも「読んだまま」） | 部品と要素は `Kept*`、構造体の読まない子と属性は `Unknown`。`Raw*` は M2 でなくなる | M2・M6 |
| `KeptRelationships`（XML の要素と名前空間も持つ） | 中身に合う名前 | M2 |
| `KeptAnchor`・`KeptShape`（読んだままの木と、部品の持ち主の 2 役）、`KeptVmlShape`（正本なのに `Kept`） | 役割ごとに分ける。コントロールの VML の図形は `Kept` を取る | M6（済み） |
| `adjustment_*`・`adjust_*`・`shift_*`・`edit_lines`・`insert_new_row`、`root_*`/`offset_*` | `edit_lines`・`LineEdit` と `at`/`count` | M3 |
| `rewrite_formulas`・`rewrite_xml`・`rewrite_tree`・`rewrite_kept`・`rewrite_parts`・`rewrite_elements` | 1 つの名前 | M3 |
| `coordinate`（セル・行列の番号・動かせるもの）、`Range`・`area`・`sqref`・`reference`・`address` | セルは `CellRef`、範囲は `RangeRef`（M3 の 5） | M3 |
| `Cell::value()`（文字列）・`cell_value()`・`raw_value()`、`cells()`・`cell_collection()`・`cells_crate()`、`_crate` の 2 つの意味 | 1 つの概念に 1 つの名前 | M4 |
| `Place`（重なり順）と `ObjectPlace`・`place()`（位置）・`placement`（`editAs`） | 重なり順は `order` | M6（済み。`Place` はなくなった） |
| `shape_id`・`spid`・`control_shape_id`・`read_number`・`ole_id`、`edit_object` の id と `edit_control` の id | VML の図形番号と `cNvPr` の id を型で分ける | M6（呼び方は `shape_id` と `id` にそろえた）・M8（済み。`ShapeId`・`ObjectId`） |
| `mirror`・copy・写し、`CopyOf` | `mirror` に統一 | M6（済み。`CopyOf` は複製の元で、写しではないので残す） |
| `Worksheet::sheet_controls()` と `drawingml::controls::sheet_controls(ws)`、`xml_tree::Node` と `tree::Node` | 片方を改名（`Node` は M6 で 1 つになる） | M6（`controls_of` は済み）・M8（済み。`xml_tree` を消した） |
| `gridcraft_calc::Cells`（トレイト）と `structs::Cells`（入れ物）、`Outline`（ホストでは行・列のグループ化） | トレイトの側を改名 | M7（済み。`BookRead`・`BookWrite` と `BookInfo`） |
| `Host`・`PassHost`・`book()`・`outline()`・変数の `wb`、`_in` の接尾辞 | `book` に統一。`_in` を取る | M1・M7（済み。`Host` は `Pass`、`PassHost` は `BookPass`、`outline`・`wb` は `book`） |
| `Block`・`Cover`（それぞれ 2 つの別の意味）、`functions/src/block.rs` の `Table` | 片方を改名 | M7（済み。スピルの索引の `Block` は `TILE`・`tiles`、`Cover` は `Covering`、`Table` は `ArgRows`） |
