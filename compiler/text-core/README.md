# compiler/text-core

構文解析とランタイムが使う文字処理を提供します。[識別子の検査](src/identifier.rs)、[ロケール](src/locale.rs)、[書記素の分割と統計](src/grapheme.rs)、[位置と強調表示](src/span_highlight.rs) は入出力やネイティブリンクを必要としません。

parser、type checker、runtime provider、C ABIはこのcrateへ移しません。

```bash
cargo test --manifest-path compiler/text-core/Cargo.toml
cargo clippy --manifest-path compiler/text-core/Cargo.toml --all-targets -- -D warnings
```

## 保守時の担当と追加先

[UnicodeErrorKindとtag](src/lib.rs) が共有型の正本です。既存七variantと `tag()` の0〜6の対応を保ちます。新しい分類の追加は値契約の変更として別に扱い、保守分割に混ぜません。

| 責務 | 担当 | 接続の条件 |
| --- | --- | --- |
| 失敗理由の共有型・固定tag | [src/lib.rs](src/lib.rs) | I/O・Native link・registry状態を持ち込まず、公開constructorの宣言順と明示tagを維持する |
| frontendの分類と診断詳細 | [lexer](../syntax/src/lexer/mod.rs)、[unicode](../syntax/src/unicode.rs) | 種別はtext-coreを直接参照する。監査の記録はランタイムで行う |
| runtimeの再公開とエラー本体 | [text/error](../../libraries/std/text/src/error.rs)、[text](../../libraries/std/text/src/mod.rs) | `reml_runtime::text::UnicodeErrorKind` は同じ型の再公開。[共通のエラー](src/error.rs)にランタイム側でのみ IoError を付与する |

名前やvariantが同じ別enumをconsumerへ複製せず、再公開pathから渡した値も同一型として扱います。このcrateからruntime・runtime FFI・frontend・backendへの通常/build依存を追加しません。`cargo xtask structure-check` はこの四方向を検査し、dev依存を区別します。

text-coreのtag試験とconsumerの同型・診断境界試験を用途に応じて確認します。Rust enumのメモリlayoutやABI discriminantを `tag()` の戻り値と同一と仮定せず、既存ABI codecはconsumerで維持します。固定した値は `cargo test --locked --manifest-path compiler/text-core/Cargo.toml unicode_error_kind_tags_are_stable` で照合し、依存方向は `cargo xtask structure-check` で確認します。
