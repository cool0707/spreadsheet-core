# ロードマップ: モデルを正にする

2026-12-12 のコードレビューで決めた整理の道筋。
方針は 1 つ: **ブック（umya-spreadsheet の `Workbook`）を正とし、読み込み・編集・計算・書き出しをすべてその上で行う。**
同じものをモデルの外に二重に持たない。モデルの前後でファイルのバイトや XML を直に触らない。「ホスト」は xljs と RAS。

M0〜M8 はすべて実施した（2026-12-13。M8 はブランチ `claude/magical-gates-ob0i17`）。この文書は、残っている仕事（残務）と、済んだ段階の要約。
各段階の詳しい記録（決めたこと・ホストから見える変更・計測・調べた結果）は、整理する前の版にある（`git show bfee877:ROADMAP.md`）。

## 残務

### 1. `main` への取り込み

M8 のブランチ `claude/magical-gates-ob0i17`（3 つのリポジトリで同じ名前）を `main` に入れる。M0〜M7 は取り込み済み。

1. spreadsheet-core を先に入れる。RAS と xljs の `main` は、`Cargo.lock` が指す spreadsheet-core の `main` で組み立てるので、M8 の API（`Cell.coordinate` がない、`get_*` の別名がない、`ShapeId`・`ObjectId` など）が先に要る。
2. RAS と xljs のブランチで `cargo update -p umya-spreadsheet -p gridcraft-core` を実行して `Cargo.lock` を進め（同じ git の出どころの `spreadsheet-calc`・`gridcraft-*` も一緒に進む）、コミットしてから `main` に入れる。それまでは、CI が同じ名前の spreadsheet-core のブランチで組み立てる（RAS は `.github/scripts/core-branch.sh`、xljs は `tools/core-branch.sh`）。
3. xljs の CI は `main`・`ccr-*` への push と PR でしか走らないので、Windows のテスト（ダイアログ・WebView2）は PR で初めて走る。このブランチで確かめたのは Linux の `cargo test --lib`。

### 2. Excel での確認

Windows と Excel のある環境で行う（xljs の `tools/excel-verify/`。LibreOffice は Excel が開けないファイルも開くので使わない）。

2026-12-14 に Excel 2021（日本語、96 dpi）で確かめた。

- **グラフ（M5）: 済み**。`charts_all_kinds` の 39 種類を Excel は修復なしで開き、どのグラフも `ChartType` が `KINDS` の番号と同じで、絵も種類どおり。Excel で保存したものを `tests/test_files/charts_all_kinds_excel.xlsx` に置いた（`round_trip_drops`・`round_trip_stable` は何も落とさず通る）。それをこのクレートで書き直したものも Excel は修復なしで開く。
- **列の幅と行の高さ（M8）: 式は正しく、表が違う**。
  - 正しかったもの（25 のフォント × 8 つの大きさの 200 とおり、すべて）: 実際の数字の幅から求めた余白 `2⌈幅/4⌉+1`（幅 9 以上も）、既定の列の幅（8 の倍数）、`ColumnWidth` と画素の行き来、ファイルの `<col width>`、`StandardWidth`。Excel はファイルの `defaultRowHeight` を `customHeight` のないときは使わない（30・10・0 にしても 18.75）。`customHeight="1"` なら使う。`defaultRowHeight` のないシートは Excel が開けない。
  - 違ったもの: 数字の幅と行の高さは大きさに比例しない（游ゴシック 9pt: 7・15.75、10pt: 7・16.5、12pt: 9・19.5、14pt: 11・24。Calibri 10pt: 7・12.75、14pt: 10・18.75）。11pt でも表と違うものがある: BIZ UDPゴシック 11・13.5（表は 8・18.75）、Verdana 10pt 8（表は 7）。Aptos・等线・新細明體はこの PC に入っていない。表にないフォントは、入っていればそれぞれの値（Consolas 8・15、Segoe UI 8・16.5、HG丸ｺﾞｼｯｸM-PRO 11・13.5）。入っていなければ、名前が ASCII なら 8・14.25（Arial 相当）、そうでなければ 8・13.5（ＭＳ Ｐゴシック相当）で、Calibri・游ゴシックではない。
  - 要ること: 比例させるのをやめ、フォント × 大きさの測った値の表にする（下の「測った値」）。
