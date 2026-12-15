# native サンプル

`std.interop.c.raw` の intrinsic、native hosting API、`inline_asm` / `llvm_ir!` を検証するサンプルを収録します。

`inline_asm` / `llvm_ir!` は Experimental 機能です。LLVM 19 の `opt` / `llc` を用意し、`dev/examples/run_examples.sh --suite native` で、frontend、LLVM事前・事後検証、object生成、link/run、compile-fail診断を一括検証します。LLVM toolchainがない場合はskipせず環境不備として失敗します。

## サブディレクトリ
- `asm/`: Inline ASM の最小サンプル（`@unstable("inline_asm")` の検証用）
- `compile_fail/`: unsafe native構文をfail-closedに拒否する診断サンプル
- `intrinsics/`: `sqrt`/`ctpop` など最小の intrinsic 呼び出し
- `embedding/`: `reml_*` 埋め込み API の最小フローと `abi_mismatch`/`unsupported_target` の検証
- `llvm_ir/`: LLVM IR 直書きの最小サンプル（`@unstable("llvm_ir")` の検証用）
- `unstable/`: 現行構文の根拠にはしない履歴的研究プロトタイプ
