# P50 `profile.gpu` / `profile.gui` multi-layer-gap 001 architecture decision

現在の対応範囲は仕様・API 参照資料を優先します。

日付: 2026-09-12

## 結論

同じ選定familyにある8 APIを、1個の混成artifactへまとめない。`profile.gpu`は`reml-profile-gpu@0.1.x`、`profile.gui`は`reml-profile-gui@0.1.x`が所有し、それぞれ`reml-profile-gpu-0.1-v1`、`reml-profile-gui-0.1-v1`の独立ABIを持つ。どちらもcore `std.*`へ登録せず、frontendは解決・checksum・ABI検証済みartifactに対応するnamespaceだけを有効化する。

C2で実装する初期providerは、明示的に選択された決定的in-process conformance providerである。Metal、AppKit、アクセシビリティ権限、system clipboardへの接続済みとは扱わない。実OS providerは同じABIに従う別artifactとして追加し、target別証拠が揃うまでnot-auditedを維持する。conformance providerの暗黙選択や、GPU/GUI provider間のfallbackは禁止する。

## 正準署名の補正

`OwnedDevice<T>`は型と所有権注釈を重複させ、現行contractに実在しないgeneric resource wrapperであるため追加しない。`GpuDevice`自体をunique opaque resourceとする。`devices`はavailability failureを返し、GUIの照会handleはconsumeせずborrowする。現行contractにない既定引数も除去する。

```reml
pub fn profile.gpu.devices()
  -> Result<List<GpuDeviceInfo>, GpuError> !{gpu}

pub fn profile.gpu.open(
  device: GpuDeviceInfo,
  limits: DeviceLimits,
) -> Result<GpuDevice, GpuError> !{gpu}

pub fn profile.gpu.submit(
  device: &mut GpuDevice,
  commands: CommandBuffer,
) -> Result<Submission, GpuError> !{gpu}

pub fn profile.gpu.wait(
  submission: Submission,
  deadline: Deadline,
) -> Result<(), GpuError> !{gpu}

pub fn profile.gpu.close(device: GpuDevice)
  -> Result<(), GpuError> !{gpu}

pub fn profile.gui.application(options: ApplicationOptions)
  -> Result<Application, GuiError> !{gui}

pub fn profile.gui.clipboard(application: Application)
  -> Result<Clipboard, AvailabilityError> !{gui}

pub fn profile.gui.accessibility(window: Window)
  -> Result<AccessibilityTree, GuiError> !{gui}
```

## 型閉包と構築権限

2 artifactは合計14型を所有する。C0の欠落13型から`OwnedDevice<T>`を除去し、分岐可能な`GpuErrorKind`と`GuiErrorKind`を追加するため、純増は14型である。

| artifact | 型 | 公開shape / 構築権限 | owner / lifecycle |
| --- | --- | --- | --- |
| GPU | `GpuDeviceInfo` | operation-produced readonly record: `id`, `name`, `backend`, `command_codecs`, `max_command_bytes` | nested Text/Listを所有。`open`は現行列挙snapshotとのdescriptor fingerprint一致を再検証 |
| GPU | `DeviceLimits` | 利用者record: `max_command_bytes`, `max_in_flight_submissions` | Intのみ。両fieldは1以上、provider上限以下 |
| GPU | `CommandBuffer` | 利用者record: `codec`, `bytes` | nested Text/Bytesを所有。codecはdevice descriptorの列挙値に一致必須 |
| GPU | `GpuDevice` | opaque unique resource、`open`だけが構築 | copy禁止、mutable borrowは1件、`close`は両結果でconsume、drop cleanupあり |
| GPU | `Submission` | opaque one-shot resource、`submit`だけが構築 | device leaseを保持。`wait`はsuccess/error/timeoutの全結果でconsume |
| GPU | `GpuError` | operation-produced readonly record: `kind`, `code`, `message`, `context` | nested ownerを保持するaggregate |
| GPU | `GpuErrorKind` | closed sum | 公開constructor、Copy、宣言順tag |
| GUI | `ApplicationOptions` | 利用者record: `identifier`, `display_name`, `background` | nested Textを所有。identifierは空・NUL・過長を拒否 |
| GUI | `Application` | opaque unique main-thread resource、`application`だけが構築 | copy禁止。子Window/Clipboard leaseの親。後続`close`がconsume |
| GUI | `Window` | opaque child resource、後続`window`だけが構築 | Application leaseとmain-thread affinityを保持 |
| GUI | `Clipboard` | opaque child lease、`clipboard`だけが構築 | Application leaseを保持。system clipboard接続を意味しない |
| GUI | `AccessibilityTree` | readonly snapshot record: `root_role`, `node_count`, `generation`, `text` | nested Textを所有、Windowから独立した有限snapshot |
| GUI | `GuiError` | operation-produced readonly record: `kind`, `code`, `message`, `context` | nested ownerを保持するaggregate |
| GUI | `GuiErrorKind` | closed sum | 公開constructor、Copy、宣言順tag |

