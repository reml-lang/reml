# GPU・GUI・media runtime profile

GPU、GUI、メディアの公開 API と、資源の所有権や上限を定める。使う名前空間ごとに専用のパッケージを解決し、提供元と実行先の組み合わせを選ぶ。

音声の公開型、ABI、各操作の権限は [`profile.audio`](../audio/reference.md) にまとめた。

<a name="artifact-identity"></a>

## パッケージと導入条件

| namespace | artifact | version | ABI |
| --- | --- | --- | --- |
| `profile.gpu` | `reml-profile-gpu` | `0.1.x` | `reml-profile-gpu-0.1-v3` |
| `profile.gui` | `reml-profile-gui` | `0.1.x` | `reml-profile-gui-0.1-v4` |
| `profile.media` | `reml-profile-media` | `0.1.x` | `reml-profile-media-0.1-v2` |

frontendは、解決済みartifactのID、対応版、パッケージのチェックサム、artifactのSHA-256、ABI variantを検証した後に、対応するnamespaceの型・constructor・関数を登録する。不一致の診断には、パッケージ名、期待条件、実際の値を記録する。

公開時には `reml_frontend --emit-trait-artifact` の `--package-identity` に、パッケージの識別情報と `runtime_profile` を渡す。GPUの仮想提供元を選ぶ場合の `runtime_profile` は `{"abi_variant":"reml-profile-gpu-0.1-v3","provider":"conformance"}` となる。`provider` には `conformance` または `system` を指定する。ロックのartifact SHA-256には、この宣言を含む公開済みartifactのハッシュを記録する。

次の方法で、この条件を省略してはならない。

- core標準ライブラリへstubを登録する。
- 別のprofileへfallbackする。
- conformance providerを暗黙に選択する。

三つの名前空間は文字列を `string` で表す。旧型名が残るカタログとの同期は課題 F174で追跡する。

GPUの `devices`、`open`、`with_device`、`upload`、`zeros`、`download`、`affine_into`、GUIの `application`、mediaの `decoders` と `decoder` は起動情報を受け取り、選択済み提供元と `gpu`、`gui`、`media` の権限を照合する。CLIで起動する場合、対応する権限は `--capability` で付与する。

## `profile.gpu`

GPU APIの署名は次のとおりである。

`GpuDevice`の生成、commandの送信、`Submission`の待機、deviceの終了を別々の操作として扱う。

```reml
pub fn devices() -> Result<List<GpuDeviceInfo>, GpuError> !{gpu}
pub fn open(device: GpuDeviceInfo, limits: DeviceLimits)
  -> Result<GpuDevice, GpuError> !{gpu}
pub fn with_device<T>(device: GpuDeviceInfo, limits: DeviceLimits,
                     body: (&write GpuDevice) -> Result<T, GpuError>)
  -> Result<T, GpuError> !{gpu}
pub fn submit(device: &write GpuDevice, commands: CommandBuffer)
  -> Result<Submission, GpuError> !{gpu}
pub fn upload(device: &GpuDevice, values: &f32[*])
  -> Result<GpuBuffer<f32>, GpuError> !{gpu, panic}
pub fn zeros(device: &GpuDevice, count: int)
  -> Result<GpuBuffer<f32>, GpuError> !{gpu}
pub fn download(device: &GpuDevice, buffer: &GpuBuffer<f32>)
  -> Result<f32[*], GpuError> !{gpu}
pub fn affine_into(device: &write GpuDevice, dst: &write GpuBuffer<f32>,
                   src: &GpuBuffer<f32>, scale: f32, offset: f32)
  -> Result<Submission, GpuError> !{gpu}
pub fn wait(submission: &write Submission, deadline: Deadline)
  -> Result<(), GpuError> !{gpu}
pub fn close(device: GpuDevice) -> Result<(), GpuError> !{gpu}
```

### デバイスの記述子

`GpuDeviceInfo`は、`id`、`name`、`backend`、`command_codecs`、`max_command_bytes`を持つ、provider生成のreadonly recordである。

利用者が同じshapeのrecordを構築しても、その出自を信頼してはならない。

`open`はartifact ID、provider generation、現在の列挙snapshotに対するdescriptor fingerprintを再検証する。

### 処理の上限とコマンド

利用者が指定する`DeviceLimits`は、次の範囲を満たさなければならない。

providerの上限を狭めることはできるが、拡張してはならない。

| field | 許される範囲 |
| --- | --- |
| `max_command_bytes` | 1 byte以上、1 MiB以下 |
| `max_in_flight_submissions` | 1以上、64以下 |

`CommandBuffer`は`codec: string`と`bytes: bytes`を持つ。

codecはdescriptorが列挙したversioned IDであり、bytesの長さはdeviceに設定した`max_command_bytes`以下でなければならない。

初期conformance providerは`reml.gpu.noop/1`だけを受理し、bytesは空、または有限個の0 byteだけとする。

この契約を、任意のnative command encodingやMetal IRとの互換性へ広げない。

公開LLVM AOTは列挙時にdescriptorの出自を起動IDとともに保存し、`open` で現在の列挙結果、同じ起動ID、全フィールドの一致を確認する。`reml.gpu.noop/1` の空入力とゼロバイト列を受理し、非ゼロのpayloadは処理枠を確保する前に `InvalidCommands` で拒否する。

### 所有権と終了

`GpuDevice`はcopyできないunique resourceである。各操作の所有権と失敗時の扱いは次のとおりである。

| 操作 | 所有権と結果 |
| --- | --- |
| `open` | 成功時にuniqueな`GpuDevice`を生成する |
| `submit` | deviceの可変借用は呼出中だけ有効。検証に成功したときだけ`Submission`を生成し、処理が完了するまでdevice leaseを保持させる。失敗時にin-flight slotやownerを残さない |
| `wait` | `Submission`を呼出中だけ可変借用する。`Timeout` の後は同じ`Submission`を新しい期限で待てる。処理の成功または失敗が確定した後はその結果を再び取得できる |
| `close` | 成否にかかわらずdeviceを消費する。未完了の処理があっても後始末をランタイムが引き受けられれば `Ok(())` を返し、安全になった時点で解放する |
| `with_device` | `open` と同じ記述子・上限の検査を行い、成功した場合だけ本体を一度呼ぶ。本体には `&write GpuDevice` を貸し、正常終了、`Err`、パニック、取り消し、継続の破棄でデバイスを閉じる |

