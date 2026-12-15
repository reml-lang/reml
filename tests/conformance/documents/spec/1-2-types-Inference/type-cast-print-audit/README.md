# 型キャスト / 文字列化 / 標準出力 監査サンプル

`docs/spec/1-2-types-Inference.md` の `as` キャスト記述と、`libraries/std/text/reference.md` /
`docs/spec/1-1-syntax.md` に現れる文字列化・標準出力の representative を実測するための監査用サンプル群。

- `frontend-failure/`
  - syntax / typecheck 段階で止まる仕様差分ケース
- `frontend-success/`
  - parser / typecheck / MIR 生成の representative を固定するケース
- `fixed-pipeline-success/`
  - `reml_frontend -> reml_backend -> llc -> clang(lld) -> run` まで通るケース
- `fixed-pipeline-runtime-panic/`
  - frontend では受理されるが、仕様どおり fixed pipeline 実行時に panic するケース

2026-04-20 の current truth は次のとおり。

- 仕様書にある `as` 数値キャストが current frontend で構文として受理されるか
- 許可された `as` キャストが fixed pipeline で整数・真偽値・文字・浮動小数の代表ケースまで実行できるか
- `println(Str)` が fixed pipeline で標準出力に文字列をそのまま出せるか
- 文字列リテラル中の `{name}` / `{expr}` が frontend で補間式として受理されるか
- `format("...", args...)` が frontend で placeholder と引数型を静的検査できるか
- `.to_string()` が fixed pipeline で整数の文字列化として使えるか
- `format(...)` と文字列補間が fixed pipeline 実行まで通るか

固定パイプライン側では少なくとも次を success witness とする。

- `int_to_i64.reml`
- `int_to_u64_positive.reml`
- `bool_to_int.reml`
- `char_to_u32.reml`
- `float_to_i64.reml`
- `interpolated_string_basic.reml`
- `interpolated_string_expr.reml`
- `interpolated_string_escape_brace.reml`
- `format_basic.reml`
- `format_hex.reml`
- `format_width_precision.reml`
- `println_brace_literal.reml`
- `to_string_int.reml`

failure witness は引き続き frontend 段で止まることを確認する。

- `string_to_int.reml`
- `record_to_int.reml`
- `unit_to_bool.reml`
- `bytes_to_char.reml`
- `format_arg_mismatch.reml`
- `format_invalid_specifier.reml`
- `format_non_literal_template.reml`
- `format_type_mismatch.reml`

runtime panic witness は fixed pipeline 実行時に `panic(E7101/E7102/E7103)` を観測する。

- `negative_int_to_u8.reml`
- `large_int_to_i8.reml`
- `nan_to_i64.reml`
- `large_int_to_char.reml`
- `surrogate_to_char.reml`