- **ハイパーリンク（RAS）: Excel は範囲に 1 つのリンクを付ける**。`Hyperlinks.Add(Range("A1:C3"), …)` で `Hyperlinks.Count` は 1、`Range.Address` は `$A$1:$C$3`、ファイルは `<hyperlink ref="A1:C3">`。範囲のどのセルの `Hyperlinks.Count` も 1 で、`B2.Hyperlinks(1).Delete` で範囲のリンクごと消え、スタイルも標準に戻る。ハイパーリンクのスタイルは範囲のすべてのセルに付く。文字は最初のセルだけに入る（空ならアドレス、`TextToDisplay` があればそれで上書き、値があれば残す）。範囲のリンクの中のセルに別のリンクを付けると両方が残る。RAS の `Book::set_hyperlink` は最初のセルに付けるので、範囲で付けるように直す（RAS の仕事）。

#### 測った値（数字の幅 px / 行の高さ pt。Excel 2021、この PC に入っているフォント）

標準スタイルのフォントを変え、`ColumnWidth` 10 と 20 の列の幅の差から数字の幅、`StandardHeight` から行の高さを取った（変えたブックを開き直しても同じ）。

| フォント | 8 | 9 | 10 | 11 | 12 | 14 | 16 | 20 |
|---|---|---|---|---|---|---|---|---|
| 游ゴシック / Yu Gothic | 6/12.75 | 7/15.75 | 7/16.5 | 8/18.75 | 9/19.5 | 11/24 | 12/25.5 | 15/33 |
| 游明朝 / Yu Mincho | 6/12.75 | 7/15.75 | 7/16.5 | 8/18 | 9/19.5 | 10/24 | 11/25.5 | 15/33 |
| 游ゴシック Light | 6/12.75 | 6/15.75 | 7/16.5 | 8/18 | 9/19.5 | 10/24 | 11/25.5 | 14/33 |
| ＭＳ Ｐゴシック・ＭＳ ゴシック・ＭＳ 明朝・ＭＳ Ｐ明朝 | 6/10.5 | 6/11.25 | 7/12 | 8/13.5 | 8/14.25 | 10/17.25 | 11/18.75 | 14/24 |
| メイリオ / Meiryo | 7/14.25 | 7/15 | 8/16.5 | 9/18.75 | 10/19.5 | 12/22.5 | 13/24.75 | 17/33 |
| Meiryo UI | 7/12 | 7/12 | 8/14.25 | 9/15.75 | 10/16.5 | 12/19.5 | 13/21 | 17/28.5 |
| BIZ UDPゴシック | 8/11.25 | 9/12 | 10/12 | 11/13.5 | 12/14.25 | 14/16.5 | 16/18.75 | 21/23.25 |
| BIZ UDゴシック | 6/11.25 | 6/12 | 7/12 | 8/13.5 | 8/14.25 | 10/16.5 | 11/18.75 | 14/23.25 |
| BIZ UDP明朝 Medium | 7/11.25 | 8/12 | 9/12 | 10/13.5 | 11/14.25 | 13/16.5 | 14/18.75 | 18/23.25 |
| HGPｺﾞｼｯｸM | 6/10.5 | 7/11.25 | 8/12 | 9/13.5 | 9/14.25 | 11/17.25 | 12/18.75 | 16/24 |
| HG丸ｺﾞｼｯｸM-PRO | 8/10.5 | 9/11.25 | 10/12 | 11/13.5 | 12/14.25 | 14/17.25 | 16/18.75 | 20/24 |
| 맑은 고딕 / Malgun Gothic | 6/11.25 | 7/12 | 7/13.5 | 8/16.5 | 9/17.25 | 10/20.25 | 12/26.25 | 15/31.5 |
| Yu Gothic UI・Segoe UI | 6/10.5 | 6/12 | 7/14.25 | 8/16.5 | 9/17.25 | 10/20.25 | 11/25.5 | 15/30.75 |
| Calibri | 6/11.25 | 6/12 | 7/12.75 | 7/15 | 8/15.75 | 10/18.75 | 11/21 | 14/26.25 |
| Arial | 6/11.25 | 7/12 | 7/12.75 | 8/14.25 | 9/15 | 11/18 | 12/20.25 | 15/25.5 |
| Tahoma | 6/10.5 | 7/11.25 | 7/12.75 | 8/14.25 | 9/15 | 10/18 | 11/19.5 | 15/25.5 |
| Verdana | 7/10.5 | 8/11.25 | 8/12.75 | 10/14.25 | 10/15 | 12/18 | 13/19.5 | 17/24.75 |
| Times New Roman | 6/11.25 | 6/12 | 6/12.75 | 7/15 | 8/15.75 | 9/18.75 | 11/20.25 | 14/26.25 |
| Consolas | 6/11.25 | 7/12 | 7/12.75 | 8/15 | 9/15.75 | 10/18.75 | 12/20.25 | 15/26.25 |
| Century | 6/12.75 | 7/13.5 | 7/12.75 | 8/14.25 | 9/15.75 | 11/18 | 12/20.25 | 15/25.5 |
| Century Gothic | 6/13.5 | 7/14.25 | 7/13.5 | 8/16.5 | 9/17.25 | 11/18 | 12/19.5 | 15/26.25 |
| 入っていない、名前が ASCII（NoSuchFont・DengXian） | 6/11.25 | 7/12 | 7/12.75 | 8/14.25 | 9/15 | 11/18 | 12/20.25 | 15/25.5 |
| 入っていない、名前が ASCII でない（存在しないフォント） | 6/10.5 | 6/11.25 | 7/12 | 8/13.5 | 8/14.25 | 10/17.25 | 11/18.75 | 14/24 |

