# P50 package delivery runtime profile 第2 slice C1 architecture decision

現在の対応範囲は仕様・API 参照資料を優先します。

2026-09-13、`profile.package.resolve`と`profile.package.security.*` 7 APIを、第1 sliceと同じ`reml-profile-package@0.1.x` artifactおよび`reml-profile-package-0.1-v1` ABIの互換拡張として承認した。既存8 symbolと`reml_profile_package_value_release_v1`は変更しない。新しい型・値も解決済みartifact importなしにはfrontendへ現れず、coreやambient providerへfallbackしない。

候補の`Resolution`は既存`PackageResolution`へ、`Version`はpackage専用`PackageVersion`へ、`Text`は`Str`へ収束する。追加する14型は`Advisory`、`AdvisoryDatabase`、`PackageIndex`、`PackageName`、`PackageRelease`、`PackageVersion`、`Provenance`、`RegistryAuthority`、`RegistryMutationOptions`、`ReleaseChannel`、`ResolvePolicy`、`TrustPolicy`、`ValidatedManifest`、`VersionReq`である。`ReleaseChannel`は`Stable / Beta / Canary`のclosed sumとする。

read-only laneでは`PackageIndex`と`AdvisoryDatabase`をprovider-owned immutable snapshotとし、順序・revision・探索上限を固定する。`resolve`はdeadline、candidate数、backtrack数を必須policyで制限し、advisory結果はID順に重複排除する。`verify_provenance`は第1 sliceのSHA-256一致だけでは成功させず、statement subject、trusted root、任意のtransparency proofまでartifact identityへ結合して初めてopaque `Provenance`を発行する。

write laneの`deprecate / promote / restore / yank`は、provider-issued opaque `RegistryAuthority`、deadline、非空idempotency key、expected revisionを必須にする。条件付きmutationは成功時に一度だけ状態とaudit sequenceを進め、同一key・同一requestの再送は同じ成功を返す。同一keyの異なるrequest、stale revision、期限切れ、権限不足は状態非変更でfail closedとする。環境変数、home/cwd設定、global credential store、匿名registry fallbackは禁止する。

すべてのpolicy/optionsはABIで必須であり、`ResolvePolicy.locked()`などのsource convenienceを暗黙導入しない。opaque snapshot/proof/authorityは共通package releaseで管理し、呼出し借用入力を保持しない。C2では決定的conformance providerでresolver、advisory、SemVer、provenance、registry transactionをnegative case込みで実装し、Darwin arm64 staticlib/C consumerを実行する。Wasm/WASIはunsupported、他の未監査targetは昇格しない。
