# ホスト権限とイベントループのランタイムプロファイル

`profile.host` は、明示したホスト権限と有限のイベントループを扱う。

## パッケージと対象

実行時の条件は[実行プロファイル](../../../compiler/execution/reference/execution-modes.md#2-engineとprofile)が選ぶ。`profile.host` の API は専用の依存パッケージから導入する。

フロントエンドは、解決済みの依存成果物のパッケージ ID が `reml-profile-host` と一致した場合だけ、この名前空間を公開する。必要なパッケージを解決できない場合は `profile.artifact.required` で報告する。

プロバイダーの既定targetは `native` とする。権限の操作は `reml-profile-host-source-v2` ABIで公開型を返す。マニフェストとHostは処理系が所有権を管理する値であり、`Result` と `HostError` は公開のコンストラクターやフィールドで分解できる。

## 公開型

型の役割と構築権限を、次のように分ける。

| 型 | 役割と条件 |
| --- | --- |
| `CapabilityManifest` | `manifest` が返す値 |
| `Host`、`EventLoop`、`EventLoopOptions`、`SuspendToken` | providerが所有・管理するopaque型。利用者がraw recordとして偽造してはならない |
| `HostMessage` | profile artifactがidentityを所有するmarker trait。未検証の任意pointerをmessageとして渡す許可ではない |
| `HostErrorKind` / `HostError` | kindは `Denied`、`Unsupported`、`Unavailable`、`QuotaExceeded`、`Timeout`、`HostFailure`、`CleanupFailed`。`HostError` は `kind: HostErrorKind` と `message: string` を持つ |

## マニフェストと権限の付与

次の操作は `profile.host.capability` に属する。

```reml
fn manifest() -> CapabilityManifest
fn instantiate(manifest: CapabilityManifest) -> Result<Host, HostError> !{host}
fn shutdown(host: Host) -> Result<(), HostError> !{host}
```

`manifest` は空のマニフェストを返す。要求する能力や上限を加える操作はない。

`instantiate` は権限を取得しない。失敗は `HostError` で返す。

ABI 境界は、消費済みの Host の再利用、二重解放、無効になったハンドルを拒否する。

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
