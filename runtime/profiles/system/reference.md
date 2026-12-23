# OS シグナルのランタイムプロファイル

<a name="runtime-profile-system"></a>

`profile.system` は、OS シグナルの購読とシグナルマスクの管理を提供する。購読を開始し、シグナルを受信して、終了時にマスクを復元するまでの契約を定める。

## パッケージと導入条件

| namespace | artifact | version | ABI variant |
| --- | --- | --- | --- |
| `profile.system` | `reml-profile-system` | `0.1.x` | `reml-profile-system-0.1-v1` |

解決済みprofile artifactとABI majorの一致を確認した場合だけ、`profile.system`を公開する。coreへの暗黙登録や、`std.platform.system.signal.wait`へのfallbackで、この条件を省略してはならない。[採用決定](decisions/p50-system-process-cli-runtime-profile-multi-layer-gap-001-architecture-decision.json)は、この独立artifactの境界を定めている。profile固有の版・ABI条件とfrontendの登録入口の対応は、他profileと共通のF175で照合する。

## 公開型

profileが追加する型は、購読を所有する `SignalSubscription`、呼び出し側が渡す `SignalOptions`、操作が返す `SignalEvent`の3型である。

```reml
pub opaque type SignalSubscription

pub type SignalOptions = {
  queue_capacity: int,
  coalesce: bool,
}

pub type SignalEvent = {
  signal: Signal,
  count: int,
}
```

**既存型の再利用:** 次の型は各章のidentityを共有し、profile固有の同名型を作らない。

