# パッケージのランタイムプロファイル

Reml プログラムからマニフェストの検査、依存解決、ロックの作成・更新、成果物の取得と検証を行うための契約を定める。公開 CLI からプロジェクトやレジストリを操作する場合は[パッケージ管理と CLI](../../../tools/reml/reference/package-manager-cli.md)を参照する。

## パッケージと導入条件

Remlプログラムからpackage artifactを扱うAPIは、独立artifact `reml-profile-package@0.1.x` の `profile.package` namespaceに置く。解決済みartifactを明示importしたmoduleだけに公開し、ABI variantは `reml-profile-package-0.1-v1` とする。CLI内部APIとして扱ったり、core stdへ自動登録したりしてはならない。execution cacheやruntime config `Manifest` へのaliasも禁止する。

## 公開する操作と型

操作名は `profile.package` からの相対名である。

| 用途 | 操作 |
| --- | --- |
| 成果物の取得・保存・展開 | `fetch.cleanup_partial`、`fetch.extract`、`fetch.fetch`、`fetch.find_offline`、`fetch.find_offline_with_evidence`、`fetch.store`、`fetch.store_with_evidence`、`fetch.verify` |
| マニフェスト、依存解決、ロック | `index_from_json`、`lock`、`lock_from_json`、`lock_json`、`read_manifest`、`resolve`、`resolve_with_lock`、`update`、`validate`、`verify_profile`、`write_lockfile` |
| アドバイザリと来歴の検証 | `security.advisories`、`security.minimum_safe_version`、`security.verify_provenance` |
| リリース状態の更新と照会 | `security.deprecate`、`security.mutation_result`、`security.promote`、`security.restore`、`security.yank` |

27 操作は同じ成果物と v1 記述子を使う。公開する ABI シンボルは、記述子、27 操作、共通の解放関数の計29個である。

| 旧候補名または項目 | 公開型と使い方 |
| --- | --- |
| `Manifest` | `PackageManifest`。runtime configの `Manifest` と区別する |
| `Resolution` | `PackageResolution` |
| `Version` | package専用の `PackageVersion` |
| `Text` | `string` |
| `ProfileId` | package専用の `PackageProfileId`。診断用の `std.errors.ProfileId`、build最適化profile、execution profileと区別する |
| `PackageManifest.dependencies` | `PackageName` と `VersionReq` を持つ `PackageRequirement` のlist。`ArtifactRef` はdownload identity/location入力として維持する |

`fetch` は `FetchOptions` を必須引数に取る。`ResolvePolicy` と `RegistryMutationOptions` も必須である。ABI境界で既定引数を補完したり、source-level convenience constructorを暗黙導入したりしてはならない。

## マニフェストから依存を解決する

`read_manifest` は 1 MiB までの通常ファイルを読む。シンボリックリンクをたどらず、キーの重複と非正準の識別子を拒否する。

`validate` は `ManifestValidationPolicy` を必須にする。package名、SemVer、依存identity、重複package名、依存個数、requirement byte数、profile数上限をすべて検査して正準順へ並べた後だけ、opaque `ValidatedManifest` を発行する。`PackageProfileId` はlowercase dotted identityとして明示し、build最適化profile、execution profile、diagnostic profileから推測しない。このidentityは `ValidatedManifest -> PackageResolution -> Lockfile` へ伝播し、`verify_profile` はlockfile内identityとの完全一致だけを成功とする。

### インデックスとロックを読む

`PackageIndex` と `AdvisoryDatabase` は、提供元が所有する、正準リビジョン付きの不変スナップショットとする。

`index_from_json(snapshot)` は明示されたオフラインインデックスのJSONを読み、入力のSHA-256で識別される不変の `PackageIndex` を生成する。`lock_from_json(document)` は `reml.lock/1` の構造と依存辺を検証する。`lock_json(lockfile)` はCLIと同じ書式でロックの内容を返す。これらの操作にネットワークやファイルの権限は不要である。

### 依存解決と探索の上限

依存解決には、パッケージ名順と SemVer 順による安定した優先順位、`max_candidates`、`max_backtracks`、期限を使う。上限超過時は部分的な `PackageResolution` を発行しない。

