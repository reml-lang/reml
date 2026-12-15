# P50 embedded-host runtime-profile multi-layer-gap 002 初回判断

現在の対応範囲は仕様・API 参照資料を優先します。

## 結論

8 APIは実装reopenする。ただし`profile.host.event.*` 5 APIは既存`reml-profile-host` artifactの追加面、`profile.web.*` 3 APIは独立`reml-profile-web` artifactの面として実装し、artifact identityとauthorityを混同しない。

event providerは有限queue・有限stepを維持し、receive cancellation、suspend tokenの一回性、terminate後の利用拒否をtyped `HostError`へ投影する。web providerはambient browser authorityを取得せず、明示profile内のabort、body所有権、structured clone limitだけを扱う。`fetch/load/storage/store`は後続sliceに残す。

## C1入口条件

- `HostMessage`と`StructuredClone`のtrait identity、`SuspendToken`、`AbortController`、`WebResponse`、`CloneLimits`、`WebError`のshape・constructor権限・lifecycleを閉じる。
- 既存`Cancellation`、`Deadline`、`AsyncStream<Bytes>`との所有権境界を再利用し、profile独自の同名型を作らない。
- `reml-profile-host`だけを解決した利用者へ`profile.web`を露出せず、逆方向も同様に拒否する。
- macOS arm64の決定的fixtureをsupportedとし、Linux/Windows/Wasm/JIT/MIRは実行証拠が得られるまでnot-auditedを維持する。
