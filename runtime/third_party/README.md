# 外部パッケージのローカル版

[proc-macro-crate 3.4.0](proc_macro_crate/Cargo.toml) は [上流](https://github.com/bkchr/proc-macro-crate) のローカル変更版です。[実装](proc_macro_crate/src/lib.rs) では、Cargo マニフェストを読み取るライブラリを `toml_edit` 0.23.2 から `toml` 0.5 に切り替えています。元の利用条件は [MIT](proc_macro_crate/LICENSE-MIT) または [Apache-2.0](proc_macro_crate/LICENSE-APACHE) です。

[ランタイムのロックファイル](../Cargo.lock) にある `borsh-derive` 経由の `proc-macro-crate` は crates.io の 3.4.0 です。このディレクトリへのパス依存やパッチ指定はありません。ローカル版を保管するための移設で、既存の依存の解決先やロックファイルには変更を加えていません。
