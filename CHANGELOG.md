# 変更履歴

変更の作成者が利用者に影響する点を「未リリース」に追記します。リリース担当者は公開時に対象の版、日付、移行手順を確認し、版ごとに整理します。

## 未リリース

- `Schema.diff` の変更内容を `List.head` や `List.get` で取り出すと、`Shareable` を証明できないとして型検査で拒否されるのを直しました。`TypeRef<T>` は `Immutable` と `Shareable` を満たします。
- MIR 実行で、`op.precedence` などの演算子パーサーを `identifier`、`comment_line`、入れ子にしない `comment_block`、内側の `recursive` と組み合わせると `parse.plan.required` になるのを直しました。
- 型名に続く存在しない名前（`List.zzz` など）を、型検査で拒否するようにしました。
- 同じ名前のトップレベル関数を2回定義すると、型検査で拒否するようにしました（`language.function.duplicate`）。
- 同じ型の固有メソッドを同じ名前で2回定義すると、型検査で拒否するようにしました（`language.impl.method_duplicate`）。
- 同じ型の固有の `impl` を分けて書いたときに、AOT でビルドできないのを直しました。
- パッケージの別のモジュールで定義した型の、公開された固有メソッドと `prop` を呼べるようにしました。
- `main` が `Result` の `Err` を返すと、標準エラーに報告して終了コード 1 になるようにしました。以前は終了コード 0 で何も出ませんでした。
- 配列、`List`、`Option`、`Result`、`Map`、`Set` の存在しないメンバーを、型検査で拒否するようにしました。
- 利用者定義のコンストラクタを関数値として渡したとき、MIR と AOT で実行できないのを直しました。
- 算出プロパティ `prop 名前: 型 = 式`（またはブロック）を `trait` と `impl` に追加しました。`値.名前` で参照し、本体の効果は `!{}` に制限されます。
- 固有メソッドを呼ぶと、効果注釈のある関数で常に `effects.contract.unproven` になる不具合を直しました。
- **互換性のない変更:** `effect {タグ} 式` と `effect {タグ} { ... }` が、その範囲の効果の上限を検査するようになりました。以前の `effect {タグ} { ... }` はタグを検査していませんでした。タグのない `effect { ... }` は構文エラーです。
- `let パターン = 式 else ...` を追加しました。`else` の後ろは一つの式かブロックです。不一致の場合の処理は、`return`、`break`、`continue`、`panic` などで抜ける必要があります。
- `if let パターン = 式 then 値 else 代替` を追加し、`if` と同じく2形式で書けるようにしました。
- **互換性のない変更:** 旧型名 `Int`、`UInt`、`Float`、`Bool`、`Char`、`Str`、`Bytes`、`Int8`〜`Int64`、`UInt8`〜`UInt64`、`Float32`、`Float64` を廃止しました。`int`、`bool`、`string`、`i64` などの小文字の型名を使います。旧名を置き換える言語サーバーの候補と移行ツールの対象も取り除きました。
- 標準ライブラリの trait を小文字の型名で実装すると、署名の不一致になる不具合を直しました。
- **互換性のない変更:** 縦棒ラムダの型注釈と戻り値型（`|x: int| -> int { x }`）を廃止しました。`fn(x: int) -> int { x }`、式が本体なら `fn(x: int) = x + 1` と書きます。
- **互換性のない変更:** `match ... with` の最初のアームの `|` と、`for`・`while` の本体が式のときの `do` は省略できません。効果注釈は `where` 句の後ろに書きます。
- **互換性のない変更:** 状態変更の表記を `write` に統一しました。可変借用は `&write T`、受け手は `&write self`、効果は `!{write}` と書きます。`&mut` と `!{mut}` は構文エラーになります。診断、型表示、MIR、標準ライブラリの公開契約でも `write` と表示します。`@ownership` の `mutability: "mut"` は変わりません。
- **互換性のない変更:** レコードの更新を `r.{ x: 1 }` に改めました。`r with { x: 1 }` と `{ ..r, x: 1 }` は構文エラーです。
- **互換性のない変更:** 呼び出しに続けてラムダを渡す `f(a) with |x| { ... }` を廃止しました。`f(a) <| |x| { ... }` と書きます。`<|` は最後の仮引数に値を渡すので、ラムダがそれ以外の仮引数なら `f(a, |x| { ... })` と書きます。`|>` や後置操作が後ろに続くときは、全体を括弧で囲みます。[逆向きパイプ](spec/values/expressions.md#逆向きパイプ-)
- **互換性のない変更:** パターンの別名 `name @ pat` を廃止しました。`pat as name` と書きます。選択肢全体に名前を付けるときは `(p | q) as name` です。
- **互換性のない変更:** `where` 句の `where Trait<T>` 形式を廃止しました。`where T: Trait`、型引数を持つトレイトは `where T: Add<T, T, T>` と書きます。一つの制約にはトレイトを一つ書きます。
- `&string` の値を、比較、文字列の連結、補間、`format`、`string` 型の引数で `string` として使えるようにしました。
- 引数の型が `&string` の関数に `string` の値を渡せるようにしました。以前は型エラーになり、呼び出す方法がほとんどありませんでした。[文字列型の名前と借用](spec/values/values-and-types.md#a1-プリミティブ基本型)
- 文字列（借用型 `&string` を含む）の `len()`（UTF-8 のバイト数）、`is_empty()`、`starts_with()` と、文字列・数値・`bool`・`char` の `to_string()` が、型検査を通った後に実行で失敗する不具合を直しました。MIR では実行時エラー、AOT では一部が panic や異常終了になっていました。[メソッド形の呼び出し](libraries/std/text/reference.md#メソッド形の呼び出し)
- [軽量 IDE](tools/ide/native/README.md#windows移植中) の Windows 版（移植中）を追加しました。編集、タブ、ファイル一覧、検索と置換、実行と検査、言語サーバー、設定、Vim / Emacs が使えます。支援技術にはファイル一覧、タブ、検索欄を公開しますが、本文は公開していません。
- `libwindowhost` の Windows 版で独自のキー反復を指定できるようにし、`libuisurface` の Windows 版の描画のちらつきを直しました。
- 公開 CLI とデバッガのビルド・試験の入口を [tools/reml](tools/reml/README.md) に移しました。CLI の実行ファイル名は `reml` です。
- [構文解析](compiler/syntax/README.md)、[意味解析](compiler/analysis/README.md)、[整形](tools/fmt/README.md)、[言語サーバー](tools/lsp/README.md)を個別に検査できます。
- [標準ライブラリ](libraries/std/README.md)の各分野から宣言、実装、適合例をたどれます。言語サーバーは `std.parse.run` などの補完候補に公開署名と実行方式ごとの対応状況を表示します。
- Reml が権利を持つコード、文書、書籍、作例と C ライブラリに [MIT または Apache-2.0](LICENSE) を適用しました。
- [言語仕様書](spec/README.md)の規則から、受理・拒否の例と期待結果を参照できます。旧 ID と入力の関係を[適合例の一覧](tests/conformance/cases.json)に残しています。
- 日常の検査と CI で使う[対象別のコマンド](dev/xtask/README.md)を追加しました。
- `reml run --engine mir` と `reml_frontend` の起動を高速化しました。標準ライブラリ契約を呼び出しごとに組み立て直していたのをやめ、`hello` の起動が約 390 ms から約 35 ms になりました（出力は変わりません）。言語サーバーの試験も同様に短くなります。
- trait の実装で `&self`、`Self`、`Self.Item` を trait と同じように書くと `typeclass.impl.signature_mismatch` で拒否されていたのを直しました。同じ診断の「実際」の署名に関数本体が混ざらないようにしました。
- `&self` のメソッドを、値からそのまま `x.show()` や `P.show(x)` の形で呼べるようにしました（`int`・`string`・直和型・レコード・総称 impl・型引数経由）。AOT で総称型の借用引数を解決できなかった不具合と、impl 内で関連型を `Item` と書けなかった不具合も直しました。
