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
- **列の幅と行の高さ（M8）: 済み**（`metrics.rs`・`drawingml/sizes.rs`）。
  - 換算の式（余白 `2⌈幅/4⌉+1`、既定の列の幅、`ColumnWidth` と画素、`<col width>`）は 25 のフォント × 8 つの大きさで Excel と同じだった。列の幅は標準のフォントだけで決まり、セルのフォントでは変わらない。
  - 数字の幅と行の高さは大きさに比例しないので、Excel 2021 で測った表（25 とおりのフォント × 6〜72pt の 21 の大きさ。あいだは補間）にした。測っていないフォントは、Excel が持たないフォントと同じく、名前が ASCII なら Arial、そうでなければ ＭＳ Ｐゴシックとして扱う。Aptos・等线・新細明體は測った PC に入っていなかったので表にない（入っている PC で測って足す）。
  - 標準のフォントは、Excel が表示するもの（`ShownFonts`、`Workbook::shown_fonts`）で数える。テーマのフォント（`scheme` が `minor`・`major`）は、言語の文字のテーマのフォント（日本語なら `Jpan`。`ea`・`latin` ではない）、なければ名前。`defaultThemeVersion` が `166925`・`124226` なら、テーマの部品でなく組み込みのテーマ（Office 2013-2022・2007-2010）のもの（ほかの値はテーマの部品）。日本語の Excel で確かめた。ほかの言語は同じ形にしただけで未確認。openpyxl のブック（Calibri、Office 2007 のテーマ）は ＭＳ Ｐゴシックになる。
  - 行の高さ（`Sizes::of`）: `customHeight` のある行と、高さがあって Excel が書いた（`x14ac:dyDescent` のある）行はファイルの高さ。ほかは Excel が開くときに求める高さ（`Sizes::fitted_heights`）: 行のセル（値のない書式だけのセルも、フォントのないセルは標準のフォント）と行のスタイルのフォントのいちばん高いもの、折り返しのセルは改行の行数ぶん。Excel 2021 は `dyDescent` のない行の `ht` を見ずに求め直す。`dyDescent` のある行は、開いたときにウィンドウに見えている行は `ht`（なければ既定）のまま（スクロールして戻っても変わらない）、見えていない行は求め直す（どの行かはウィンドウの大きさと行の高さによる。高さ 20pt の行のシートを既定のウィンドウで開くと 1〜34 行目が `ht` のまま、ウィンドウの高さ 300 なら 1〜4 行目）。このクレートで書いた行の高さを Excel で開いて比べ、同じだった。
  - 残り: 長い文字列の折り返し（幅から行数を求める）は数えない。セルの中の書式の違う文字（リッチテキスト）のフォントも数えない。フォントを変えた行の `ht`・`dyDescent` は書くときに直さない（Excel の書いた行のフォントをこのクレートで大きくすると、開いたときに見えている行は Excel で元の高さのまま）。
- **ハイパーリンク（RAS）: 済み**（RAS のブランチ `range-hyperlinks`）。Excel の `Hyperlinks.Add` は範囲に 1 つのリンクを付ける（`<hyperlink ref="A1:C3">`。複数の領域なら領域ごと、返すのは最後の領域のリンク）。同じ範囲のリンクだけを置き換え、重なるだけのリンクは残す（両方のセルの `Hyperlinks.Count` は 2）。文字は最初のセルだけ（空ならアドレス、`TextToDisplay` があれば上書き）、ハイパーリンクのスタイルは範囲のすべてのセル。どのセルから消してもリンクごと消える。ハイパーリンクの挿入（Ctrl+K）も同じ。範囲のリンク（`Range.Hyperlinks`、`Delete`・`ClearHyperlinks`・`ClearContents`・`Clear`・ハイパーリンクの削除で消えるもの）は、範囲を含むか範囲の中にあるリンクで、一部だけ重なるリンクは含まない（複数の領域なら、どれかの領域の中にあるリンクだけ）。ハイパーリンクの削除は、消したリンクのセルだけを標準のスタイルに戻す。このクレートの `Worksheet::set_hyperlink`・`remove_hyperlinks`・`hyperlinks_of`、RAS の互換レイヤー・`Book`・`ras book edit` の `link`・プレビューをこれに合わせた（RAS は今の `main` の spreadsheet-core で動くよう、自分で同じ規則を持つ。`Cargo.lock` を進めたらこのクレートのものに替えられる）。セルの貼り付け先のリンクの扱いは確かめていない（重なるものを消すまま）。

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
- **`Calc::circular`**（M1）: RAS が循環参照の表示（ステータスバーの「循環参照: B1」）と `Worksheet.CircularReference` に使う（2026-12-14）。ファイルは循環参照を値（0）で持つので、開いたブックの循環参照は計算せずに `Calc::find_loops`（数式のグラフの強連結成分。調べる参照の数に上限）で見つける。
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