Aptos・等线・新細明體（PMingLiU）はこの PC に入っておらず、測った値は代わりのフォントのもの（Aptos 11: 8/15、等线 11: 9/16.5、新細明體 11: 9/15、12: 9/15.75）。入っている PC で測り直す。

### 3. 計算でまだ答えないもの（README の 2.11）

- **`CELL("filename")`**: 空を返す。エンジンは `BookInfo::source_path` で尋ねるが、`Workbook` はファイルの場所を持たないので `spreadsheet_calc::Info` は答えない。ホストがファイルの場所を渡す口（`Info` か `Workbook` に）が要る。
- **`GETPIVOTDATA`**: `#REF!` を返す。ピボットテーブルは読んだまま運ぶ部品（`KeptPart`）で型を持たないので、答えるにはピボットテーブルとキャッシュの部品を読む必要がある（エンジンの `BookInfo::pivot_report`・`pivot_data` は既定の実装のまま）。
- **スピルのエラーの保存**: `#SPILL!`・`#CALC!` などを、Excel のように rich value のエラー（`_error`。セルの `vm`）として書いていない。保存の形は `#VALUE!`（`CellRawValue::saved()`）で、Excel で開くと再計算されるまでそう見える。

### 4. 型付きの読み手を書き直すときに行うもの

- **`helper/prefixes.rs` を消す（M2 の 6）**: 描画の部品を名前空間で読んで Office の接頭辞（`xdr`・`a`・`r`・`a14`…）に書き直す前処理（呼ぶのは `kept_anchor.rs` の `read_drawing` だけ。Excel の書いた描画は書き直さない）。型付きの読み手が接頭辞付きの名前と照合しているので残した。消すのに要ること:
  - `structs/drawing/` の読み手（`set_attributes` を持つ 96 ファイル。接頭辞付きのバイト列との比較が 81 ファイル・328 か所）を、`quick_xml::NsReader` を受けて「名前空間 + ローカル名」で照合する形に、一度に変える。`r:embed`・`r:id`・`r:link` などの属性も。
  - 読まない子と属性（`tree::Unknown`・`AnchorContent::other`）は読んだ名前のまま木に持つので、読んだ接頭辞が Office のものと違う・重なるときの付け替えを木の側に移す。`AnchorParts::read` のリレーションの id（`r:`）、`a14:compatExt`、`mc:AlternateContent` の `Requires`・`Ignorable` の値も同じ。
  - シートの読み手も同じ形（`reader/xlsx/worksheet_namespace.rs`）なので、描画だけを変える理由は薄い。読み手を木から読む形にするなど、書き直すときに一緒に行う。

