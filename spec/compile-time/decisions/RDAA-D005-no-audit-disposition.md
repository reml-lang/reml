# RDAA-D005: `@no_audit` disposition

現在の対応範囲は仕様・API 参照資料を優先します。

- 状態: `Approved`
- 決定日時: `2026-09-02 16:32 JST`

`@no_audit`を全面監査抑止属性として有効化しない。既知Unsupportedとして一告知期間保持し、診断から理由と代替方針を提示した後にregistry撤去を別判断する。

実利用要求が確認された場合の候補名は `@suppress_audit(events = [...])` とし、新規decisionなしには追加しない。導入時もregistryでsuppressibleと分類されたeventだけを許可し、security、capability、unsafe、FFI、認証・権限、sandbox、policy変更と抑止適用eventはmandatoryである。
