# libraries/std/parse の設計判断

比較時の記録から、この領域の判断と理由を収録しています。現在の規則と対応範囲は仕様・API 参照資料を優先します。

## N32 パーサーの性能目標と測定条件

2026-12-03 JST 採用。性能はパーサー単体とCLI全体の両方を測る。単体の測定は入力を読み込んだ時点から、字句・構文解析と、構文木や構文診断など所定の結果の生成までを対象とする。Remlソースと `std.parse` で扱うDSLには、それぞれ代表的な入力を用意する。CLIは `reml check` の起動から終了までの実時間と、プロセス全体のピーク常駐メモリを報告する。CLIの初回実行とキャッシュを使う再実行は、別の測定条件として記録する。 [現行の性能目標](../../../../docs/reference/project/project-purpose.md#11-実用に耐える性能) [TypeScriptの性能診断](https://github.com/microsoft/TypeScript/wiki/Performance#extendeddiagnostics) [Rustコンパイラのベンチマーク](https://rustc-dev-guide.rust-lang.org/profiling/with-rustc-perf.html) [Goのベンチマーク](https://pkg.go.dev/testing#B.Loop)

入力サイズの2倍という目標はパーサー単体の追加ピークメモリに適用する。入力の読み込みを終えた解析開始時の常駐メモリを基準に、解析区間のピークとの差を測る。同じ構造の入力を複数のサイズにして測定し、入力を増やすと解析時間がおおむね比例して増えるかを確認する。反復回数とともに実時間の中央値、95パーセンタイルを報告する。 [現行の性能評価](../../../../docs/reference/project/project-purpose.md#31-性能面での評価) [rustc-perfの測定項目](https://github.com/rust-lang/rustc-perf/blob/main/collector/README.md)

性能回帰は、同じ環境・入力・測定範囲でのRemlの基準版との比較で判定する。ANTLRなどとの比較は、同じ文法と入力を使い、構文木やエラー診断などの出力条件を揃えた場合の参考値とする。仕様や測定手順への反映時には、使用したビルド、入力サイズ、対象処理、計測開始点、キャッシュ条件、反復回数を記録し、基準版と比較できる形にする。

## N57 全消費の既定と部分解析

2026-12-03 JST 採用。`std.parse.run` の既定を全消費にする。`parse_all` は全消費を明示する入口とし、余剰入力があればどちらも最初の未消費位置を示す診断付きの失敗を返す。文法が末尾の空白やコメントを許す場合は、それらも文法に従って消費した上で成功する。 [変更前の実行設定](../reference.md#7-実行設定) [ランナーAPI](../reference.md#83-ランナー-api)

入力の先頭だけを読む場合は `parse_prefix` または `run_partial` を選び、成功時は解析値と残りの入力を受け取る。例えば `"x"` に一致するパーサーに `"xy"` を渡すと、既定の `run` と `parse_all` は `"y"` の位置で失敗し、部分解析の入口は `"x"` と残りの `"y"` を返す。初回リリース前に、既定の `run` による部分解析を使っていた箇所を、残りを返す入口へ移す。入力全体を検査する利用例では `parse_all` を案内する。 C66のランナー実測 [Pythonのraw_decode](https://docs.python.org/3/library/json.html#json.JSONDecoder.raw_decode) [nomの戻り値](https://docs.rs/nom/latest/nom/index.html) 実施項目と検証

## N64 符号なし64ビット整数の文字列変換

2026-12-03 JST 採用。`std.parse.parse_u64(text: Str, radix: Int)` の戻り値を `Result<UInt, StringError>` とし、`0` から `18,446,744,073,709,551,615` までを受理する。`UInt` は `UInt64` と同じ型であり、符号なし64ビット整数の全範囲を保持できる。基数は2〜36から明示し、入力全体を変換する。負号、無効な基数や桁、`UInt` の範囲超過では `Err(StringError)` を返し、診断で理由を示す。 [変更前の変換仕様](../reference.md#92-literal変換helper) 符号付き上限での実測 [Rustの符号なし整数変換](https://doc.rust-lang.org/std/primitive.u64.html#method.from_str_radix) [GoのParseUint](https://pkg.go.dev/strconv#ParseUint) [KotlinのtoULongOrNull](https://kotlinlang.org/api/core/kotlin-stdlib/kotlin.text/to-u-long-or-null.html)

初回リリース前に `parse_u64` の公開署名をこの契約へ揃える。非負の値を `Int` として使う既存の呼び出しは、`parse_u64` の成功値を `base.intrinsics.convert.try_into` で範囲検査してから渡す。例えば10進の `9223372036854775808` は `UInt` として読み取れ、続く `Int` への変換で `Err(OutOfRange)` になる。文字列の解析と用途に応じた値域検査を分けることで、それぞれの失敗を呼び出し元で処理できる。 D07の設計判断 [検査付き数値変換](../../../base/intrinsics/reference.md#数値型の変換) 移行と検証
