# runtime/core

`reml_runtime` と `reml_runtime_ffi` が共有する、native linkを持たない値・algorithmのownerです。Capability、collections、config、data、prelude collector/iterator、監査値を提供します。

runtime固有のC ABI export、native hookの具象接続、C library linkはconsumer側に残します。

```bash
cargo test --manifest-path runtime/core/Cargo.toml
cargo clippy --manifest-path runtime/core/Cargo.toml --all-targets --features 'experimental_migration metrics numeric prelude time' -- -D warnings
```

`native-hooks`は`reml_runtime` consumerがnative symbolを提供する接続featureであり、`runtime-core`単独testでは有効化しません。

## 保守時の担当と追加先

frontendの共有値利用は、既存のruntime再公開と同じ型identityを持つ場合に、このcrateの正準担当を直接参照します。別の型を追加して同じ名前を付けたり、公開runtime pathを廃止したりしません。

| 責務 | 担当 | 状態・依存の境界 |
| --- | --- | --- |
| 監査値・診断値・Stage判定 | [audit](src/audit.rs)、[ensure](src/ensure.rs)、[stage](src/stage.rs) | Envelope/診断/Stageの型と純粋な組立て・判定を利用する。実際の監査出力やhost計測を値の利用だけに混ぜない |
| Capabilityの記述子・契約値 | [descriptor](src/capability/descriptor.rs)、[contract](src/capability/contract.rs) | metadata/security/要求集合を同じ型で受け渡す。値の利用のためにsingleton registryを取得しない |
| Capabilityの検証接続 | [capability_gate](src/capability_gate.rs)、[registry](src/capability/registry.rs) | Gateはconsumerの検証を借用する契約。既存registryはsingleton・登録表・監査履歴・manifest/出力への接続を含むため、descriptorの純粋処理と区別する |
| Configの公開面と値 | [config facade](src/config/facade.rs)、[compat](src/config/compat.rs)、[collection_diff](src/config/collection_diff.rs)、[manifest](src/config/manifest_bridge.rs) | facadeの再公開と実担当を読み分ける。Manifest値の利用と、既存load/validate・path/ファイル操作を区別し、host adapterを一括して移さない |
| collection・schemaの共有処理 | [collections](../../libraries/std/collections/src/mod.rs)、[data schema](src/data/schema.rs) | 既存collectionとschemaの型・差分・変換を利用する。runtime固有の計測adapterやNative carrierを追加しない |
| collector・iterator | [prelude](../../libraries/std/prelude/src/mod.rs)、[collectors](../../libraries/std/prelude/src/collectors/mod.rs)、[iter](../../libraries/std/prelude/src/iter/mod.rs) | 既存値/algorithmと、consumerから渡す検証接続を使い、callback・cleanup・計数の順序を保つ |
| metricsのStage検査 | [metrics_stage](src/metrics_stage.rs) | 既存metrics feature内のguardを使い、CapabilityGateを介する検証と実際のmetrics送出を区別する |
| Text監査metadataの受渡し | [text_audit](src/text_audit.rs) | 既存thread-localキューのpush/take/drainを担当する。純粋な値型として扱わず、takeによる合流・消費とcleanupを保つ |

このcrateの共有契約からruntime・runtime FFI・frontend・backendの実装への通常/build依存を追加しません。`cargo xtask structure-check` はこの四方向を拒否し、dev依存は区別します。共有処理のためにcompilerやengine本体を取り込まず、Native hookは既存のconsumer接続を使います。

`default` featureは空、`numeric`は`metrics`を有効化します。`native-hooks`を必要とする接続は、symbolを提供するruntime consumerで確認します。registryのresetや監査状態を使う試験では元の直列化・状態復元を保ちます。検証済みの十局所責務（parser/APIのRunConfig同型参照を含む）と残る計測・効果・host連携の担当/再検討条件は [CMR実行台帳とS02終了レビュー（移行元の記録）](../../docs/migration/README.md#過去の記録を調べる) を参照してください。S02は終了済みです。担当案内だけをS03や計画全体の完了とは扱いません。
