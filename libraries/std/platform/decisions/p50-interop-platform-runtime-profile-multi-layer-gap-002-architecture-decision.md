# P50 interop-platform runtime-profile multi-layer-gap 002 architecture decision

現在の対応範囲は仕様・API 参照資料を優先します。

日付: 2026-09-12

## 決定

`std.platform.adapter`、`capability`、`close`、`invoke`、`open`、`require`の6 APIは、core `authored_contract()`へ追加せず、独立runtime-profile artifact `reml-profile-platform`が`std.platform` namespaceを有効化する形で実装する。artifact IDは`reml-profile-platform`、初期ABI variantは`reml-profile-platform-0.1-v1`とする。

artifact未解決時はimport/type/valueを安定して拒否する。名前だけのcore stub、`profile.host`の暗黙ロード、OS別providerへのambient fallbackは作らない。C2の成功providerはDarwin arm64 native artifactに限定し、Linux / Windows / Wasm / WASI / JIT / MIRは証拠ができるまでnot-auditedとする。

## 型閉包

専用artifactは次の6型・traitと4 constructorを所有する。

- `std.platform.PlatformHandle`: providerが実装するmarker trait。値はartifact発行のgeneration付きopaque ownerでなければならない。
- `std.platform.PortableAdapter<T>`: source handle型`T`からportable representationを構築できることを示すmarker trait。artifact metadataのwitness IDと実装fingerprintを照合する。
- `std.platform.PlatformError`: operation-generated readonly record `{ code: Str, message: Str }`。利用者によるraw record literal構築は拒否する。
- `std.platform.CapabilityStatus`: `Granted | Denied | Unsupported | Unavailable`のclosed sum。tagは0〜3で固定する。`profile.host.CapabilityStatus`と同じtag語彙を持つが、別artifact identityであり暗黙変換しない。
- `std.platform.PlatformOperation<U>`: operation ID、入出力layout fingerprint、必要capabilityを保持するopaque typed descriptor。
- `std.platform.PlatformRequest<T>`: provider ID、handle type fingerprint、resource limit、必要capabilityを保持するopaque typed descriptor。

`CapabilityId`は`std.system.runtime`の既存identity、`CapabilityInfo`と`AvailabilityError`は`std.errors`の既存identityを再利用する。6型・4 constructorはruntime-profile logical candidate correctionとしてmanifestへ追加するが、core物理surface母数へ算入しない。

## 正準署名と所有権

候補署名の`adapter`は失敗時に唯一ownerを失うため、owner回収型Errへ補正する。request/operation descriptorはimmutableかつ再利用可能なborrowとする。

```reml
fn adapter<T: PlatformHandle, U: PortableAdapter<T>>(handle: T)
  -> Result<U, (T, PlatformError)> !{platform}
fn capability(id: CapabilityId) -> CapabilityStatus !{runtime}
fn close<T: PlatformHandle>(handle: T) -> Result<(), PlatformError> !{platform}
fn invoke<T: PlatformHandle, U>(handle: &mut T, operation: PlatformOperation<U>)
  -> Result<U, PlatformError> !{platform}
fn open<T: PlatformHandle>(request: PlatformRequest<T>)
  -> Result<T, PlatformError> !{platform}
fn require(id: CapabilityId)
  -> Result<CapabilityInfo, AvailabilityError> !{runtime}
```

- `adapter`: input handleは条件付きconsume。成功時にsource ownerをadapter ownerへ移し、失敗時は`Err((handle, error))`で同じownerを戻す。
- `capability`: registry snapshotを読むだけでgrantを作らない。IDはBorrowed。
- `close`: handleを両結果でconsumeし、失敗時もartifact runtimeがcleanup責任を保持する。releaseは一度だけで、active invokeがあればclosingへ遷移し最後のborrow終了後に終端する。
- `invoke`: handleは呼出中だけBorrowedMut、operation descriptorはBorrowed。callback終了、Err、panicの全出口でborrow generationを無効化し、返却`U`は独立ownerにする。
- `open`: requestはBorrowed。capability・provider・limit・type fingerprintをcommit前に検証し、成功時だけ新しいunique handle ownerを発行する。
- `require`: registry descriptorを返すだけでgrantしない。unregistered/denied/unsupportedを`AvailabilityError`へ正規化する。

## versioned artifact ABI

6 valueは`reml_profile_platform_{adapter,capability,close,invoke,open,require}_v1`へ解決する。generic 4操作は通常引数とは別の固定versioned descriptor bundleを受け取る。bundleはtype layout、trait witness ID、artifact package/version/checksum、operation/request fingerprintを含み、欠落・重複・別artifact witness・layout不一致をcall前に拒否する。

handle registryは`open`、`borrowed-mut`、`adapted`、`closing`、`closed`を区別し、generation、active invoke数、release exactly-once gateを保持する。adapter/closeのcommit前検証、invokeの一時borrow、last-drop cleanupを一つのregistryで管理する。

## capabilityとavailability

`capability`と`require`は既存system capability registryのread-only snapshot APIを使用する。profile artifactのロード自体は権限付与ではなく、manifestに宣言されruntimeがgrantしたcapabilityだけを観測できる。近似名、別profile、環境変数、OS既定権限へのfallbackは禁止する。

Darwin arm64 nativeのresolved artifactのみ初期supportedとする。artifact-free frontendは`profile.artifact.required`、ABI不一致は`profile.artifact.abi_mismatch`、capability拒否は既存availability診断、Wasm/WASIは`profile.platform.unsupported_target`へfail-closeする。

## C2必須証拠

- artifact catalog/manifest: 6型・4 constructor・6 value、package/version/checksum、core非混入。
- frontend/backend: artifact activation、qualified identity、generic descriptor/witness bundle、6 versioned symbol。
- runtime: open/adapt/invoke/close状態機械、失敗時owner回収、mutable borrow全出口無効化、release exactly-once。
- capability: query/requireがgrantを生成せず、missing/denied/unsupportedを安定分類する。
- execution: artifact-free rejection、Darwin arm64 resolved artifact AOT、negative lifecycle、Wasm/WASIおよび未監査targetの非昇格。
