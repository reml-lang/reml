# MLIR 実験経路の対応範囲

現在の対応範囲は仕様・API 参照資料を優先します。

2026-12-15 JST。対象は macOS arm64、GNU/Linux x86-64 のネイティブ AOT と LLVM／MLIR 19 系。[比較器](../../../../dev/xtask/mlir/README.md)の `public` が通常の入力、`abi` と `extended` がモジュール・外部関数・タスク・効果の境界を扱う。`general` は一般例、`reject` は静的検査と未対応の境界を扱う。対応拡大の実行記録を参照。[変換の入口](../src/integration/mlir.rs) · [診断試験](../tests/backend_cli.rs)

| 項目 | 現在の範囲と制限 | 代表例 |
| --- | --- | --- |
| モジュールと関数 | 引数なしの `fn main() -> i64`。同じ型付き MIR に解決された別モジュールを含む同期関数を直接呼び出す。モジュール変数、可変長引数、未解決の辞書や効果は拒否する。 | `branch_call`、`abi/modules` |
| 公開 ABI | `main` 以外の安全な公開関数。引数・結果は `i32`、`u32`、`i64`、`u64`、`f64`。結果には `()` も使える。公開名の変換規則を共有し、予約名と変換後の衝突を拒否する。所有値を含む公開署名と別コンパイルは対象外。 | `abi/public_values`、`abi/mixed`、`reject/public_text` |
| 外部呼び出し | `extern "C"` を共有処理で事前検査し、`unsafe` 内から0〜2引数で呼び出す。32・64ビットの符号付き・符号なし整数と `f64` が対象。結果の `()` は C の `void`。可変長・構造体・ポインタは対象外。 | `abi/foreign`、`abi/scalars`、`abi/cancel` |
| 関数値 | 同一モジュール内の `(i64) -> i64` の関数引数、関数値を返す関数、間接呼び出し。同期ラムダは不変の `i64` と文字列を捕捉できる。可変束縛・借用の捕捉や別の署名は対象外。 | `abi/closures`、`abi/capture_text`、`abi/capture_panic` |
| タスク | `spawn async` は捕捉なしまたは不変の `i64` を捕捉する引数なしの本体。結果は `Task<i64>`。間接呼び出し、`Task.cancel` の `None` と `Some(Str)`、`join` の成功値、`AsyncErrorKind.Cancelled` とメッセージの分解。任意の非同期関数や文字列の捕捉は対象外。 | `abi/task_capture`、`abi/cancel`、`abi/cancel_reason` |
| 効果ハンドラ | `--experimental-effects` が必要。単位値または `i64` の操作を字句的に解決し、最も内側の対応するハンドラを使う。操作節は末尾の単一の `resume`、本体・再開値・戻り節は `i64`。再開後の式と `defer` を実行する。継続の保存・非末尾再開は対象外。複数回の再開は言語上のエラー。 | `abi/handler`、`abi/resume`、`abi/nested`、`abi/nested_panic` |
| デバッグ情報 | `--profile debug` で MIR の関数・式からソースの行番号表を作る。生成部分は `<reml>` の行0。局所変数の型・位置は未対応。 | `abi/modules`、`abi/mixed`、`abi/capture_panic` |
| 単位型 | 非公開関数の `-> ()`、通常完了、`return ()`、後始末中の巻き戻し。非公開関数は MLIR の結果なしの呼び出し。公開 Reml 関数では `ptr null` を返す。単位型の引数は範囲外。 | `unit_update`、`unit_early`、`unit_panic` |
| 整数・真偽値 | 固定幅の符号付き・符号なし整数、比較、検査付き加減乗除と剰余。ゼロ除数・オーバーフローで後続式を実行しない。明示変換では整数の範囲と Unicode スカラ値を検査する。 | `integer_values`、`sub_mul_values`、`div_rem_values` |
| 浮動小数点と文字 | 非公開関数の `f32`・`f64`、四則演算、負号、比較、`std.math.round_to`、固定幅整数・浮動小数点・真偽値の間と整数・文字間の明示変換。変換に失敗すると `E7101`〜`E7103`。 | `number_ieee`、`number_cast`、`number_round`、`number_surrogate` |
| 文字列 | `Str` の束縛・更新、非公開関数での受け渡し、連結、UTF-8 バイト列の等値比較、結果を捨てる `std.io.println`。 | `text_loop`、`text_unicode`、`text_return`、`text_panic` |
| 反復 | `while`、`while let`、`loop`、範囲とコレクションの `for`、値付きの `break`、`continue`、早期 `return`。閉区間は最大値終端を含む。 | `while_let_control`、`inclusive_range`、`loop_defer` |
| 配列と借用 | 固定長配列と整数の借用スライス。呼び出し中の読み書きは借用元に反映する。借用スライスを所有戻り値にはできない。添字を一度評価し、範囲外で panic する。 | `borrowed_slice_transform`、`index_panic`、`slice_bounds` |
| コレクション | `List`、`Buffer`、`Iter` の走査。列は `List.to_iter`、`Iter.empty`、`Iter.once` が対象。所有要素とカーソルを退出時に解放し、外側の後始末へ移る前に走査用の借用を解く。 | `null_element`、`list_elements`、`buffer_borrow_released` |
| 分解・伝播 | 型引数のある ADT、レコード・タプル・配列・List のペイロード、`Option` と `Result` の `try`。必要な参照を後始末まで保持する。 | `loop_match_list_adt`、`nested_empty_head`、`loop_try_result`、`loop_try_option` |
| 失敗と出力 | 文字列リテラルの `panic`、登録済み `defer` の逆順実行、主診断と後始末の失敗。動的な panic メッセージは対象外。 | `loop_panic_defer` |

未対応の入力を明示指定した場合は `backend.mlir` の診断で停止する。ツール欠落と版不一致も別々に検査する。対象の追加時には実行例、失敗時の仕様、所有権の扱い、対象上の実行結果を一緒に更新する。公開 CLI では両方の MLIR パス列でループの取消しを確認する。検査の共有は比較実験用に限る。

## 対象別の確認範囲

- macOS arm64 と GNU/Linux x86-64 の両方で、配布配置の公開 CLI から通常72本、一般4本、境界17本を三条件で実行し、各279実行を照合した。Linux では直接 LLVM での Buffer 操作の対象判定を修正し、該当2本を両 OS・三条件で再実行した。
- Linux 用の Rust バイナリは Mac でクロスビルドした。Ubuntu 24.04 の QEMU ゲスト内で Reml ソースから生成、リンク、実行までを確認した。ゲストでの時間は性能比較に含めない。今回の実行記録と [比較手順](../../../../dev/xtask/mlir/README.md)を参照。
- ほかの OS・CPU、Wasm、JIT は MLIR の対象外。直接 LLVM や他バックエンドの対応環境は従来どおり。M1〜M8 時点の証跡を参照。