`GpuErrorKind`は`ProviderMissing`, `Unsupported`, `Unavailable`, `Denied`, `InvalidDescriptor`, `InvalidLimits`, `InvalidCommands`, `Busy`, `Timeout`, `Closed`, `ProviderFailure`の11 caseをtag 0..10で持つ。`GuiErrorKind`は`ProviderMissing`, `Unsupported`, `Unavailable`, `Denied`, `InvalidOptions`, `WrongThread`, `Closed`, `LimitExceeded`, `ProviderFailure`の9 caseをtag 0..8で持つ。

候補の`!{gpu, async}`は予約語`async`をeffect labelとしてparseできないため、`wait`をdeadlineで有限化した同期`!{gpu}`へ補正する。将来の非同期面は`Future`を返す別契約として扱う。

`Deadline`は`std.concurrency`、`AvailabilityError`は`std.errors`の既存identityを再利用する。`Clipboard`取得時のprofile/provider/session/permission failureは既存availability分類へ射影し、GUI固有操作の失敗は`GuiError`へ保持する。

## GPU protocolと状態遷移

- `devices`はartifactの明示providerだけを問い合わせる。providerなし・unsupported・deniedを空リストへ変換しない。成功した空リストだけが「providerは利用可能だがdeviceなし」を表す。
- `GpuDeviceInfo`は信頼境界ではない。`open`はartifact ID、provider generation、descriptor fingerprintを再照合し、偽造・stale descriptorを`InvalidDescriptor`で拒否する。
- `CommandBuffer.codec`はdeviceが列挙したversioned codec IDでなければならない。C2 conformance providerは`reml.gpu.noop/1`だけを受理し、bytesは空、または有限個の0 byteだけを許す。任意native command bytesやMetal IR互換を主張しない。
- command payloadは1 MiB、in-flight submissionは64をhard upper boundとする。利用者limitはこれ以下へ狭められるが拡張できない。
- `submit`は検証完了後だけone-shot `Submission`を発行し、失敗時はin-flight slotもownerも残さない。`wait`はdeadlineのclock domainを検証し、timeoutでもsubmissionを終端する。
- `close`はdeviceを両結果でconsumeする。in-flightが残る場合は`Busy`を返してruntimeがcleanup責任を引き取り、利用者へhalf-closed ownerを返さない。

## GUI protocolとthread / authority

- `application`は明示optionsと`gui.application` capabilityを必要とし、呼出threadをmain threadとして固定する。同一provider generationで複数のprimary Applicationは作らない。
- `clipboard`と`accessibility`はhandleをborrowする。ソース型に`&`は付けず、contractのownership metadataでborrowを表す。戻り値のlease/snapshot作成中だけ親を保持し、borrow終了後のtemporary ownerを残さない。
- `accessibility`は最大4,096 node、UTF-8 text 1 MiBのsnapshotに制限する。Windowの破棄後もsnapshotは読めるが、ambient treeを再照会しない。
- conformance providerは仮想application/window/clipboard/treeだけを提供し、OS UI表示、system clipboard変更、アクセシビリティ権限取得を行わない。これらを必要とするreal providerは別artifact checksumとtarget証拠を要求する。
- このsliceには公開Window constructorがないため、`accessibility`のAOT fixtureだけは非公開`reml_profile_gui_conformance_window_v1`で仮想Windowを作る。このsymbolはcontract route、canonical manifest、Reml namespaceへ登録しない。
- wrong thread、GUI sessionなし、permission拒否、provider不在を安定kind/codeで区別し、headless環境から近似providerへfallbackしない。

## ABI、activation、availability

- GPU 5 valueは`reml_profile_gpu_{devices,open,submit,wait,close}_v1`、GUI 3 valueは`reml_profile_gui_{application,clipboard,accessibility}_v1`へrouteする。
- ABIはcanonical Reml record/sum/Result carrierを使い、Rust enum/structやOS object pointerを直接公開しない。opaque resourceはartifact ID、provider generation、resource generation、thread IDをregistryで検証する。
- `reml_profile_gpu_value_release_v1`と`reml_profile_gui_value_release_v1`はartifact固有ownerだけを受理し、unknown owner、別artifact owner、double releaseをfail-closeする。
- frontend artifact activation、backend symbol resolution、runtime provider registrationの全段でID/version/checksum/ABI variantを一致させる。片方のartifact解決で他方を有効化しない。
- C2のsupported範囲はnative conformance artifactだけである。Darwin arm64でAOTを検証するが、それをMetal/AppKit supportと呼ばない。JIT、interpreter、Linux、Windows、Wasm/WASI、およびreal OS providerは証拠までnot-auditedとする。

## C2必須証拠

1. 2 runtime-profile artifact、14型、20 constructor、8 valueをcore非混入でauthoringし、artifactごとのfrontend activationを確認する。
2. corrected signature、record field、closed sum constructorをReml sourceから参照し、artifact-free・片側artifactのみ・ABI mismatchを安定診断で拒否する。
3. GPUでdevices/open/submit/wait/closeのsuccess、stale descriptor、invalid limit/codec、timeout、busy cleanup、copy禁止、owner収支0を確認する。
4. GUIでapplication/clipboard/accessibilityのsuccess、invalid options、wrong thread、permission/session/provider failure、親子lease、snapshot独立性、owner収支0を確認する。
5. Darwin arm64 AOTはconformance providerとして表示し、Metal/AppKit/system clipboard/accessibility authorityや未監査targetへ成功可否を外挿しない。
