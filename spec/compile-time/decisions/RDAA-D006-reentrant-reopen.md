# RDAA-D006: `@reentrant` 再開条件

現在の対応範囲は仕様・API 参照資料を優先します。

- 状態: `Deferred`
- owner: `runtime.effects`
- 決定日時: `2026-09-02 16:32 JST`

本計画では`@reentrant`を有効化しない。再開にはcontinuationのsingle/multi-shot ownership、同時・nested resume、forwarding、cancellation/panic、handler state同期を定義するRFCと、AOT/JIT/interpreter共通carrierが必要である。

前提RFCは Reentrant continuation contract RFC、ownerは `Runtime / Effects WG`、再開Gateは `RDAA-REENTRANT-R1` とする。

最初の必須fixtureはdouble resume、parallel resume race、nested forwarding、cancellation中resumeである。全前提をstress/model testで満たすまで`language.attribute.unsupported`を維持する。再開時にはboolean属性で十分か、構造化`mode`が必要かを再判断する。
