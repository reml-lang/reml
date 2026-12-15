# std.text / std.text.unicode サンプル

旧 `docs/spec/3-3-core-text-unicode.md` の §9「使用例」を `text_unicode.reml` にまとめています。生のバイト列には `bytes`、所有する UTF-8 文字列には `string`、借用ビューには `&string` を使います。書記素列、文字列ビルダー、ストリーミング復号の現在の実行例は [書籍 V07 の教材](../../../../../docs/books/programming/volumes/V07-unicode-text.md) で確認できます。

## ファイル構成

| パス | 内容 |
| --- | --- |
| `text_unicode.reml` | `Token` 列挙体と `normalize_identifier` / `emoji_token` / `doc_comment` / `unicode_pipeline` / `sample_decode` を含むサンプル本体。 |
| `expected/text_unicode.tokens.golden` | `unicode_pipeline()` が返す `Token` 列の期待値（`Identifier`/`Number`/`Emoji`/`DocComment`）。 |
| `expected/text_unicode.grapheme_stats.golden` | `log_grapheme_stats` のメタデータ例。監査ログ (`text.grapheme_stats`) が含むキーを把握するためのゴールデン。 |
| `expected/text_unicode.stream_decode.golden` | `runtime/examples/io/text_stream_decode.rs` を `tests/data/unicode/streaming/sample_input.txt` で実行した結果。BOM 処理と `InvalidSequenceStrategy::Replace` の挙動を把握できる。 |

## 実行とゴールデン更新

1. `text_unicode.reml` の出力確認（Phase 3 以降の `reml` CLI を想定）:

```sh
cargo run --bin reml -- libraries/std/text/tests/examples/text_unicode.reml > /tmp/core-text.tokens
diff -u libraries/std/text/tests/examples/expected/text_unicode.tokens.golden /tmp/core-text.tokens
```

2. Grapheme 監査ログの再取得:

```sh
scripts/collect-text-grapheme-stats.sh --input /tmp/core-text.tokens \
  | tee libraries/std/text/tests/examples/expected/text_unicode.grapheme_stats.golden
```

3. ストリーミング decode 例（Rust runtime の PoC バイナリを利用）:

```sh
cargo run --manifest-path runtime/Cargo.toml --bin text_stream_decode \
  -- --input tests/data/unicode/streaming/sample_input.txt \
  --output libraries/std/text/tests/examples/expected/text_unicode.stream_decode.golden
```

期待値は `libraries/std/text/tests/examples/expected/` にあります。更新時は対象の作例と期待値を合わせて確認してください。

## 関連ドキュメント

- [2-1-3 `std.text`](../../reference.md)（三層モデル・text I/O・高度章への入口）
- [2-1-4 `std.text.unicode`](../../reference.md)（正規化・書記素・Unicode エラー）
- [Unicode 試験データの更新手順](../../../../../tests/data/unicode/README.md)
- [Remlプログラミング V07](../../../../../docs/books/programming/volumes/V07-unicode-text.md)（文字列の正規化とストリーミング復号）
