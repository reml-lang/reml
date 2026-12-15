# P50 package delivery runtime profile 第3 slice C1 architecture decision

現在の対応範囲は仕様・API 参照資料を優先します。

2026-09-13、`profile.package.update`、`validate`、`verify_profile`、`write_lockfile`を、既存`reml-profile-package@0.1.x` artifactと`reml-profile-package-0.1-v1` ABIの拡張として承認した。既存18 exported symbolと共通release規則は変更せず、新しい6型・4 valueも解決済みartifact importなしには公開しない。

候補の`Manifest`は第1 sliceで確立した`PackageManifest`へ収束する。候補の`ProfileId`は診断用`std.errors.ProfileId`と意味衝突するため、新しい`PackageProfileId`へ訂正する。追加型は`PackageProfileId`、`PackageRequirement`、`UpdateRequest`、`ManifestValidationPolicy`、opaque `LockfileStore`、`LockfileWriteOptions`の6型である。先行判断の`PackageManifest.dependencies: List<ArtifactRef>`はpackage名とversion requirementを保持できずresolver入力にならないため、`List<PackageRequirement>`へ訂正する。`ArtifactRef`はfetch identity/location入力として維持する。このexperimental 0.1 semantic-shape correctionはC2で先行symbolの回帰証拠を要求する。

`validate`はpackage名、SemVer、依存identity、重複、依存個数・requirement byte数・profile数上限を検査し、依存を正準順へ並べた後だけopaque `ValidatedManifest`を発行する。この値は明示`PackageProfileId`を束縛し、`resolve`から`PackageResolution`、`lock`の`reml.lock/1`へ同じidentityを伝播する。`verify_profile`はlockfile内identityとの完全一致だけを成功とし、build、execution、diagnostic profileから推測しない。

`update`はborrowed `Lockfile`、`UpdateRequest`、immutable `PackageIndex`、必須`ResolvePolicy`を受ける。requestの`expected_lock_digest`が入力lockfileへ一致した場合だけ指定package一件を決定的SemVer選択で更新し、downgradeは明示許可なしに拒否する。ambient index、proxy、credential、clock fallbackは使わず、失敗時に元lockfileを変更せず後継値も発行しない。

`write_lockfile`はprovider-issued `LockfileStore`へ権限を閉じ込め、canonical rootから脱出するabsolute/parent/symlink経路を拒否する。UTF-8/LF正準bytes、deadline、max bytes、既存fileのexpected digestを検証し、provider名のsame-directory stagingをfsyncしてatomic replaceする。競合やI/O失敗では既存fileを保持し、stagingを除去する。C2ではnegative/lifecycle、22 symbolのDarwin arm64 AOTを実証し、Wasm/WASIはunsupportedのまま固定する。
