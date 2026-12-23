# ホスト権限とイベントループのランタイムプロファイル

`profile.host` は、明示したホスト権限と有限のイベントループを扱う。

## パッケージと対象

実行時の条件は[実行プロファイル](../../../compiler/execution/reference/execution-modes.md#2-engineとprofile)が選ぶ。`profile.host` の API は専用の依存パッケージから導入する。

フロントエンドは、解決済みの依存成果物のパッケージ ID が `reml-profile-host` と一致した場合だけ、この名前空間を公開する。必要なパッケージを解決できない場合は `profile.artifact.required` で報告する。

プロバイダーの既定targetは `native` とする。権限の操作は `reml-profile-host-source-v2` ABIで公開型を返す。マニフェスト・Host・grantは処理系が所有権を管理する値であり、`Result` と `HostError` は公開のコンストラクターやフィールドで分解できる。

## 公開型

型の役割と構築権限を、次のように分ける。

| 型 | 役割と条件 |
| --- | --- |
| `CapabilityManifest` | `manifest` と `require` で構築する永続値。要求するCapabilityとlimitを保持する |
| `Host`、`CapabilityGrant`、`EventLoop`、`EventLoopOptions`、`SuspendToken` | providerが所有・管理するopaque型。利用者がraw recordとして偽造してはならない |
| `HostMessage` | profile artifactがidentityを所有するmarker trait。未検証の任意pointerをmessageとして渡す許可ではない |
| `CapabilityStatus` / `CapabilityStatusDetail` | [`std.system.runtime` と型を共有する](../../../libraries/std/system/reference.md#22-stdsystemruntime-stage-と-capability-検証) |
| `HostErrorKind` / `HostError` | kindは `Denied`、`Unsupported`、`Unavailable`、`QuotaExceeded`、`Timeout`、`HostFailure`、`CleanupFailed`。`HostError` は `kind: HostErrorKind` と `message: string` を持つ |

## マニフェストと権限の付与

次の操作は `profile.host.capability` に属する。

```reml
fn manifest() -> CapabilityManifest
fn require(manifest: CapabilityManifest, id: CapabilityId, limits: ResourceLimitSet) -> CapabilityManifest
fn instantiate(manifest: CapabilityManifest) -> Result<Host, HostError> !{host}
fn query(host: Host, id: CapabilityId) -> CapabilityStatus
fn query_detail(host: Host, id: CapabilityId) -> CapabilityStatusDetail
fn request(host: &write Host, id: CapabilityId) -> Result<CapabilityGrant, HostError> !{host}
fn revoke(host: &write Host, grant: CapabilityGrant) -> Result<(), HostError> !{host}
fn shutdown(host: Host) -> Result<(), HostError> !{host}
```

`require` は、必要な権限と [`ResourceLimitSet`](../../../libraries/std/concurrency/reference.md#11-stdconcurrencytask-executionplan--dsl-orchestration) を追加した新しいマニフェストを返す。マニフェストはメモリと CPU の上限、注釈を保持する。`instantiate` には、少なくともメモリか CPU に有限で非 0 の上限が必要である。条件を満たさない場合は `QuotaExceeded` を返す。

`query` と `query_detail` は指定された `Host` を参照する。照会で付与は生成しない。`query_detail` は Capability ID に加え、プロセス内で発行した `Host` の識別子を `target` に保持する。

| 照会した状態 | 結果 | 詳細の理由 |
| --- | --- | --- |
| 発行済みの付与がある | `Granted` | なし |
| マニフェストに要求があり、付与がない | `Denied` | `MissingGrant` |
| ポリシーが拒否した | `Denied` | `PolicyDenied` |
| `Host` が Capability に対応しない | `Unsupported` | 対象未対応 |
| `Host` の状態を確認できない | `Unavailable` | `Indeterminate` |

`instantiate` はmanifestに明示されていないauthorityを取得せず、拒否・未対応・利用不能・上限違反をtyped failureとして返す。

grantは生成したhostに所属し、別hostでrevokeできない。

`profile.host.capability.request` と `profile.host.capability.revoke` には、`var` で宣言した局所束縛か、既存の `&write Host` を渡す。局所束縛は呼び出しの間だけ可変借用する。grantは取消し操作が消費する。

未revokeのgrantが残る `shutdown` は `CleanupFailed` とし、成功へ丸めない。

ABI 境界は、消費済みの Host や grant の再利用、二重解放、無効になったハンドルを拒否する。現在の実行環境に対する照会は [`std.platform.require`](../../../libraries/std/platform/reference.md#28-runtime-profile-root-api) を参照する。

## イベントループ

次の操作は `profile.host.event` に属する。呼び出しでは `create_loop` の `EventLoopOptions` と `receive` の `Cancellation` を明示する。

```reml
fn create_loop(options: EventLoopOptions) -> EventLoop
fn post<T: HostMessage>(event_loop: &write EventLoop, message: T) -> Result<(), HostError> !{host}
fn receive<T: HostMessage>(event_loop: &write EventLoop, cancellation: Cancellation) -> Result<T, HostError> !{host, async}
fn suspend(event_loop: &write EventLoop) -> Result<SuspendToken, HostError> !{host}
fn resume(event_loop: &write EventLoop, token: SuspendToken) -> Result<(), HostError> !{host}
fn terminate(event_loop: EventLoop, deadline: Deadline) -> Result<(), HostError> !{host}
```

初期候補名 `profile.host.event.loop` は、`loop` が予約語でsourceから到達不能なため、同一API IDを保つ凍結後の綴り補正として `create_loop` に置き換えた。旧綴りをparserの例外やaliasとして追加してはならない（[host profileの確定境界](decisions/p50-embedded-host-runtime-profile-multi-layer-gap-001-first-judgment.md)）。

event queueは `EventLoopOptions` が定める有限queue長と有限step数の制約に従い、step予算を必ず消費する。

`create_loop` は `EventLoop` を返し、他の操作は公開の `Result` を返す。イベントループの生成には `reml-profile-host-0.1-v1` の専用ハンドルを使う。更新するイベント操作には `var` で宣言した局所束縛か、既存の `&write EventLoop` を渡す。

失敗の分類は次のとおりである。

| 条件 | `HostErrorKind` |
| --- | --- |
| queue長またはstep数の上限到達 | `QuotaExceeded` |
| 空queue、またはsuspend中のreceive | `Unavailable` |
| 取消済みtoken、または期限超過 | `Timeout` |
| 別loopのSuspendToken、tokenの再利用、stale token | `HostFailure` |

`SuspendToken` は、発行元loopとgenerationに結びつく一回限りの値である。

`terminate` は成否にかかわらずloopを消費し、以後の利用と二重releaseを拒否する。

## 提供元と検証範囲

初期providerは決定的なin-process fixtureであり、実OS権限を取得しない。

ネイティブビルドでは、コンパイル対象が参照したruntime profile、その提供元、実行対象、成果物形式を表示する。`--emit-metadata` の `runtime_profiles` と実行結果の `execution.runtime_profiles` にも選択を記録する。[`profile.web`](../web/reference.md) と同様に、ネイティブの検証用提供元を `deterministic-in-process-fixture` と記録する。 [成果物のメタデータ](../../../tools/reml/schemas/run-artifact-metadata.schema.json)

対応区分はfrontend・direct runtime・LLVM AOTがsupport、JIT・MIR interpreter・Wasmが証拠追加まで `not-audited` である。

未監査engineへ暗黙fallbackしてはならない。

この区分から、すべてのOSで実行検証済みとは推定しない。

採取済みnative証拠はmacOS arm64のfixtureに対応し、未採取のLinux・Windows等へ昇格させない（[P80の最終handoff](../../../libraries/std/maintenance.md)）。