`with_device` は本体の `Result<T, GpuError>` を返し、本体の効果を呼び出し側に加える。借用は本体の実行中に限られ、返り値に含めたり、クロージャや非同期処理へ捕捉したりできない。送信済みの処理には `close` と同じ後始末の規則を適用し、`Submission` はスコープを出た後も待機できる。

v3 ABIは待機と終了に `reml_profile_gpu_wait_v2` と `reml_profile_gpu_close_v2` を使う。Remlの呼び出しでは `var` に束縛した `Submission` を `wait` に渡せる。

初期の`wait`は、deadlineによって有限化した同期操作であり、effectは`!{gpu}`とする。

待つ操作を並行に進めるときは、呼び出し側で`spawn`する。`Future`を返す別署名は追加しない。

**署名補正の履歴:** 候補にあった`!{gpu, async}`は、予約語`async`をeffect row labelに使う形であり、構文として参照できなかった。[C1の採用決定](decisions/p50-localization-gui-media-gpu-runtime-profile-multi-layer-gap-001-architecture-decision.md)で、上の同期署名へ補正した。

**エラーとavailability:** `GpuError`は、操作が生成するreadonly recordであり、`kind`、`code`、`message`、`context`を持つ。

`GpuErrorKind`のtagは、次の宣言順で0..10に固定する。

```reml
pub type GpuErrorKind =
  | ProviderMissing | Unsupported | Unavailable | Denied
  | InvalidDescriptor | InvalidLimits | InvalidCommands | Busy
  | Timeout | Closed | ProviderFailure
```

`devices`の成功した空リストだけが「providerは利用可能だがdeviceなし」を表す。provider不在、unsupported、unavailable、deniedを空リストへ変換してはならない。

### 型付きバッファと計算

`GpuBuffer<T>` は長さを固定した一意所有のGPUバッファである。現在の転送と計算は `GpuBuffer<f32>` を扱う。バッファは作成時の `GpuDevice` ハンドルに属し、同じ物理デバイスを開き直した別ハンドルとの組み合わせも `InvalidCommands` になる。

- `upload` はCPUの `f32[*]` の値を連続したMetal共有メモリにコピーする。元のCPUバッファはその後も使える。 `panic` 効果はCPU側の `Buffer` の借用検査に由来する。
- `zeros` は指定した要素数のMetal共有メモリを確保し、各要素を `0.0 as f32` で初期化する。長さゼロのバッファも作れる。負の要素数や提供元の上限を超える要素数は `InvalidCommands` を返す。メモリを確保できなかった場合は `ProviderFailure` を返す。
- `affine_into` は `dst[i] = src[i] * scale + offset` をすべての要素に適用する。乗算と加算は別々の `f32` 演算として行う。入出力は同じ長さで、別々のGPUバッファを指定する。長さゼロも有効で、計算のディスパッチを省略した `Submission` が返る。処理枠の上限は `submit` と共有する。
- `download` はGPUの値を新しいCPUバッファにコピーする。入出力とも送信中は次の計算や読み戻しで `Busy` を返す。計算が失敗した場合、書き込み先からの読み戻しと、そのバッファを入力にする計算は `ProviderFailure` を返す。後続の計算で同じバッファへの書き込みが成功すると再び読み取れる。
- `Submission` を手放した場合や `wait` が `Timeout` を返した場合も、Metalの処理は完了まで継続する。完了時にバッファの使用状態と処理枠を更新したうえで `wait` の結果を公開する。

