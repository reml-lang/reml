# P50 service lifecycle runtime-profile multi-layer-gap 003 architecture decision

現在の対応範囲は仕様・API 参照資料を優先します。

判定: **APPROVED FOR C3**。supervisor後半6 APIを既存`reml-profile-service@0.1.x` / `reml-profile-service-0.1-v1`へ互換追補した。core物理surfaceやambient fallbackは追加しない。

## 契約

- `supervisor`は暗黙defaultを廃止し、有限上限を持つ`SupervisorOptions`を必須化して`Result<Supervisor, SupervisorError>`を返す。
- `status`は正常な状態とstale/cross-supervisor IDを混同しない`Result<ChildStatus, SupervisorError>`へ補正する。
- `ChildId`はsupervisor identity、slot、generationをproviderだけが生成するnominal carrierである。停止済みslotの再利用時にgenerationを進め、旧IDを`InvalidChild`へ閉じる。
- `RestartStrategy`は`std.concurrency`の検証済み型を再利用する。`restart`は旧`ChildSpec`とstrategyをconsumeし、新specを唯一のclosure ownerにする。
- `start_child`はclosureを高々一度呼び、成功した`Worker` ownerをbounded registryへ移す。`stop_child`は期限超過時に状態を変更せず、成功時だけ`Stopping`から`Stopped`へ進める。
- `shutdown`はSupervisorをconsumeし、active childを一度だけ終端化して有限`SupervisorReport`を返す。

## 実装と証拠

- contract artifact: 27 types / 22 values / 22 versioned ABI routes。
- frontend: 6完全署名、明示options、typed status、artifact-only activationを検証。
- backend: 22 direct-native symbolとprofile release ownerを解決。
- runtime: generation再利用、cross-supervisor/stale拒否、deadline state preservation、terminal stop/shutdown、owner balanceを検証。
- Darwin arm64: 22 wrapper AOT consumerと独立C fixtureがlink/executeをPASS。
- Wasm/WASIは`profile.service.unsupported_target`、Linux/Windows/JIT/interpreterはnot-auditedを維持する。

次はclosure evidence v2と正式G0〜G11を実行し、ledger、queue、handoffを同期する。
