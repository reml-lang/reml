# RDAA-D001: allocation境界

現在の対応範囲は仕様・API 参照資料を優先します。

- 状態: `Approved`
- 決定日時: `2026-09-02 16:32 JST`

`@no_alloc` はReml programの実行によって生じるobservableなdynamic heap allocationを禁止する。heap/GC確保、capacity増加、escapeするclosure environment、runtime/stdlib bridgeの確保、foreign allocator呼出しを対象とする。stack slot、固定長aggregate、コンパイラ・診断実装自身のRust allocationは対象外とする。

判定点は型検査でcall identityを解決した後、最適化・inlining前のtyped MIR生成時とする。最適化で偶然消える確保を許可根拠にしない。分類不能な呼出し・loweringは`Unknown`としてfail-closedにする。

再分類にはallocation source catalogのschema version更新とnegative fixtureを必須とする。
