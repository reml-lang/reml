# backend

Reml のバックエンド実装を置く領域です。現在は `llvm/` にRust LLVMバックエンドがあり、LLVM IR生成、TargetMachine/型・ABI変換、検証、object/link接続を担います。実行方式は [ドライバー](../driver/README.md) が選択し、[実行エンジン](../execution/README.md) がプロセスとタイムアウトを管理します。

## ディレクトリ
- [wasm](wasm/README.md) は WIT と Core モジュールを Wasm コンポーネントへ変換します。
- [MLIR 変換](llvm/src/integration/mlir.rs) は検査済み MIR から LLVM に渡す MLIR を構築します。
- `llvm/`: `reml-llvm-backend` クレート。コード生成や検証、ランタイムリンクの基盤を実装。

## ビルド/テスト
```
cargo build --manifest-path compiler/backend/llvm/Cargo.toml
cargo test --manifest-path compiler/backend/llvm/Cargo.toml
```

必要に応じて以下の環境変数を利用します。
- `REML_LLVM_TARGET`（例: `x86_64-apple-darwin` / `aarch64-apple-darwin`）
- `REML_BACKEND_VERIFY=1`（`opt -verify` 連携ログを有効化）

## macOS の LLVM セットアップ（概要）
LLVM 19.1.x と Xcode SDK の設定、および runtime を含むビルド・実行は
[macOS ローカル手順](../README.ja.md#macos-ローカルapple-silicon)を参照してください。

## 保守時の担当と追加先

公開型と再公開は [llvm/src/lib.rs](llvm/src/lib.rs) に残します。個別操作を公開入口へ戻さず、次の担当へ追加してください。

| 責務 | 担当 | 追加時の境界 |
| --- | --- | --- |
| IRの型・表示 | [codegen/ir.rs](llvm/src/codegen/ir.rs) | 同じ公開型を使い、MIR読込みやSSA生成を持ち込まない |
| builtin lowering | [codegen/builtin/](llvm/src/codegen/builtin/) | familyへ操作を追加し、arity拒否・引数評価・所有権移譲・cleanupの順序を維持する |
| 式・inline値のlowering | [codegen/value/](llvm/src/codegen/value/)・[codegen/inline_value/](llvm/src/codegen/inline_value/) | codegen側のSSA・scope・allocation状態を必要な範囲だけ借用する |
| MIR読込み・事前検査・変換 | [integration/](llvm/src/integration/) | reader、各preflight、conversionを分け、[integration.rs](llvm/src/integration.rs) が順序を統括する |
| snapshotと表示用診断 | [snapshot](llvm/src/integration/snapshot.rs)・[semantic_diagnostics](llvm/src/integration/semantic_diagnostics.rs) | 検査済み入力を借用し、読込み・loweringの状態を複製しない |

LLVMのIR/SSA状態はcodegen側に保持します。表示担当からreaderやhost processを呼ぶ逆依存、backendからfrontendのparser/type checkerを呼ぶ依存は追加しません。MIR の保存形式と証明の検査条件は [MIR](../mir/README.md) を正本とし、変換の都合で受理条件を変更しません。

新しい操作の試験は該当familyの既存試験と公開boundary試験へ追加し、正常結果だけでなくarity拒否・cleanupも確認します。

`cargo xtask structure-check` は上記入口の存在と、builtin・value・inline_value・integration配下のsource取込みを検査します。crate内の担当を参照する`#[path]`は許可し、crate外のRust本体の取込みと`include!`は拒否します。行数による一律の上限は設けません。

同じ検査はbackendの通常依存・build依存からfrontendを参照する逆依存も拒否します。dev依存は本番依存と区別します。

API名のsource監査は`codegen.rs`と`codegen/`配下の本番担当を走査します。`tests/`と`*_tests.rs`はrouteの根拠に含めません。新しいloweringを分割先へ追加しても、監査の名前・file・lineがその担当を指すことを確認してください。
