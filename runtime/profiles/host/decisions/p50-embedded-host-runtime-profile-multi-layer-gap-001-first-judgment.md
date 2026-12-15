# P50 embedded-host runtime-profile multi-layer-gap 001 初回判断

現在の対応範囲は仕様・API 参照資料を優先します。

## 結論

`profile.host.capability`の7 APIとevent loop生成APIを実装reopenする。選定時の`profile.host.event.loop`は`loop`予約語との衝突でソースから到達不能なため、API ID `IAPI-BB9F9C2B32CA`を維持した凍結後補正で`profile.host.event.create_loop`とする。8 APIは`DEC-EMBEDDED-HOST-001`でruntime-profile配置、有限limit、typed failure、非ambient authorityを選定済みだが、C0時点では物理surfaceがなく、全ownerが未割当である。

## C1で固定する境界

- `docs/spec/1-6-execution-modes.md`をruntime-profile公開契約の仕様ownerとして拡張し、通常のexecution profileとhost provider profileを混同しない。
- `CapabilityManifest`は純粋な`manifest` / `require`で構築し、`instantiate`だけがhost authorityを取得する。implicit grantとsilent fallbackは禁止する。
- `Host`、`CapabilityGrant`、`EventLoop`はopaque resourceとして扱い、shutdown、revoke、後続event終端へ一意なlifecycleを接続する。cleanup failureを成功へ丸めない。
- denied、unsupported、unavailable、quota、timeout、host failureを`HostError`で識別できるようにし、有限default limitを保持する。
- frontend面は解決済みruntime-profile artifactからだけ有効化し、portable `std.*` registryやWASI importabilityへ暗黙投影しない。
- `compiler/contracts/src/wasi_capability.rs`のWASI import grant検証は参考実装であり、profile host providerを代替するものとして再利用しない。

## 型とslice境界

C1は8 APIが参照する`CapabilityManifest`、`Host`、`HostError`、`HostErrorKind`、`CapabilityStatus`、`CapabilityGrant`、`EventLoopOptions`、`EventLoop`の型意味論、構築権限、ABI/lifecycleを同時に閉じる。limitは重複型を新設せず既存`ResourceLimitSet`を参照する。ただし`event.post/receive/resume/suspend/terminate`と`profile.web.*`の関数実装は後続sliceに残す。

## 証拠境界

初期provider laneはnative上の決定的in-process fixtureとし、実OS権限をambientに取得しない。C2ではmanifest→require→instantiate→query/request→revoke→shutdownとbounded event loopのsuccess/failure/lifecycleを確認する。JIT、MIR interpreter、Wasmおよび未実行OSはnot-auditedを維持する。

## 次

C1で仕様、contract/type closure、artifact activation、backend/runtime providerを実装する。
