# P50 package delivery runtime profile architecture decision

現在の対応範囲は仕様・API 参照資料を優先します。

2026-09-13のC1判断はPASSとする。`profile.package`は`reml-profile-package@0.1.x`を明示解決した場合だけ見えるruntime profileで、ABI variantは`reml-profile-package-0.1-v1`とする。core std、compiler execution cache、runtime config manifestへ暗黙統合しない。

## 型と署名

候補の`Manifest`と`Resolution`はidentity衝突を避けて`PackageManifest`と`PackageResolution`へ正準訂正する。参照されるproduct型14件をすべてprofile artifact側で宣言し、`DownloadedArtifact`、`VerifiedArtifact`、`CachedArtifact`、`PackageTree`、`PackageResolution`、`Lockfile`はpublic constructorを持たないopaque型とする。`ArtifactIdentity`、`ArtifactRef`、`FetchOptions`、`ExtractLimits`、`PackageCache`は明示値であり、特に`fetch`の既定引数は削除する。

完全署名はarchitecture decision JSONを正本とする。重要な訂正は、`fetch`を`!{net, io.async}`、`verify`を`!{io, security}`とし、`verify`が`DownloadedArtifact`を、`store`が`VerifiedArtifact`を所有権ごと消費する点である。`lock`だけがpureである。

## trust stateとtransaction

許可する遷移は`fetch -> DownloadedArtifact -> verify -> VerifiedArtifact -> store -> CachedArtifact -> extract -> PackageTree`だけである。失敗時に後段 capabilityを発行せず、digest、size、signature policyの不一致はfail closedとする。

cache keyは正規化済みSHA-256だけから導出し、partial、same-filesystem staging、永続化、atomic publishの順を固定する。cleanupはcanonical cache root配下のprovider印付きpartialだけをsymlink非追従で削除する。extractはfresh sibling stagingへ展開し、absolute/parent traversal、正規化後重複、symlink、hardlink、device、上限超過を拒否してから不在destinationへatomic publishする。

## capabilityとtarget

network、filesystem、security authorityはprofile hostが明示供給する。環境変数、home、current directory、credential、proxyをambientに探索しない。Darwin arm64 LLVM AOTでは決定的local fixtureによる8 routeの正の証拠を要求する。Wasm/WASIは互換package hostがなければcompile/link時にfail closedとし、JIT、interpreter、Linux、Windowsは未監査のまま保持する。

C2では`docs/spec/3-1-package-manager-cli.md`へcallable profile節を追補し、catalog/artifact、14型とerror constructor、8 route、frontend/backend/runtime、negative/lifecycle/transaction、AOT/unsupported証拠を実装する。