`resolve` は既存ロックのない解決に使う。`resolve_with_lock(manifest, index, lockfile, policy, allow_downgrade)` はマニフェストと既存ロックから解決し、条件を満たす版を保持する。CLIと同じ解決規則を使う。依存条件の競合は `ResolutionFailed`、ダウングレードの許可不足は `DowngradePermissionRequired(string)`、探索上限は `LimitExceeded`、期限切れは `Timeout` とする。`DowngradePermissionRequired` のメッセージにはCLIと同じ版と依存条件を含める。

### 解決済みの依存の更新

`update` はborrowed `Lockfile`、`UpdateRequest`、immutable `PackageIndex`、必須 `ResolvePolicy` を受ける。`UpdateRequest.expected_lock_digest` が入力lockfileのcanonical SHA-256へ一致する場合だけ、指定パッケージと必要な依存を再解決する。指定条件は直接依存の場合にロックのルート条件へ反映し、推移依存の場合にその更新に適用する。CLIと同じ版の優先順位とダウングレードの許可条件を使う。ambient index、proxy、credential、clock fallbackは禁止する。失敗時は元lockfileを保持する。

### ロックの生成と書込み

`lock` はノードと依存辺を決定的に並べ、UTF-8 と LF で表した `reml.lock/1` を生成する。この操作は副作用を持たない。

`write_lockfile` はprovider-issued opaque `LockfileStore`、相対 `Path`、borrowed `Lockfile`、必須 `LockfileWriteOptions` を受ける。storeのcanonical rootを脱出するabsolute/parent/symlink経路を拒否し、canonical UTF-8/LF、deadline、max bytes、`expected_previous_digest` を検証する。

- 新規作成はno-clobberとする。
- 置換はexpected digestが一致する場合だけ行い、provider名のsame-directory stagingをfsyncしてatomic publishする。
- 失敗時は既存fileを保持し、stagingを除去する。

## 成果物の取得・保存・展開

取得・検証・保存・展開の各段階を `DownloadedArtifact -> VerifiedArtifact -> CachedArtifact -> PackageTree` の不透明な権限値で表す。`fetch.verify` は取得済みの値を、`fetch.store` は検証済みの値を消費する。失敗時は後続の値を発行しない。SHA-256とサイズの完全一致、設定済みの署名方針、キャッシュのメタデータの再検証を要求し、条件を満たさない場合は処理を拒否する。

キャッシュ、保存、展開には、正準ルート配下で提供元が作成した部分ファイルか、配置先と同じ親ディレクトリの一時領域を使う。永続化後、同じファイルシステム内で原子的に公開する。呼び出し元の文字列をキャッシュの相対パスに使ってはならない。

| 操作・対象 | 条件 |
| --- | --- |
| archiveの展開 | absolute path、parent traversal、正規化後重複、symlink、hardlink、deviceを拒否する |
| 展開の上限 | file数、総byte数、path byte数、深さのprovider上限をcallerが拡大してはならない |

### オフラインでの取得と証拠の照合

`fetch.find_offline` は、キャッシュのハッシュとサイズを指定された成果物と照合する。`fetch.extract` は展開前に本体を再照合する。`fetch.store_with_evidence(cache, artifact, evidence)` は、ハッシュとサイズを照合した成果物と、その成果物に対応する証拠を保存する。証拠は保存時の正当性を示す証明としては扱わず、利用時の信頼設定を使って検証する。

`fetch.find_offline_with_evidence(cache, identity, policy)` は `OfflineCachePolicy` を使う。方針で要求した署名と来歴について、現在の `trusted_roots` と `revoked_roots` を照合する。許可した場合は `OfflineCacheHit` が成果物と署名・来歴それぞれの状態を返す。状態は `Missing`、`Unchecked`、`Verified`、`Rejected` である。

| 利用できない条件 | 診断と案内 |
| --- | --- |
| 本体の欠落 | `OfflineCacheMiss` で事前取得を案内する |
| 本体のハッシュやサイズの不一致 | `OfflineCacheMismatch` で本体の再取得を案内する |
| 必須の署名または来歴の欠落 | `OfflineEvidenceMissing` で必要な証拠の事前取得を案内する |
| 現在の信頼設定で証拠を確認できない | `OfflineEvidenceRejected` で対象の証拠の再確認を案内する |
| 方針が最新の失効情報を要求し、接続が必要 | `OfflineRevocationUnavailable` で接続後の再確認を案内する |