転送・ゼロ初期化・計算はmacOS arm64のLLVM AOTで `system` 提供元を使う。`conformance` 提供元では `Unsupported` を返す。`with_device` は両提供元で使える。実行例では長さ0・1・4103のGPU出力をCPUの参照値と全要素で照合する。 [Metalの資源保持](https://developer.apple.com/documentation/metal/mtlcommandbuffer/retainedreferences) · [GPUでアフィン変換](../../../docs/examples/numerics/gpu_affine/README.md)

### macOSのsystem GPU提供元

GPUの `system` 提供元はmacOS arm64のLLVM AOTでMetalのdeviceを列挙する。識別子はMetalのレジストリIDに基づく。初期codecの `reml.gpu.noop/1` は、利用者データを変更せず、提供元が所有する共有バッファへのMetal blitで送信と完了を照合する。実行中の処理は利用者がdeviceやsubmissionの所有を手放しても完了までキューを保持し、完了時に処理枠を返す。生成された実行物はsystem選択を伝える起動ABI v2を要求し、ビルド結果はLLVM IR上の選択とリンクの成功を確認して `real_os_verified` を記録する。 [Metalのコマンドバッファ](https://developer.apple.com/documentation/metal/mtlcommandbuffer)

## `profile.gui`

GUI の API は、Application と Window の作成、Clipboard とアクセシビリティの照会、イベント処理、通知、終了を扱う。

```reml
pub fn application(options: &ApplicationOptions)
  -> Result<Application, GuiError> !{gui}
pub fn clipboard(application: &Application)
  -> Result<Clipboard, AvailabilityError> !{gui}
pub fn accessibility(window: &Window)
  -> Result<AccessibilityTree, GuiError> !{gui}
```

### Application の作成条件

`ApplicationOptions`は、`identifier`、`display_name`、`background`を持つ利用者構築recordである。

`application`は、identifierが次のいずれかに該当する場合に拒否する。

長さは文字数ではなくUTF-8 bytesで数える。

| 拒否条件 | 境界 |
| --- | --- |
| 空 | 長さ0 byte |
| NULを含む | 長さにかかわらず拒否 |
| 過長 | 255 bytesを超える |

`Application`はcopy不能なunique resourceである。

作成threadに固定され、同一provider generationでprimary instanceは1件だけとする。

同じ提供元に生存中のprimary instanceがある場合は `LimitExceeded` と `profile.gui.primary_active` を返す。`display_name` の空文字列と長さの扱いは引き続き確認する。 課題 F176

### 子資源とスナップショット

Applicationの生存期間を保持する子resourceと、取得後に独立して読めるsnapshotを区別する。

| 型 | Application・Windowとの関係 |
| --- | --- |
| `Window`、`Clipboard` | Application leaseを保持するopaque child resource |
| `AccessibilityTree` | Windowから独立したreadonly snapshot。`root_role`、`node_count`、`generation`、`text`を持つ |

`accessibility`が返すsnapshotは、最大4,096 node、UTF-8 text 1 MiBに制限する。

作成後にWindowを閉じても、既存snapshotは読める。その読取りのためにWindowや環境のtreeを再照会しない。

**所有権と失敗:** `clipboard`のApplication引数と`accessibility`のWindow引数は、呼出中だけborrowする。

公開型の `&` とABIの借用指定は対応する。この2操作の呼び出し後も引数のハンドルを利用できる。

`GuiError`は、操作が生成するreadonly recordであり、`kind`、`code`、`message`、`context`を持つ。

`GuiErrorKind`のtagは、次の宣言順で0..8に固定する。

```reml
pub type GuiErrorKind =
  | ProviderMissing | Unsupported | Unavailable | Denied
  | InvalidOptions | WrongThread | Closed | LimitExceeded
  | ProviderFailure
```

`application`と`accessibility`は`GuiError`を返す。`clipboard`のavailability failureは、既存の[`std.errors.AvailabilityError`](../../../libraries/std/errors/reference.md#33-availability-error)へ射影する。

wrong thread、GUI session不在、permission拒否、provider不在を区別し、headless環境や別profileへfallbackしてはならない。

clipboardのエラーは `profile.gui.*` のcodeと、`reml-profile-gui` のprofileを保持する。存在しない提供元は `ProviderMissing`、一時的な機能の利用不能は `TemporarilyUnavailable`、提供元の結果を確定できない場合は `Indeterminate`、OSによる拒否は `PolicyDenied` を理由に持つ。間違ったスレッドと終了済みハンドルは、それぞれ `profile.gui.wrong_thread` と `profile.gui.closed` で表す。 課題 F177

<a name="gui拡張とmedia-profile"></a>

### ウィンドウ、イベント、通知、終了

`reml-profile-gui@0.1.x` は [導入条件の表](#artifact-identity) の ABI v3 を使う。窓とイベントの型を追加したため、依存する成果物は再生成する。

デコーダーの操作と型は [`profile.media`](#profilemedia) を参照する。

```reml
pub fn window(application: &write Application, options: &WindowOptions)
  -> Result<Window, GuiError> !{gui}
pub fn events(application: &Application)
  -> Result<EventStream<GuiEvent>, GuiError> !{gui}
pub fn dispatch(application: &write Application, event: &GuiEvent)
  -> Result<(), GuiError> !{gui}
pub fn notify(application: &Application, notification: &Notification)
  -> Result<(), GuiError> !{gui}
pub fn close(application: Application) -> Result<(), GuiError> !{gui}
```

**所有権と終了:** 次の表は第1引数の所有権を示す。

共有借用と可変借用は呼出中だけ有効であり、公開型に `&` または `&write` を記す。可変借用の引数には `var` の束縛を渡せる。

| 操作 | 第1引数 | 所有権と終了条件 |
| --- | --- | --- |
| `window`、`dispatch` | `Application` | mutable borrow |
| `events`、`notify` | `Application` | borrow |
| `close` | `Application` | 成功・失敗のどちらでもconsumeし、子resourceを終端にする |

**GUIの型と制限:** `WindowOptions`は`title`、`width`、`height`、`visible`を持つ利用者構築recordである。

`Notification`も利用者構築recordであり、`title`、`body`を持つ。

| 対象 | 制限・規則 |
| --- | --- |
| windowの各辺 | 1以上、16,384以下 |
| notificationのtext | titleとbodyを合わせて65,536 UTF-8 bytes以下 |
| `EventStream<GuiEvent>` | copy不能なopaque child resource。Application leaseを保持し、単一active streamとする |
| event queue | 通常入力は発生順に256件。超過時は `LimitExceeded` と欠落通知。閉鎖と描画には別枠を用意する |

`close` のすべての結果で、子WindowとEventStreamを終端にする。別スレッドからの `close` は `WrongThread` を返し、論理的な終端を直ちに反映する。所有スレッドで次にGUI操作を実行するとき、または所有スレッドの終了時に、残る資源を解放する。

`GuiEvent`のtagは`Wake=0`、`CloseRequested=1`、`RedrawRequested=2`とする。

`notify`はApplicationをconsumeせず、権限拒否を`Denied`として保持する。

macOS と Linux の GUI `system` 提供元を含む実行物は起動 ABI v4を要求する。v4は同じ実行物で選んだGPUとmediaの提供元も保持する。

同時に2本目のEventStreamを取得しようとすると `LimitExceeded` と `profile.gui.event_stream_active` を返す。先に取得したEventStreamを破棄すれば、新たに取得できる。

WindowOptionsのtitle制限の根拠は、options条件の課題 F176で併せて確認する。

### イベント受信と描画

[実行例](../../../tools/reml/tests/fixtures/graphics/system-canvas.reml) ・ [描画の構築手順](../../../libraries/native/README.md#描画の構成) ・ [公開シンボル](../gui/reml-profile-gui.json)

```reml
pub fn window_key(window: &Window) -> Result<WindowKey, GuiError> !{gui}
pub fn controls(window: &Window, items: &List<GuiControl>) -> Result<(), GuiError> !{gui, write}
pub fn compose(canvas: &write Canvas, nodes: &List<GuiNode>) -> Result<(), GuiError> !{gui, write}
pub fn layer(canvas: &write Canvas, key: int) -> Result<(), GuiError> !{gui, write}
pub fn tree(window: &Window, nodes: &List<GuiNode>) -> Result<(), GuiError> !{gui, write}
pub fn activate(window: &Window, key: int) -> Result<bool, GuiError> !{gui, write}
pub fn receive(stream: &EventStream<GuiEvent>, timeout_ms: int) -> Result<GuiMessage, GuiError> !{gui}
pub fn redraw(window: &Window) -> Result<(), GuiError> !{gui}
pub fn request_close(window: &Window) -> Result<(), GuiError> !{gui}
pub fn set_revision(window: &Window, revision: int) -> Result<(), GuiError> !{gui, write}
pub fn resolve_close(window: &Window, request: &GuiMessage, accept: bool) -> Result<bool, GuiError> !{gui}
pub fn select_renderer(window: &Window, renderer: GuiRenderer) -> Result<GuiSelection, GuiError> !{gui}
pub fn fill(canvas: &write Canvas, rect: &PaintRect) -> Result<(), GuiError> !{gui, write}
pub fn paint_image(canvas: &write Canvas, item: &PaintImage) -> Result<(), GuiError> !{gui, write}
pub fn paint_text(canvas: &write Canvas, item: &PaintText) -> Result<(), GuiError> !{gui, write}
pub fn paint_scene(canvas: &write Canvas, item: &PaintScene) -> Result<(), GuiError> !{gui, write}
pub fn configure_game(window: &Window, hz: int, bindings: &List<GameBinding>) -> Result<(), GuiError> !{gui, write}
pub fn game_frame(window: &Window, stream: &EventStream<GuiEvent>, paused: bool) -> Result<GameFrame, GuiError> !{gui}
pub fn stop_game(window: &Window) -> Result<(), GuiError> !{gui}
```

`receive` の待ち時間はミリ秒で指定する。0 は待たずに1回、正数は指定時間まで、−1 は通知まで待つ。それ以外は `InvalidOptions`。通知がない場合は `GuiMessageKind.Empty`、アプリの終了後は `End`、失敗は `Err` を返す。通知には発生順の `sequence` と、`window_key` で照合する `window_id` と `generation` がある。窓に属さない通知では両方0。種類ごとの追加フィールドを次に示す。使用しない値は0、偽または空文字列とする。

| `GuiMessage.kind` | 追加フィールドと動作 |
| --- | --- |
| `Wake`、`Redraw` | 起床と再描画。窓単位で再描画をまとめる |
| `Resize`、`Focus` | 物理画素の `width`、`height` と `scale`、または `focused` |
| `KeyDown`、`KeyUp`、`Command` | `code`、`modifiers`、`characters`、`repeat` または編集コマンドの `code` と `extend`。macOS の共通入力ビューは押下と解放を別に通知し、解放を文字入力に渡さない |
| `PointerDown`、`PointerMove`、`PointerUp` | `pointer_id`、`x`、`y`、`button`、`clicks`、`modifiers`。同じ窓・ポインターでボタンと修飾キーも同じ連続移動だけを集約する |
| `Scroll` | `x`、`y`、`dx`、`dy`、`precise`、`modifiers` |
| `Edited` | `code` に入力欄の安定キー、`characters` に最新の確定本文を返す。選択や未確定文字のみの変更時は送らない |
| `Activated` | `controls` に渡した非負の部品キーを `code` で返す。ポインターやキーの生入力とは別に1操作につき1回だけ処理する |
| `InputLost` | `lost` 件が欠落。押下と捕捉を解除し、受信側も入力状態をリセットする |
| `CloseNotice` | `dispatch` で送った窓番号のない通知。閉鎖への回答には使えない |
| `CloseRequest`、`Closed` | 閉鎖要求は `serial`、`revision` 付き。確定は別通知 |

[Events](../../../libraries/packages/reml-gui/events.reml) の `receive` は1回の受信結果を `Delivery` に変換する。`game_frame` の場合は `Events.decode(frame.event)` で同じ変換を行う。`belongs_to` は窓 ID と世代を照合する。`body` の `Notice` は上表の19種類をそれぞれの付随情報だけで表す。`KeyDown(Key)` の文字列はキーに伴う情報。確定本文は `Edited(key, text)` から受け取る。`CloseRequest(Ticket)` は窓 ID・世代・通番・本文版を保持し、`Events.reply` に渡す。

[重ね描画](../../../tests/examples/gui/layers.reml) の `Gui.Image` と `Gui.CanvasView` は `with_frame` 内で `compose` に配置を渡し、`layer` で指定したキーの領域に後続の命令を記録する。原点は部品の左上。祖先のクリップと部品の範囲をともに適用する。画像はそのフレームの終了または中断まで保持し、借用した描画先や利用者の関数を OS に保存しない。

`tree` は先行順で根を1個だけ受け取る。`GuiNode` は `kind, children, width, height, padding, gap, grow, offset, key, align` が非負の `int`、`label` が `string`、`enabled` が `bool`。`kind` は順に0が文字、1がボタン、2が横、3が縦、4が重ね合わせ、5が空き、6が縦スクロール、7が1行入力。8の画像と9の任意描画は `compose` 専用で、正の固有キーと空でない代替ラベルを要求する。スクロールと入力欄には正の固有キーが必要。入力欄の本文は UTF-8 で最大65536バイト。スクロールは初期値を変更すると指定位置に戻り、他の再構築では同じキーの現在位置を表示可能範囲に収める。`children` は直接の子の数。全体で最大4096ノード、深さ128。`align` は横と縦で0が先頭、1が中央、2が末尾。`offset` はスクロールのみに指定する。`controls` と同じ描画・入力・操作配送を使う。`tree` は v4 で追加し、Wayland の実行確認は別に管理する。

[チケットの例](../../../tools/reml/tests/fixtures/graphics/system-tickets.reml) の `View<Msg>` は利用者が定義する型。`controls` には `key: int`、`label: string`、`button: bool`、`enabled: bool` を持つ `GuiControl` を縦の表示順に渡す。ラベルは改行と NUL を含まない1行。一つの窓内でキーを重複させない。同じキー・役割を保つと、表示を更新しても押下状態とフォーカスが残る。`activate` は表示中で有効なボタンを指定すると `Activated` を発生させて真を返す。部品を表示するだけでは発生しない。キーが重複した場合は `profile.gui.duplicate_key` と `context` 内の `key` を返す。`Activated` を受信した窓で次に `controls` が成功した時点で新しい操作表に切り替え、同じ窓のキューに残る旧画面の `Activated` を破棄する。操作を受信する前の再描画、別の窓、閉鎖要求には適用しない。現在の提供元は共通描画を組み込んだ macOS arm64 と Linux GNU arm64 の実窓。`REML_GUI_ACCESSKIT_DIR` を設定した構成では同じ部品を支援技術にも公開する。

編集を反映したら `set_revision` で非負の本文版を設定する。保留中の要求は窓ごとに一つ。`resolve_close` は通知の窓 ID、世代、要求番号、本文版を照合し、回答を適用した場合に真を返す。古い回答や重複回答は偽。確認中に版が変わっていれば承認せず取り消す。利用者が保持するハンドルから確定済みの窓は操作できない。

`with_frame(window) <| canvas => { … }` の本体は `&write Canvas` を受け取り `Result<T, GuiError>` を返す。呼び出し全体の戻り値は同じ型で、`gui` と本体の効果が必要。Canvas を返す、保存する、非同期処理で捕捉することはできない。`fill` は `PaintRect` の整数フィールド `x`、`y`、`width`、`height`、`argb` を読む。原点は左上、寸法は非負の論理座標、色は乗算前の32ビット ARGB。本体の成功時だけ命令列を提示する。失敗、取消、窓の世代や寸法の変化による失効時には提示しない。コールバックの実行中は C の描画先や所有表のロックを保持しない。

最初の描画前に一度だけ `GuiRenderer.Cpu`、`Gpu`、`Auto` を指定できる。指定を省略した通常の窓は CPU。`GuiSelection.renderer` に実際の方式、`reason` に `requested`、`auto_gpu`、`gpu_unavailable` のいずれかを返す。明示した `Auto` だけが GPU 利用不能時に同じ実窓の CPU を選ぶ。権限拒否や運転中の喪失では切り替えない。描画には `gui` 権限が必要で、汎用 GPU 計算の `gpu` 権限は付与されない。描画機能を組み込まない構成では `ProviderMissing`。仮想提供元は実窓を作らない。

macOS と Linux の移設試験用に EGL と GLES を同梱する場合、ホストは `Gui.application` で権限を検査した後、実行物と同じ場所の `lib` 内の各ファイルをビルド時の SHA-256 と照合する。macOS は `libEGL.dylib` と `libGLESv2.dylib`、Linux は `libEGL.so`、`libGLESv2.so`、`libvulkan.so.1` が対象。欠落、シンボリックリンク、内容の相違は `ProviderFailure`（`profile.gui.angle_integrity`）。この場合は描画方式の選択前に失敗する。開発時に指定した絶対パスを使う構成とはビルド時に分け、Reml のコードや起動時の環境変数から読み込み先を変更する API は提供しない。試験用の構成 を参照。macOS arm64 は 固定ソースから構築した Metal 版 で3例の移設まで確認した。署名は開発用に限る。Linux GNU arm64 は 同じソースから構築した Vulkan 版 と同梱の Vulkan ローダーを用い、Ubuntu 仮想端末の Weston と Mesa のソフトウェア実装で3例の移設と起動を確認した。物理 GPU と署名済み配布物は未検証。

[実窓の例](../../../tools/reml/tests/fixtures/graphics/system-canvas.reml) は、キー入力またはクリックで矩形の位置を切り替える。操作を待つ間は `receive(stream, -1)` を使う。[公開 AOT 試験](../../../tools/reml/tests/profile_gpu_gui.rs) は同じ例の `start(true)` で起床、再描画、閉鎖を順に実行する。描画中に `std.time.instant_now` を使うなら `time`、`std.io.fs.metadata` を使うなら `io` と `io_blocking` の効果も必要。起動時の `gui` は `time`、`io.fs.read`、`gpu` に対する付与を含まない。

### ゲームの実行ループと埋め込み

[Reml のゲーム例](../../../tools/reml/tests/fixtures/graphics/system-game.reml) は窓と同じアプリの受信口を使い、`game_frame` を繰り返す。この呼び出しがイベント待機を担当する。最初の呼び出しと休止状態の変更時には待機しない。描画方式が未選択ならゲーム用の既定値 `Gpu` を使う。CPU も許可する例では、最初に `select_renderer` で `Auto` を指定する。ゲーム中も他の窓の通知を受け取るので、複数窓を使うときは識別子と世代を照合する。`stop_game` はゲームの表示更新通知と入力を解除する。窓が有効な間は繰り返し呼べる。次の `game_frame` で新しく開始する。窓の破棄時にも解除する。表示更新通知を利用できない場合は `Unavailable`、描画未構成や仮想提供元では `ProviderMissing` を返す。

[Game.run](../../../libraries/packages/reml-game/game.reml) は初回の `game_frame` より前に `configure_game` を呼ぶ。毎秒1〜1000更新（既定60）、割り当ては0〜512組。`GameBinding` の `source` は1〜7が空白・Enter・Escape・左・右・上・下、8〜13がパッドの決定・戻る・左・右・上・下。各入力元は1回だけ指定し、複数の入力元に同じ `action`（1〜512）を割り当てられる。

| `GameFrame` のフィールド | 使い方 |
| --- | --- |
| `event: GuiMessage` | 通常の窓のイベント。更新期限だけで起きたときやパッドの続きは `Empty` |
| `updates: int`、`skipped: int` | この回で適用する固定更新の回数（0〜5）と上限超過で省いた回数。1更新は1/60秒 |
| `draw: bool`、`running: bool` | 表示可能なときに描画する。休止画面を描く場合は更新が停止中でも `draw` は真になる |
| `reset: bool` | フォーカス喪失、全画面変更、休止切替、入力欠落などを受けてアプリ側でも押下状態を解除する |
| `poll: int`、`pending: bool` | 受信の番号と今回の入力が更新待ちかどうか。待ちのある回は提示済みモデルを保管する |
| `ticks: List<GameTick>` | 更新順の `number`、保持中の操作番号 `held`、押下を正、解放を負で表した `edges` と各変化の受信番号 `polls`。後二者は同じ長さで同順。`Game.at_press` はこの番号から押したときの表示を引く |
| `device: int`、`button: int`、`down: bool`、`disconnected: bool` | パッドの接続番号、ボタン番号、押下状態、切断。操作なしなら番号は0。休止中はメニューに必要な操作だけを扱う |

`paint_image` は `PaintImage` の整数 `x`、`y`、`width`、`height`、`scale`、左上から行順の `pixels: List<int>` を読む。幅と高さは各1〜256、整数倍率は1〜64、色は乗算前の32ビット ARGB。画素数が一致しなければ `InvalidOptions`。`paint_text` は `PaintText` の整数 `x`、`baseline`、`size`（1〜1024）、`argb` と1行の `label` を読む。改行や NUL は不可。`fill` とともに記録順に実行し、画像・フォントはフレームごとに解放する。

<a name="立体の場面"></a>

`paint_scene` は描画先全体に立体の場面を描く。先に記録した描画は隠れ、後に記録した描画は手前に重なる。通常は [reml-3d](../../../libraries/packages/reml-3d/README.md) から使う。`PaintScene` の欄を次に示す。数値が有限でない、または個数が合わないときは `InvalidOptions`（`profile.gui.invalid_scene`）。CPU 描画の窓では、提示するときに `Unavailable` を返す。

| 欄 | 内容 |
| --- | --- |
| `view: List<float>` | 世界から視点への 4×4 行列。行優先で16個 |
| `fov_y`、`near`、`far` | 縦の画角（ラジアン、0〜π）と、描く距離の範囲。横は描画先の縦横比から決まる |
| `ambient: float`、`background: int` | 0以上の環境光と、`0xRRGGBB` の背景 |
| `lights: List<float>` | 1個につき7個の数。位置または光へ向かう方向、線形の RGB の強さ、種類（1は全方向、0は平行光）。8個まで |
| `meshes: List<PaintMesh>` | `vertices` は位置と法線の6個ずつ、`indices` は三角形の番号、`instances` は1個につき18個の数（行列の上3行、sRGB の 0〜1 の色、発光、反射、鋭さ） |

`vertices` と `indices` の値が前のフレームと同じなら読み直さない。別の値でも、中身が同じなら GPU へ送り直さない。使われなくなったメッシュは、次の描画で解放する。

以下は [Rust の Game](../gui/src/game.rs) と [実窓例](../../tests/gui_events/game.rs) の動作。音声、永続化する画像 ID、`Scene`、埋め込み用の直接呼び出しは Rust 側で扱う。

- `Game::step` は単調時計の原点からの経過時間を受け取る。更新の既定値は毎秒60回、呼び出しごとの上限は5回。上限を超えた回数を `Stats.skipped` に返す。休止・フォーカス喪失中は更新時間を加算しない。同時刻の入力は該当する更新の直前までに登録する。
- `Game::run` は次の固定更新か入力まで既存の `EventStream` で待機する。`Runner::poll` は待機せず、1回に最大1件の GUI 通知を渡す。アプリが他の窓への通知と閉鎖の応答を扱う。macOS 14 以降の実窓では `CADisplayLink` で表示を許可し、静止時は休止する。再描画要求でも表示できる。IDE の試験ペインは IDE 所有の時刻・入力から `step` を呼ぶ。
- Rust の `Window::request_fullscreen(enabled)` は切り替えを要求し、`Window::is_fullscreen()` が OS の確定済み状態を返す。遷移中もイベントの受信を続ける。Wayland では `xdg_surface.configure` に応答した時点で確定し、解除時にサイズを指定されなければ元の寸法へ戻す。ゲームは切り替えを検出して保持入力を解除し、描画を要求する。
- `Button::Key` は提供元の物理キー番号、`Button::Pad` は接続ごとの機器番号とボタン番号を組にする。macOS の拡張ゲームパッドは A、B、左、右、上、下を順に 1〜6 に割り当てる。Linux の [ジョイスティック入力](../../../libraries/native/libraries/libgamehost/joystick.c) では南・東ボタンと方向キーを同じ順に割り当てる。方向キーのボタンとハット軸が同じ方向を示す場合も1回の押下とする。メニューで消費した押下をゲームへ流さない。フォーカス喪失・全画面切替・入力欠落時に押下を解除する。
- `Scene` は親の平行移動・回転・拡大縮小に子の変換を合成し、兄弟を重なり順の昇順、同値なら追加順で描く。`Assets` で作業スレッドへ送るのは読み取り・復号。完了した ID と世代が一致した場合にだけ UI スレッドで資源を作る。音声の再生・一時停止・再開はアプリが要求し、破棄で再生を止める。macOS の音声対応構成では [音声プロファイル](../audio/reference.md)の `Session` と `Output` を使う。Rust の `Output::pause` は機器の読み出しを止めて供給済みのデータを保ち、`resume` は残りから再開する。休止中は新たに供給しない。旧 `NSSound` は比較用の `LegacySound` として残し、実行中に経路を切り替えない。音声 SDK を指定しなかった macOS の既存構成、Linux の [OpenAL Soft](../../../libraries/native/tests/README.md#ゲーム音声) では従来の Rust の `Sound` を使う。Linux では PCM WAV のモノラル・ステレオ、8・16ビットを受け付ける。音声用のビルドや出力先がないとき、または入力を復号できないときは `Sound::new` が `None` を返す。

### Windows の検証範囲

[Windows の Rust ホスト](../../../libraries/native/tests/README.md#windows-の-rust-ホスト) は開発中の検証用構成。Win32、DirectWrite、IMM32、任意の UI Automation、XInput、WinMM と CPU・ANGLE への接続を検査する。Windows での通常ビルドの `profile.gui` は引き続き対象外。[AOT 試験用構成](../../../libraries/native/tests/README.md#windows-の-gui-aot-試験) では x86_64 MSVC、Reskia、`windows-gui-probe` を組み合わせたときに限り、`system` の `profile.gui` の起動と権限検査を試せる。判定は `not_audited`。Windows 上でのリンクと起動は未確認。

### macOSのsystem GUI提供元

macOS arm64のLLVM AOTで `system` を選ぶと、Quartzのログイン済みGUIセッションを照会し、AppKitでApplicationを作成する。Applicationとネイティブの子資源はメインスレッドが所有する。メインスレッド外からの作成は `WrongThread` を返す。GUIセッションが利用できない場合は `Unavailable` と `profile.gui.session_unavailable` を返す。公開Clipboardはシステムのペーストボードへのopaque handleである。 [Quartzのセッション照会](https://developer.apple.com/documentation/coregraphics/cgsessioncopycurrentdictionary()) [AppKitのペーストボード](https://developer.apple.com/documentation/appkit/nspasteboard)

描画を組み込む構成では `libwindowhost` が窓と入力ビューを所有し、`accessibility` は同じ窓の役割、子要素、ラベルやタイトルを照会する。通常構成では Rust が AppKit の窓を所有し、終了と更新をアプリ単位で通知する。どちらも UI スレッドでイベントを取得する。 [AppKitのウィンドウ](https://developer.apple.com/documentation/appkit/nswindow) [アクセシビリティプロトコル](https://developer.apple.com/documentation/appkit/nsaccessibilityprotocol)

`notify` は実行物のアプリケーションバンドルの既存の通知権限を照会し、許可済みの要求をUserNotificationsへ渡す。未許可の場合は `Denied` を返す。通知を受け付けられる識別子付きバンドルがない場合は `Unavailable` と `profile.gui.notification_bundle_required` を返す。 [macOSの通知API](https://developer.apple.com/documentation/usernotifications/unusernotificationcenter)

### Linux の Wayland 提供元

Linux GNU arm64 の LLVM AOT で、Wayland と Reskia を組み込んだ `system` 提供元を使える。[高水準版の試験](../../../libraries/native/tests/README.md#high-wayland)で確認した `tree`、`compose`、`layer`、`configure_game`、`game_frame` を含めて24操作を [操作別の対象](../../../runtime/profiles/gpu-gui/api/catalog.rs) に記載する。対応するランタイムとリンクに同じ `REML_GUI_RESKIA_BUILD_DIR` を指定する。[検証手順](../../../libraries/native/tests/README.md#linux-gnu-arm64-の公開-aot) を参照。対象は `profile.gui` のみ。ハードウェアや OS の異なる構成、`conformance`、`profile.gpu` と `profile.media` には適用しない。

[AccessKit C を組み込む構成](../../../libraries/native/tests/README.md#linux-gnu-arm64-の-at-spi) では、`controls` と `tree` が表示する部品の名前、役割、有効状態、窓に対する論理矩形と操作を AT-SPI に公開する。[横並びのチケット](../../../tests/examples/gui/tickets_high.reml)では、二つのボタンの座標、操作の有効状態、割引表示を AT-SPI から確認し、Orca、Enter、ポインターで操作した。操作通知は Wayland の待機処理で受け取り、対象が有効ならポインターやキーと同じ `Activated` を送る。これは他の要素を照会する `accessibility` とは別の機能で、同操作の対応判定は変わらない。

起動には GUI の権限と Wayland セッションが必要。窓と入力を所有する UI スレッドがイベントを受信し、CPU では Reskia の画素を共有メモリで提示する。接続できない場合は `Unavailable` と `profile.gui.session_unavailable` を返す。未接続の `clipboard` は `AvailabilityError`、`notify` と `accessibility` は `GuiErrorKind.Unsupported` で、いずれもコードは `profile.gui.unsupported`。部品の `activate` はアプリケーション内の操作であり、OS の読み上げ機能を通した操作とは区別する。

CPU 描画で2枚の共有バッファがどちらも使用中の間は、最新の画素と未提示の変更範囲を窓ごとに保持する。イベント処理でバッファが戻ると、同じ窓・寸法のままなら提示する。描画本体を再度呼ばず、閉鎖や倍率変更の前の画像は送らない。`with_frame` の成功は描画の完了を示す。実際の画面への反映を待つものではない。

### Window 作成経路の履歴

[初期sliceの決定](decisions/p50-localization-gui-media-gpu-runtime-profile-multi-layer-gap-001-architecture-decision.md)には、公開Window constructorがなかった。

そのsliceでは、`accessibility`のAOT fixtureに限り、非公開conformance helperで仮想Windowを生成する。

このhelperをReml API、artifact route、canonical manifestへ公開してはならない。

[後続の採用決定](decisions/p50-localization-gui-media-gpu-runtime-profile-multi-layer-gap-002-architecture-decision.md)では、同じGUI ABIの後方互換拡張として公開`window`を追加した。

## `profile.media`

`reml-profile-media` を解決してから、デコーダーを列挙・作成し、入力を処理する。`decoder` のオプションは明示する。`finish` は同じ media ABI に追加された終了操作である。 [採用決定](decisions/p50-localization-gui-media-gpu-runtime-profile-multi-layer-gap-003-architecture-decision.md)

```reml
pub fn decoders(format: &MediaFormat)
  -> Result<List<MediaDecoderInfo>, MediaError> !{media}
pub fn decoder(format: &MediaFormat, options: &DecoderOptions)
  -> Result<MediaDecoder, MediaError> !{media}
pub fn decode(decoder: &write MediaDecoder, input: &bytes)
  -> Result<List<MediaFrame>, MediaError> !{media}
pub fn finish(decoder: MediaDecoder)
  -> Result<List<MediaFrame>, MediaError> !{media}
```

### 入力、デコーダー、フレーム

`decoders` と `decoder` は `MediaFormat` を呼び出しの間だけ共有借用する。`decode` はデコーダーを可変借用し、失敗時も借用を元に戻す。`finish` は成否にかかわらずデコーダーを消費する。

利用者が構築する入力と、提供元が返す記述子・フレームを区別する。

| 型 | 役割とfield |
| --- | --- |
| `MediaFormat` | 利用者構築record。`mime_type`、`codec` |
| `DecoderOptions` | 利用者構築record。`max_input_bytes`、`max_frames_per_call` |
| `MediaDecoderInfo` | provider生成readonly descriptor。`id`、`name`、`format`、`codec`、`max_input_bytes`、`max_frames_per_call` |
| `MediaFrame` | decoderから独立したowned readonly record。`format`、`data`、`timestamp_micros`、`key_frame`。decoder leaseを保持しない |

`MediaDecoder`はcopy不能なunique resourceである。

`decode` は入力処理の開始前に拒否した場合、同じデコーダーに修正した入力を渡して再試行できる。失敗時は、入力を保持したり部分frameを公開したりしてはならない。

`finish`は、providerに残る最終frameを順序どおりすべて含むowned listを返してdecoderを終端にする。

最終drainより前にdecoder ownerを一度だけ取り出すため、codec failureやpanic境界を含め、成功・失敗とも終端になる。

失敗時に部分frameを公開してはならない。

無効または既にconsume済みのhandleは`Closed` / `profile.media.closed`となる。

### メディアのエラーと利用可否

`MediaError`は`kind`、`code`、`message`、`context`を持つ。

`MediaErrorKind`のtagは、`ProviderMissing`、`Unsupported`、`Unavailable`、`Denied`、`InvalidFormat`、`InvalidOptions`、`InvalidInput`、`LimitExceeded`、`Closed`、`ProviderFailure`の宣言順で0..9に固定する。

`decoders`は、利用可能なproviderに該当formatのdecoderがない場合に、成功した空リストを返す。

providerのavailability failure（不在、unsupported、unavailable、denied）を空リストへ変換してはならない。

### 検証用メディア提供元

conformance providerは`reml.media.echo/1`だけを受理する。上限は次のとおりである。

| 対象 | 上限 |
| --- | --- |
| 入力 | 1 MiB |
| 1回のframe数 | 16 |
| 1 frame | 16 MiB |

このecho providerは、`decode`呼出をまたぐ部分入力をbufferしない。そのため正常な`finish`は空のowned listを返す。

**実装との照合:** conformance runtimeがoptionsの0を拒否する条件と、受理するMIMEの限定を、規範上どこに位置付けるかは課題 F179で確認する。上限の記述だけから、未決定の下限やMIME条件を補わない。

### macOSのsystem media提供元

macOS arm64のLLVM AOTでは `system` 提供元がImageIOを照会し、利用できる静止画デコーダーを返す。対応する `(mime_type, codec)` は `("image/png", "png")` と `("image/jpeg", "jpeg")`。起動ABI v3がmediaの選択を保持し、同じ実行物のGPU選択も保持する。ビルド結果はLLVM IRで起動ABIと選択を確認し、リンク成功後に `real_os_verified` を記録する。 [ImageIOの画像入力API](https://developer.apple.com/documentation/imageio/cgimagesource)

`max_input_bytes` は1以上1 MiB以下で、分割入力は1画像分の合計に適用する。`max_frames_per_call` は1とする。`decode` は途中までの画像を保持して空リストを返せる。デコーダーは入力上限で拒否した呼出より前に受理したデータを保持する。途中の画像を完結できない状態で `finish` すると `InvalidInput` を返す。

出力は `mime_type = "application/x-reml-rgba8"`、`codec = "reml.media.rgba8-premultiplied/1"`。先頭8バイトは、幅と高さをこの順に格納したリトルエンディアンの32ビット符号なし整数である。後続は上の行から順に並べたsRGBのRGBA8画素で、各行にパディングを入れない。RGBはアルファで事前乗算する。`timestamp_micros` は0、`key_frame` はtrueとする。8バイトのヘッダーを含む出力が16 MiBを超える場合は、ラスタライズ前に `LimitExceeded` と `profile.media.frame_limit` を返す。

<a name="providerとtarget"></a>

## 提供元と対応する実行先

初期実装のsuccess証拠は、明示解決された決定的in-process conformance artifactに対するものである。

このproviderは仮想device、application、window、clipboard、アクセシビリティtree、echoデコーダーを提供する。

ビルド結果の `runtime_profiles` は、参照したパッケージと選択した提供元に加え、OS、CPU、実行方式、検証状況を記録する。

| 検証状況 | 対象と証拠 |
| --- | --- |
| `conformance_verified` | macOS arm64・LLVM AOTで仮想デバイス、仮想ウィンドウ、echoデコーダーを検証済み |
| `real_os_verified` | macOS arm64・LLVM AOTの `system`。MetalでGPUを列挙し、AppKitでGUI資源を扱い、ImageIOでPNGとJPEGを処理する |
| `not_audited` | Linux GNU arm64 の Wayland 提供元全体（v4 の5操作を含む24操作を確認、3操作は未対応）、または選択した実OS提供元に必要な起動ABIをビルド時に確認できない場合。実行時に提供元がない場合は `ProviderMissing` を返す |
| `unsupported` | 現在の提供元の対象外。Wasm配布では、ビルド時にAPIと対象を示す `profile.target.unsupported` を返す |

実行時に対象外と判断した場合は `Unsupported`、起動情報を確認できない場合は `Unavailable`、必要な権限が付与されていない場合は `Denied` を返す。利用可能な提供元がGPUまたは指定形式のデコーダーを正常に照会し、該当項目がなければ `Ok([])` を返す。
