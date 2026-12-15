# compiler/interpreter

`frontend-mir/0.8`をprelinkして実行するtyped MIR interpreterです。parserやtype checkerを再実装せず、`compiler/contracts`のMIR wire contractと`libraries/std/parse/plan`の正準parser planを利用します。

public CLIからの実行入口とengine選択契約は[`compiler/execution/README.md`](../execution/README.md)、言語側の実行モード仕様は[`compiler/execution/reference/execution-modes.md`](../execution/reference/execution-modes.md)を参照してください。

## 内部構成

- `prelink/`: MIR JSON load、schema/target、参照・cycle、execution graph callableの事前検査。
- `value/`: 値の表示・resource sizeとframe/Machine state。
- `eval/`: 評価loop、関数/closure、budget、host、debug、parser、execution graph実行。
- `eval/named_operations/`: 標準操作のfamily別実装。入口だけがoperation計数・event・trace・Capabilityを担当し、値handlerは診断位置とallocatorを借用します。callback/task/stream/host状態が必要な操作は専用handlerへ追加します。
- `eval/resource.rs`: allocationと予算拒否の共通計数。
- `operations/`: 数値・cast・formatと標準API operation、snapshot/test helper。
- `debug/`: pause/resumeとdebug session channel。
- `tests.rs`: 成功・拒否・budget・debug/snapshotを含む単体回帰。

`lib.rs`は公開型とmodule facadeを保持し、interpreterがfrontend parser/type checkerやLLVMへ依存しない方向を維持します。

`cargo xtask structure-check`は`eval/named_operations/`と共通allocatorの入口を確認し、操作handlerによるcrate外の`#[path]`参照と本体の`include!`取込みを拒否します。interpreter内の担当への参照は許可します。値handlerへ新しいhost依存が必要になった場合は、必要な状態を持つ専用handlerに分け、共通の計数・trace・Capability検査を通してください。

```bash
cargo test --manifest-path compiler/interpreter/Cargo.toml
cargo clippy --manifest-path compiler/interpreter/Cargo.toml --all-targets -- -D warnings
```
