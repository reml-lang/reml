# native/unstable サンプル

このディレクトリは旧 Phase 4 の履歴的研究プロトタイプです。現行のsupported sampleや回帰試験には使いません。

## 方針
- この配下のコードはcurrent仕様へ自動追従させず、履歴説明として保持します。
- 現行実装はcompiler feature、matching `@unstable`、unsafe、`!{native}`、target cfg、Capability grantをすべて検査します。
- 実行可能な例は`../asm/`と`../llvm_ir/`、negative例は`../compile_fail/`を参照します。

## サンプル
- `inline-asm-prototype.reml`: 旧構文検討時の素振り用（実行対象外）
