# P50 embedded-host runtime-profile multi-layer-gap 003 初回判断

現在の対応範囲は仕様・API 参照資料を優先します。

## 結論

5 APIは`reml-profile-web`の後続面として実装reopenする。`fetch`と`storage`は解決済みartifactが供給する明示providerだけを使用し、ambient browser、network、永続storage authorityを取得しない。初期native providerは決定的なin-process fixtureとし、実networkやブラウザAPIへsilent fallbackしない。

`parse_url`はprofile独自URL型を作らず、既存`std.net.Url`／`UrlError` carrierへ接続する。`store`／`load`は`StructuredClone`と有限clone budgetを再利用し、namespace isolation、失敗原子性、stale/cross-provider handle拒否を保証する。`fetch`のresponse bodyは前sliceで閉じた`WebResponse`から`AsyncStream<Bytes>`へのone-shot transferを維持する。

## C1入口条件

- `WebRequest`と`FetchOptions`を有限値record、`WebStorage`をprovider-owned opaque resourceとしてshape・ownership・constructor権限を閉じる。
- `Url`、`UrlError`、`Cancellation`、`Deadline`、`Bytes`、`Map`、`Option`、`StructuredClone`、`WebResponse`、`WebError`の既存ownerを再利用し、profile側へ同名型を複製しない。
- fetch body byte、deadline、cancellationと、storage namespace/key/value/entry/total-byte上限を有限化し、上限超過・取消・未対応・provider failureをtyped failureへ投影する。
- `reml-profile-web`未解決consumerと別provider由来`WebStorage`をfail-closedにし、host profile解決だけでweb面を公開しない。
- 現行frontendでは既定引数を自動導入しないため、C1/C2のReml fixtureは`FetchOptions`と`Option<Url>`を明示する。
- frontend、direct runtime、macOS arm64 LLVM AOTをsupported候補とし、Linux/Windows/Wasm/JIT/MIRは実行証拠が得られるまでnot-auditedを維持する。
