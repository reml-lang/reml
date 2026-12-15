# Reml ランタイム FFI ラッパ crate

このクレートは `runtime/native/include/reml_runtime.h` で定義された C API をRust側から利用し、所有権付きwrapper（`ForeignPtr`）と `AuditEnvelope.metadata.bridge` 連携を提供します。親の`reml_runtime` crateや、その`src/ffi/`（runtime本体が公開するFFI API）とは別のCargo/feature/link境界です。

## 実装の構成

- `ForeignPtr`：`inc_ref`/`dec_ref` を `Clone`/`Drop` で自動化したハンドル。
- `ReMlString`：C 構造体 `{ ptr, i64 }` を `repr(C)` で再現し、UTF-8 変換を補助。
- `BridgeStatus`：`reml_ffi_bridge_record_status` に送るステータス列挙。
- `runtime_panic`/`print_i64_debug`：`panic`/`print_i64` への安全ラッパー。
- `acquire_borrowed_result`/`acquire_transferred_result`：`reml_ffi_*` ブリッジを Rust 側所有権に接続。
- `Span`／`RuntimeString`：ソース位置・所有権情報を伴う文字列ラッパと、`AuditEnvelope.metadata.bridge` を構築するための `BridgeAuditMetadata`。

## bindgen と照合するための手順

1. `bindgen` コマンドが利用可能なことを確認します。
2. リポジトリのルートで [生成スクリプト](../../dev/runtime/generate-runtime-ffi-bindings.sh) を `bash dev/runtime/generate-runtime-ffi-bindings.sh` で実行すると、`runtime/ffi/bindings-bindgen.rs` を出力します。
3. `bindings-bindgen.rs` と `src/lib.rs` の `extern` 宣言を比較し、型やシグネチャの差異をドキュメント化してください（`panic` の FAT pointer など）。

## スモークテスト

feature境界はdefault、`prelude`、`runtime_support`、`link_runtime`、`runtime_support + link_runtime`を個別に確認します。`link_runtime`単独は`runtime/native/build/libreml_runtime.a`を使用し、併用時は親runtimeがarchiveを供給して二重取込みを避けます。

## 監査ログとの連携

`record_bridge_status` は `reml_ffi_bridge_record_status` への直送ですが、`Span`/`RuntimeString` と `BridgeAuditMetadata` を組み合わせたメタデータを `AuditEnvelope.metadata.bridge` に埋める仕組みを補完することで、`audit.log("ffi.call.*")` との整合を取ります。`record_bridge_with_metadata` で `BridgeStatus` を渡して `bridge.status` を記録し、`BridgeAuditMetadata::as_entries()` を通じて `bridge.ownership`/`bridge.span`/`bridge.target` などをテンプレート化できます。ドキュメント更新は `docs/spec/3-6-core-diagnostics-audit.md` を参照してください。