| 再利用する型 | 定義と役割 |
| --- | --- |
| `Signal`、`SignalError` | [`std.platform`のsignal契約](../../../libraries/std/platform/reference.md#35-signal)で定めるsignal値と失敗。`Signal`は`int`のtransparent aliasであり、無効なsignal値まで受理することを意味しない |
| `Cancellation` | [`std.concurrency`](../../../libraries/std/concurrency/reference.md)の不透明な取消しtoken。profile専用のtoken型へ置き換えない |

**購読の所有者:** `SignalSubscription`はcopy/clone禁止のunique ownerであり、生成threadとgenerationに結び付く。操作ごとの借用・消費は[完全署名](#完全署名)、maskの復元は[状態機械と復元](#状態機械と復元)に従う。generationの識別・検証方法と現runtimeのhandle表現の対応はF194で照合する。

**入力と出力のrecord:** `SignalOptions`はreadonlyの入力record、`SignalEvent`は操作が生成するreadonlyの結果recordである。

| field | 役割・条件 |
| --- | --- |
| `SignalOptions.queue_capacity` | 有限queueの容量。1以上、1,024以下とする |
| `SignalOptions.coalesce` | coalescing方針。初期Darwin providerは標準POSIX signalのcoalescingに合わせ、`true`だけを受理する |
| `SignalEvent.signal` | 受信した`Signal` |
| `SignalEvent.count` | coalesced eventの件数 |

上の宣言では容量と件数を`int`としている。一方、現catalogは旧`USize`を使い、frontendでは`uint`として解決される。型identityと規範の同期はF193へ引き継ぎ、値域の上限を確認したことだけで型の一致としない。

<a name="完全署名"></a>

## 公開操作と所有権

次の宣言は`profile.system.signal`の6操作を示す。省略できる引数はない。

```reml
fn profile.system.signal.cancellation(
  subscription: SignalSubscription
) -> Cancellation
fn profile.system.signal.close(
  subscription: SignalSubscription
) -> Result<(), SignalError> !{signal}
fn profile.system.signal.receive(
  subscription: &write SignalSubscription,
  cancellation: Cancellation
) -> Result<SignalEvent, SignalError> !{signal, io.async}
fn profile.system.signal.restore(
  subscription: &write SignalSubscription,
  signal: Signal
) -> Result<(), SignalError> !{signal}
fn profile.system.signal.subscribe(
  signals: Set<Signal>,
  options: SignalOptions
) -> Result<SignalSubscription, SignalError> !{signal}
fn profile.system.signal.termination()
  -> Result<SignalSubscription, SignalError> !{signal}
```

**操作と所有権:** 購読の生成、ownerを保持したまま行う操作、ownerを消費する終了を区別する。

| 操作 | 引数の所有権と結果 |
| --- | --- |
| `subscribe` | signal集合とoptionsを借用し、新しい`SignalSubscription`を返す |
| `termination` | providerが選ぶtermination集合を購読し、新しい`SignalSubscription`を返す |
| `cancellation` | subscriptionを消費せずに借用し、その購読に結び付いた`Cancellation`を返す |
| `receive` | subscriptionをmutableに借用し、明示Cancellationを参照して`SignalEvent`を返す |
| `restore` | subscriptionをmutableに借用し、指定signalを復元する |
| `close` | subscriptionを消費し、maskを復元する |

`cancellation`の宣言は値引数の表記だが、[C1の採用決定](decisions/p50-system-process-cli-runtime-profile-multi-layer-gap-001-architecture-decision.json)とABIはnon-consuming borrowを要求する。この宣言表記とsourceでの借用・再利用の検査の対応はF192で確認する。返されたtokenを取得しただけでsubscriptionのownerが失われる、と読んではならない。

**明示引数と失敗:** frontendはdefault引数を補わない。`receive`には`Cancellation`を、`subscribe`には`SignalOptions`を必ず渡す。`cancellation`だけは直接tokenを返し、他の5操作は`Result<…, SignalError>`を返す。`signal`と`io.async`のeffectは上の各宣言に従い、引数省略やportable waitへの切替えで置き換えない。

## 状態機械と復元

### 購読の開始

`subscribe`は、渡されたsignal集合とoptionsを検証してから、現在のthreadのsignal maskを保存する。成功した購読は対象signalをblockし、その集合をactive集合として保持する。

| 入力・条件 | 結果 |
| --- | --- |
| 空のsignal集合 | 拒否する |
| block不能なsignal | 拒否する |
| 容量超過、または不正options | 拒否する。optionsの値域は[公開型](#公開型)に従う |
| 有効な集合とoptions | 開始前のmaskをsnapshotし、対象signalをblockした`SignalSubscription`を返す |

容量がsignal集合とevent queueのそれぞれにどう適用されるかはF199で照合する。現runtimeは容量をsignal集合の要素数検証に使っており、この検査だけをevent queue全体の検証としない。

`termination()`は、providerが選ぶportable termination集合を購読する。初期Darwin providerでは`SIGINT`と`SIGTERM`を使う。ambient handlerを上書きしたり、portable waitへfallbackしたりしてはならない。

### 受信と取消し

`receive`はactive集合から1 eventを取得し、signalとcoalesced eventの`count`を返す。明示`Cancellation`とsubscriptionに結び付いた取消し状態を、呼出時と結果のpublish直前に検査する。件数の型identityはF193と合わせて確認する。

取消しを検査する時点と、待機そのものを解除する条件は区別する。現runtimeには、取消し後も次のsignalが届くまで待機し、受信後に取消しを返す経路がある。待機解除の保証と、publish直前の両方の取消し状態の検査はF195で照合する。有限queueの容量を、受信待機時間の上限として読み替えてはならない。

### 復元と終了

`restore`、`close`、scope releaseでは、復元する対象とownerの扱いが異なる。

| 操作 | mask・active集合への作用 | ownerと取消し |
| --- | --- | --- |
| `restore` | 指定signalをactive集合から除く。同じthreadの最後の購読がそのsignalを手放すと、初回購読前のmaskへ戻す | subscriptionをmutableに借用し、ownerを保持する |
| `close` | active集合の各signalを手放す。各signalのmaskは `restore` と同じ条件で戻す | ownerを消費し、subscriptionの取消しを発火する |
| scope release | `close`と同じmask復元を行う | resourceの終了として処理する |

別thread、stale/closed handleは拒否する。close後の利用と二重closeは、安定した`SignalError`としてfail-closeする。`restore`の「別subscriptionを拒否する」という条件についても、何を照合対象とするかをgeneration・handleの課題 F194で確認する。`Signal` は公開型で定める `int` の別名であり、購読の出自は `SignalSubscription` が保持する。

### 同じスレッドでの複数購読

Darwin providerは共有signalを同じthreadの最後の購読までblockし、他のsignalのmaskは保持する。同じsignalを扱う二つの購読をどちらの順番で閉じても、最後のcloseで初回購読前の状態に戻る。他のproviderとの照合はF196で扱う。

生成thread以外での操作の拒否と、最終release時のmask復元も別に確認する。現runtimeでは、別threadでのcloseは失敗し、別threadでの最終releaseは生成threadのmaskを復元しない。移動を許す範囲、失敗時のowner、threadに結び付いた終了処理はF197へ引き継ぐ。raw ABIでのthread間移動を、Remlの`Send`や型検査が許す移動の証拠にはしない。

<a name="artifacttarget境界"></a>

## 提供元と対応する実行先

profileの識別、native ABI、resourceのreleaseには、次の名前を使う。artifactの公開条件は[パッケージと導入条件](#パッケージと導入条件)に従う。

| 項目 | 識別子 |
| --- | --- |
| profile ID | `reml-profile-system` |
| namespace | `profile.system` |
| ABI variant | `reml-profile-system-0.1-v1` |
| native symbols | `reml_profile_system_signal_*_v1` |
| value release | `reml_profile_system_value_release_v1` |

**採用contractのtarget分類:** 次の初期分類を維持する。engineの対応分類と、各検証が実際に通した経路は区別する。

| 対象 | 分類と境界 |
| --- | --- |
| frontend | 初期supported。解決済みprofile artifactに対する型・6操作の公開条件を適用する |
| direct runtime、`aarch64-apple-darwin` | 初期supported。Darwin arm64のversioned native providerを使う |
| LLVM AOT | 初期supported。profile固有のnative ABIへ接続する。実行証拠の範囲は下記の注意に従う |
| JIT、interpreter、Linux、Windows | not-audited。個別のfixtureと実行証拠が揃うまでsupportedへ昇格しない |
| Wasm/WASI | unsupported。`profile.system.signal.unsupported_target`でfail-closeする |

**実行証拠の範囲:** 初期の C 呼び出し側の検証記録（Git 管理外の `reports/build-artifacts/stdlib-rebuild-pipeline/p50-system-process-cli-runtime-profile-multi-layer-gap-001/c2-aot-summary.json`）は、Rust staticlibの7 symbolをC consumerへlinkして実行した範囲を示す。signal配送、restore/close、派生tokenの取得、保持したhandleでのclose後拒否と、fixtureが追跡した7 owned値のreleaseを確認している。 対象とした操作は[設計判断](decisions/p50-system-process-cli-runtime-profile-multi-layer-gap-001-architecture-decision.json)、現行の入力と実装は[型検査](../../../compiler/frontend/tests/typeck_p50_profile_system_signal_boundaries.rs)と[シグナル処理](src/mod.rs)を参照する。

このC consumerの成功だけでは、解決済みReml programからLLVM codegenを通す経路全体や、Wasm/WASIでの動的な拒否の実行を確認したことにはならない。記録中のtarget判定と対応宣言を、それぞれのconsumer・実行・静的検査へ対応付ける追補はF198で追跡する。過去のclosure完了記録を維持しつつ、C symbolの発見・link、RemlのABI接続、実行したtargetの証拠を分けて示す。