### 5. ホストの側（このリポジトリの外）

- **RAS のロードマップ 77 の残り**: RAS on web でマクロを有効にしている間の、セル・図形以外の編集（まだファイルを書いてプログラムに読み直させ、元に戻すもファイルで行う）と、コマンドの列を記録して再生する仕組み。

## 決めたこと

| # | 決定 |
|---|---|
| D1 | umya-spreadsheet は `gridcraft-core`・`gridcraft-formula`・`gridcraft-numfmt` に依存する。数式の解析と書き換え・A1 参照・表示形式はそこに 1 つだけ持つ。 |
| D2 | GridCraft 本家は v0.20.0（`a13d6261`）まで取り込み、追従をやめた。`gridcraft/` は自分のコード。 |
| D3 | 計算エンジンと umya のブックをつなぐもの（アダプタ）は 1 つのクレート（`calc/` の `spreadsheet-calc`）。解析済みの数式・計算結果・スピルはブックが持つ。 |
| D4 | 遅延読み込み（`lazy_read`）は廃止した。 |
| D5 | 型付きのグラフのモデルは消した。グラフは「枠のアンカー + グラフの部品の木」の 1 つの形で持ち、作成と変更は `ChartSpec`（RAS の `patch/chart.rs` を移したもの）で行う。 |
| D6 | 旧い `new_chart` で作れたもの（3-D・バブル・補助円付き円・軸のタイトルなど）は、型付きのモデルを消す前に `ChartSpec` に足した。 |
| D7 | xljs は後から合わせた（M8 のブランチで）。RAS は各段階で一緒に直した。 |

## 済んだ段階

| 段階 | 行ったこと |
|---|---|
| M0 安全網と削除 | 往復テスト（全ファイルを 2 回読み書きして部品・XML・リレーション・Content Types を比べる）、警告 0、型付きのピボット（約 4,500 行）・使われないファイルと依存の削除。2026-12-13 に `#[deprecated] get_*` の別名 1,135 個と `byteorder` も消した。 |
| M1 GridCraft の取り込み | 本家を取り込んで追従を終え、計算が使わないもの（`gridcraft-model` の約 4,000 行、Python のセル、入力の方言など）を削った。 |
| M2 読み込みと書き出し | zip を読むのは 1 か所（`PartStore`）、読んだまま運ぶのは `KeptPart`、`.rels` と Content Types の読み書きを 1 つにした。読む時間・メモリは悪くなっていない（`issue_188_2.xlsx` は 122 → 83 ms）。 |
| M3 数式と編集 | 数式の書き換えは `gridcraft_formula` の木の上の 1 か所（行・列の編集 `Workbook::edit_lines`・`LineEdit`、シート名の変更と削除、シートの複製、`rewrite_formulas`）。名前はブックの 1 つのリスト、共有数式は読むときにばらす、表示形式は `gridcraft-numfmt`。 |
| M4 セル・スタイル・共有文字列 | 書き出しは行の束を歩き、スタイルの重複は `Hash` で引き、共有文字列は書き手の表（`Arc<str>` がキー）。セルの反復は 1 つの形。60 万セルの書き出しは 728〜749 → 623〜672 ms。 |
| M5 グラフ | 型付きのグラフのモデル（約 2 万行）を消し、`ChartSpec`（39 種類）・`Workbook::add_chart`・`set_chart`・`chart_xml`・`chart_points` にした。Excel での確認だけが残る（残務の 2）。 |
| M6 描画とコントロール | 描画は文書の順の 1 本の並び（`WorksheetDrawing::items`）で、アンカーとメモの枠はいつもモデルから書く（読まないものは `Unknown`）。テーマの色の表は `ColorScheme` の 1 つ、MS-OFORMS の解析は 1 本、描く側への窓口は `drawing_parts`・`vml_parts`。RAS の表示はモデルから描く。 |
| M7 計算をモデルに | `spreadsheet-calc`（トレイトは `BookInfo` ← `BookRead` ← `BookWrite`）。スピルは `Worksheet::spills()`、ファイルが持てないエラーはセルの `CellRawValue::CalcError`、計算の設定は `calcPr` から、保存しない評価は `Calc` のメソッド。 |
| M8 ホストの迂回をなくす | 外部リンク・ヘッダーとフッターの絵・ファイルが定義する表示形式・セルの画像・列の幅と行の高さ（`metrics::FontMetrics`）をモデルに足した。RAS は保存の後処理・zip の読み直し・`patch` のバイト編集（約 1 万 7 千行）をなくし、すべての編集をモデルで行う（元に戻すは `command::Command` と逆の編集）。xljs は `main` に合わせ、描画・コード名・表示形式をモデルから読む。`xml_tree` を `tree::Tree`・`tree::Element` に替え、VML の図形の番号と描画の id を型（`ShapeId`・`ObjectId`）で分け、`Cell.coordinate` を消した。ハイパーリンクはシートが範囲ごとに持つ。 |