保存する証拠は `reml.package-cache-evidence/1` のJSONである。`subject_sha256` は小文字16進64桁、`subject_size` は本体のバイト数とする。任意の `signature` と `provenance` はそれぞれ Ed25519 の公開鍵を表す `root` と、16進表記の `signature` を持つ。来歴には署名した `statement` も含める。署名対象は、末尾がNULのドメイン文字列 `reml.package-cache.signature/1` または `reml.package-cache.provenance/1` に、`subject_sha256` のASCIIと `subject_size` の64ビットビッグエンディアン表現を続けた内容である。来歴の署名対象にはさらに、`statement` のUTF-8の長さを64ビットビッグエンディアンで表した値と、そのUTF-8バイト列を続ける。

## アドバイザリと来歴

`security.advisories` の結果は ID 順に並べ、重複を除く。`security.minimum_safe_version` は、要求範囲を満たし、アドバイザリの影響を受けない最小のバージョンを返す。

`verify_provenance` は `fetch.verify` のdigest一致とは別のtrust段階である。`VerifiedArtifact` 内のsigned statementについて、payload digest、Ed25519署名、明示 `TrustPolicy.trusted_roots`、要求されたtransparency proofをすべて検証した後だけ、opaque `Provenance` を発行する。digest一致だけをprovenance成功として扱ってはならない。

## リリース状態の更新と照会

`deprecate` / `promote` / `restore` / `yank` は、provider-issued opaque `RegistryAuthority` を第1引数に要求する。`RegistryMutationOptions` はdeadline、非空idempotency key、expected revisionを持つ。再送と失敗時の扱いは次のとおりとする。

- 同じキー、操作、対象リリース、要求内容、更新前のリビジョンで再送した場合は、記録済みの成功を返す。成功時の監査記録とリビジョンは一度だけ確定する。
- 同じキーで入力を変えた場合は `ReplayConflict` とする。古いリビジョンを前提とした新しい要求は `RevisionMismatch` とする。CLIは期待したリビジョンと現在のリビジョンを表示する。
- `security.mutation_result(authority, release, idempotency_key)` は認証済みの対象を読み取り、`Result<Option<RegistryMutationReceipt>, PackageError>` を返す。操作名、更新前、確定後のリビジョンを取得できる。期限後も照会でき、成功記録がない場合は空値を返す。
- 失敗と照会はリリース状態、リビジョン、監査シーケンスを保持する。

環境変数、home/cwd設定、global credential store、匿名registryへのfallbackは禁止する。

## 提供元と対応範囲

network、filesystem、security authorityはprofile hostから明示供給する。ambientなhome、current directory、credential、proxy探索は禁止する。

| target・engine | 対応の範囲 |
| --- | --- |
| Darwin arm64 LLVM AOT | 決定的な適合検証用の提供元で確認した実行先 |
| Wasm/WASI | compatible artifactがない場合は `profile.package.unsupported_target` でfail-closedとする。互換package hostがない場合もfail-closedとする |
| Linux、Windows、JIT、MIR、interpreter | 個別証拠なしに昇格しない。未監査として扱う |

完全署名、所有権、数値上限、error分類の正本は、P50 architecture decision（[第1群](decisions/p50-package-delivery-runtime-profile-multi-layer-gap-001-architecture-decision.md)、[第2群](decisions/p50-package-delivery-runtime-profile-multi-layer-gap-002-architecture-decision.md)、[第3群](decisions/p50-package-delivery-runtime-profile-multi-layer-gap-003-architecture-decision.md)）と[runtime-profile contract](reml-profile-package.json)である。

現行sourceとの照合は、artifact有効化・型/ABI・trust/cache境界を実行台帳F552、snapshot/resolver・provenance/registry mutationを同台帳F553、manifest検証・update/profile伝播・lockfile書込みを同台帳F554へ引き継ぐ。過去のconformance完了記録を現在の全経路・全targetの実証へ広げない。
