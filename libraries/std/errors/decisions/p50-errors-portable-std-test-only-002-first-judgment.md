# P50 errors portable-std test-only 002 初回判断

現在の対応範囲は仕様・API 参照資料を優先します。

判断日: 2026-09-11  
状態: C0〜C3完了 / formal closure PASS

対象は`std.errors.diagnostic.with_domain`、`with_severity`、`with_span`、`std.errors.ensure`、`ensure_not_null`の5 APIである。全件に物理surfaceとhandwritten frontend登録はあるが、authoring contractは完全署名を持たず、execution routeもunsupportedである。`with_domain`のP30証拠は公開import境界を閉じたものであり、AOT providerとunique-owner移送の実装完了を意味しない。

3 setterは直前sliceで確定した`DiagnosticBuilder`の一意ownerを消費して新しい唯一ownerを返す。`Span`、`Severity`、`DiagnosticDomain`は正準namespace identityへ解決し、既存の`Diag.*` import失敗を正負例で閉じる。providerは同一raw handleを返してよいが、論理copyや元owner再利用を許さない。

`ensure`と`ensure_not_null`はRust generic helperの存在をAOT supportとみなさない。BoolまたはOption tagをbackendで選択し、成功分岐ではerror thunkを評価せず、失敗分岐で一度だけ評価する。選択された`T`/`E`だけをResultへ移し、非選択payloadとclosure ownerを通常規則で解放する。

C1では完全署名、pure effect、ownership、typed/custom loweringをcontract・frontend・backend/runtimeへ同期する。C2では3 setter連鎖、true/Some short-circuit、false/None単一評価、owner cleanupを一つのDarwin arm64 AOT fixtureで検証し、Wasmと未監査targetを昇格させない。