## 残したもの（理由）

- **`Coordinate`・`Range`・`Address`**（M3）: `$` の有無と `A:C`・`1:3` のような片側の参照を文字のまま往復させる型。`gridcraft_core` の `CellRef`・`RangeRef` はそれを持たない。解析とシート名の引用の規則はそれぞれ 1 つ。
- **色合いの計算 2 つ**（M6）: セルの色の `tint`（Excel の 240 段階の HLS）と DrawingML の色の変換（`lumMod` など）は式の違う別物。
- **`gridcraft_model::Workbook`**（M1）: エンジンのテストの土台。アダプタでも同じ筋書き（`gridcraft/calc/src/story.rs`）を走らせて比べる。
- **`Calc::circular`**（M1）: RAS が循環参照の警告に使う。
- **パスワード付きの書き出し**（`helper/crypt/*`。M0）: 読み込みもいずれ実装するので、復号側の分岐も残す。
- **xljs の `src/book/`**（M8）: 開いていないブックの数式・入力規則などを AI への説明文にするもの。セルを読まずに必要な部品だけを読み、ファイルに書かれた形（共有数式の範囲・x14 の拡張）をそのまま使い、壊れた XML も読めたところまで説明するため、モデルを作らない。
- **`get_type`・`get_macro`**: `type`・`macro` は Rust の予約語なので `get_` を付けたまま。

## 命名の決まり

M0〜M8 で直した名前の約束。新しく足すものもこれに合わせる。

- 公開の関数に `get_` を付けない（上の 2 つを除く）。読む関数は名前だけ、書く関数は `set_`、変える参照は `_mut`。
- 読んだまま持つもの: 部品とシート・ブックの要素は `Kept*`（`KeptPart`・`KeptContent`）、構造体が読まない子要素と属性は `tree::Unknown`（`attribute`・`set_attribute`）。`PartStore.overrides` は [Content_Types] の Override そのもの。
- 書き換え: 数式は公開の `Workbook::rewrite_formulas` の 1 つ。クレートの中で読んだままの XML を書き換えるのは `rewrite_xml`。行・列の編集は `edit_lines`（`LineEdit`）で、各部分の関数は `shift_lines(edit)`、その補助は `shift_<対象>`。
- セル: `value()` は値の文字、`raw_value()` は型付きの値（`CellRawValue`）、`cell_value()` は値と数式を持つ `CellValue`。`cells()` は場所付きの反復、`cell_collection()` は入れ物（`&Cells`）。セルは場所を持たない。
- 番号: VML の図形の番号は `shape_id`（`ShapeId`）、描画のオブジェクト（`cNvPr`）の id は `id`（`ObjectId`）。`spid` は属性そのもの（`o:spid`・`_x0000_s1025`）を指すときだけ。
- 写しと複製: コントロールと埋め込みオブジェクトの、描画の中の代わりの図形は「写し」（`mirror`）。オブジェクト・シートの複製は copy（`duplicate_object`・`CopyOf`・`copy_sheet`）。
- 計算: ブックを指す名前は `book`。トレイトは `BookInfo`・`BookRead`・`BookWrite`、評価器が周りに求めるものは `eval::Pass`。`_in` の接尾辞は付けない。範囲の値を計算の間持つものは `Block`、スピルの索引の升目は `TILE`、セルを覆うスピルは `Covering`、関数の引数の行は `ArgRows`。
