# libraries/std/collections の設計判断

比較時の記録から、この領域の判断と理由を収録しています。現在の規則と対応範囲は仕様・API 参照資料を優先します。

## N38 Set収集の重複処理

2026-12-03 JST 採用。`Iter::collect_set` と標準の `SetCollector` は、同値の要素を一件にまとめて収集を続ける。`a`、`a`、`b` を集めると、どちらの経路でも `a` と `b` の二件になる。同値の判定と保持する代表値はN44に従う。 [変更前の経路差](../reference.md#6-setcollector-と学習モデル整合) [N44の設計判断](#n44-浮動小数点の列挙と集合の同値) [RustのHashSet](https://doc.rust-lang.org/stable/std/collections/struct.HashSet.html) [ECMAScriptのSet.add](https://tc39.es/ecma262/multipage/keyed-collections.html#sec-set.prototype.add) [JavaのSet](https://docs.oracle.com/en/java/javase/26/docs/api/java.base/java/util/Set.html)

設定IDなどの重複を入力エラーにしたい箇所は、初回リリースでは既存の `Iter::try_fold` と `Set::contains` で検査を明示する。既に存在する値を見つけたらその値を含む `Err` を返し、新しい値は `Set::insert` で蓄積する。 [Setの公開操作](../reference.md#15-stdcollectionsset) [短絡終端の規則](../reference.md#6-パイプラインと短絡)

F273の反映時には、共通collector表とSetの個別契約、共有Rustの `SetCollector.push` と対応する公開経路を揃える。専用の収集と汎用collectorで同じ文字列、正負のゼロ、`NaN` の重複を対照し、件数と保持する値を確認する。重複の後に異なる要素があれば収集し、汎用の `try_collect` で入力要素の `Err` に達した場合はN37・N40に従って元の失敗を返すことも確認する。 専用収集の実測 N37の設計判断 N40の設計判断

## N44 浮動小数点の列挙と集合の同値

2026-12-03 JST 採用。`Set` の要素と `Map`・`Table` のキーでは、すべての `NaN` を互いに同値とし、`+0.0` と `-0.0` も同値とする。他の浮動小数点値には数値の同値を使う。登録・検索・重複判定に同じ規則を適用し、タプルやレコードなどの複合キーの各要素にも再帰的に適用する。通常の数値比較は従来どおり `nan == nan` が `false`、`0.0 == -0.0` が `true` となる。 [変更前のSetの収集規則](../reference.md#513-collect_set-current-runtime-abi) [ECMAScriptのMapとSet](https://tc39.es/ecma262/multipage/keyed-collections.html) [ECMAScriptの数値の同値規則](https://tc39.es/ecma262/multipage/ecmascript-data-types-and-values.html#sec-numeric-types-number-sameValueZero)

`Set` と `Map` の浮動小数点の列挙順は数値の昇順とし、`NaN` は正の無限大の後に置く。同値とする値は順序上も同じ位置として扱う。`Set` は同値の候補が複数ある場合に最初に登録した値を保持する。たとえば `+0.0`、`-0.0` の順に収集すると、残る一件は `+0.0` で、どちらの符号でも検索できる。`collect_map` で同値のキーに再び到達した場合は `DuplicateKey` を返す。`Table` の列挙はD17の挿入順に従い、`Table::to_map` の結果は `Map` の順序に従う。 [Mapの収集と重複エラー](../reference.md#514-collect_map-current-runtime-abi) D17の設計判断

仕様と処理系への反映時には、別々に生成した `NaN` での検索と重複判定、両方の挿入順での符号付きゼロの件数と代表、無限大を含む列挙順、入れ子のキーの照合を公開経路で確認する。通常の数値比較と、`Table` から `Map` に変換した後の検索・列挙も対照する。 [Tableの収集とMap変換](../reference.md#515-collect_table-current-runtime-abi)

## N39 TableへのCSV取り込み

2026-12-31 変更。`Table` は文字列だけを受け取る。`load_csv` と `load_csv_with_header` を廃止し、`from_csv` と `from_csv_with_header` に置き換えた。ファイルの読み取りは `std.io.read_text` に任せ、`std.collections` が入出力に依存しないようにするためである。以下の読み取り規則と診断は変えていない。ファイルを開けないときの診断はなくなった。

2026-12-03 JST 採用。`Table::load_csv` の読み取り規則を `std.encode.csv`（今の `std.io.csv`）に揃える。UTF-8のCSVとして、引用符内のカンマ・改行、二重化した引用符 `""` を扱い、フィールドの空白を保持する。既定では先頭レコードもデータとして読み、ヘッダー付きの場合は呼び出し側の明示指定で先頭レコードをヘッダーとして扱う。 [標準のCSV codec](../../io/reference.md#551-csv-を読む) [PythonのCSV](https://docs.python.org/3/library/csv.html) [GoのCSV](https://pkg.go.dev/encoding/csv) [SQLiteのCSV取り込み](https://sqlite.org/cli.html)

データレコードはちょうど2列とし、1列目をキー、2列目を値とする。空文字の値は受理し、空文字のキー、列数違い、重複キーはエラーにする。成功時はデータレコード順で列挙できる完成済みの `Table<Str, Str>` を返す。失敗時は原因と位置を含む `Err(Diagnostic)` を返す。重複の診断にはキーと初出・再出現のデータレコード位置を含める。例えば `a` が1番目と3番目に出現した場合は、両方の位置を特定できるようにする。 [変更前のTableのCSV契約](../reference.md#16-stdcollectionstable) D17の設計判断

F283の反映時には、現行の行単位の分割をCSVの読み取り規則に揃え、Tableへの取り込みと公開診断を接続する。公開経路で、引用符内のカンマ・改行・二重引用符、空白の保持、既定の読み取りと明示的なヘッダー処理、空値、データレコード順を確認する。引用符不正、列数違い、空キー、重複キーについては、原因と位置を含む `Err` が返ることを確認する。 F283の実行台帳
