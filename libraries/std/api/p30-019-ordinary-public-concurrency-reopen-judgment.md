# P30-019 ordinary public concurrency corrective reopen judgment

## 判定

`std.concurrency.task.join_task`と`std.concurrency.task.with_task_scope`を互換sourceではなく正準の通常公開APIとして維持する。論理候補`task.join`と`task.scope`へのforwarder追加は行わず、P30で作られた2本のcompatibility edgeをC1で撤回するcorrective reopenとする。

この訂正は既存公開面を削除しない。`join`は言語の予約済み並行式で通常のmodule member名に使わないという現行仕様を守り、`with_task_scope`はcallback期間だけ有効な`TaskScope`とscope離脱時のchild終端処理を名前に保持する。

## P30で固定する境界

- `join_task<T>(Task<T>) -> Result<T, AsyncError>`を正準module memberとし、予約構文`join task`のloweringとは分離する。
- `with_task_scope<T>(fn(&TaskScope) -> Result<T, AsyncError>) -> Result<T, AsyncError>`を正準structured-concurrency入口とする。
- `task.join`と`task.scope`は物理surfaceへ追加せず、logical-only候補を不採用へ訂正する。
- `join_task`のLLVM availability gapは名称移行で隠さない。typed providerを実装するまでfail-closedを維持し、MIRのsingle-consume・double-join拒否を証拠化する。
- `with_task_scope`は既存custom LLVMとMIRのscope enter/leave、normal/error時のchild終端規則を保持する。
- prelude再exportは追加しない。既存2 APIの削除・deprecationも行わない。

## reopen条件

- 言語文法が通常のmodule memberとして`join`を許可する。
- `scope`に`with_task_scope`と区別できる正式なsignature・lifetime意味論が仕様化される。
- Taskのsingle-consume規則、TaskScopeのcallback borrow、scope離脱時のchild終端規則を変更する。
- `join_task`のtyped LLVM/native providerが追加される。
