# `std.audio`

機器なしのミキサー、機器への入出力、曲の再生、録音、音の合成を扱う低水準の操作である。多くのアプリでは [reml-sound](../../packages/reml-sound/README.md) を使う。[高水準 API の選び方](../../../docs/guides/sound.md)を参照。

公開する25型と36操作の[宣言](api/values.rs)に、効果、所有権、C シンボルを書いている。[実装](src/mod.rs)は[外部ライブラリの miniaudio](../../vendor/miniaudio/README.md) を使う。試験の手順は[別のページ](README.md)にある。

## 導入と権限

`use std.audio as Audio` で使う。依存パッケージの指定は要らない。

すべての操作に `audio` 効果がある。`offline` で開いたセッションでは、メモリ上の WAV を含む処理に権限が要らない。ほかは、操作ごとに次の権限を起動時に渡す。

| 権限 | 操作 |
| --- | --- |
| `audio.output` | `connect_output` |
| `audio.input` | `start_input` |
| `io.fs.read` | `open_track` |
| `io.fs.write` | `save_take`、`write_chunk` |

どれも `stable` で渡す。不足すると `Denied` を返し、機器もファイルも開かない。

## 機器の選び方

環境変数 `REML_AUDIO_DEVICE` で、起動ごとに入出力先を選ぶ。プログラムからは選べない。

| 値 | 入出力先 |
| --- | --- |
| 指定なし、空、`system` | OS の既定の機器。上の権限が要る |
| `virtual` | 試験用の仮想の機器。音を出さず、無音を録る。`audio.output` と `audio.input` は要らない |
| そのほか | 機器を開かず、`NoDevice` を返す |

実機を開けないときに、仮想の機器へ自動で切り替えることはない。AOT と MIR は同じ規則に従う。`reml run` と `reml test` では、`reml` を起動する環境に設定する。プログラムに環境変数を渡す `--env` では選べない。

## Reml パッケージの時間とセッション

[reml-sound](../../packages/reml-sound/README.md) の `with_offline`、`with_output`、`with_input` は、生成に成功したセッションを排他借用で本処理に渡す。出力の接続失敗、本処理の成功・失敗のいずれでも所有者が一度だけ閉じる。`SessionError.Both` は本処理と終了の順で失敗を保持する。

`Sound.ms`・`sec` は音声内の非負の相対時間を指定するための整数単位。`std.time.Duration` の時計や待機操作には依存しない。`length` は `FrameCount`、`at` は原点からの `Frame` に変換する。負数、未対応の周波数、符号付き64ビットに収まらない結果は変換時に拒否する。端数は絶対位置ごとに切り捨て、区間数に比例した丸め誤差を防ぐ。`Music.clock(rate, Music.bpm(n))` は1〜1,000 BPM。時間を変える場合は `Transport` を使う。

`Graph.khz` は Hz に換算する。`Graph.level` は `Sound.db` を受け、`Graph.gain` は倍率を受ける。非有限値や範囲外の値は従来どおり準備時に拒否する。`output_with_tail` は包絡線の終端、インパルスの1フレーム、反射間隔と回数、合流する両経路の最大長から有限長を求める。発振器やローパスの後で終端が確定していなければ `UnknownEnd`。明示長の `output` は推定せず指定を使う。いずれも下記のノード検査は省略しない。

## 区間ごとの書き出しと再生

`write_chunk(session, path, frames, last)` はオフラインの1〜65,536フレームを送り、その区間で振幅を制限した標本数を `Result<int, AudioError>` で返す。`audio`・`io`・`io.blocking` 効果と `io.fs.write@stable` が必要。同一セッションで同じパスに連続して送る。最後の `last: true` で PCM16 の WAV ヘッダーを確定し、同じディレクトリの一時ファイルで保存先を置き換える。途中の失敗と未確定のセッション終了では一時ファイルを破棄する。録音の `save_take` は既存ファイルを置き換えない。

`queue_output(session, frames)` は出力を接続したセッションで指定分を送るまで制御側で待ち、`Result<(), AudioError>` を返す。`wait_output` と同じ進捗監視を行い、キューに音が残った状態で次の区間を準備できる。最後だけ `wait_output(session, 0)` で消費を待つ。どちらの操作も機器コールバックから呼ばない。

## 機器なしの操作

`AudioFormat` は `rate`、`channels`、`voices`、`buses`、`clips` の整数レコード。44,100・48,000 Hz、1・2 チャンネルに対応する。発音枠、バス、素材枠の個数は正の値を指定する。`AudioCue` の `start` と `fade` の単位はフレーム。`gain` は非負の倍率、`pan` は −1〜1、`repeat` はループの有無、`bus` は0から始まるバス番号。

以下の戻り値はすべて `Result<成功型, AudioError>`。セッションを操作する間は排他的に借用し、位置の照会だけは共有借用できる。

| 操作 | 成功型 | 規則 |
| --- | --- | --- |
| `offline(format)` | `AudioSession` | 位置0のミキサーと有界の命令・通知領域を確保する |
| `decode(session, wav)` | `AudioClip` | 借用した `Bytes` の PCM 16 bit WAV をセッションの形式へ変換する |
| `play(session, clip, cue)` | `AudioVoice` | 素材を借り、発音と終了通知を予約する。ID を捨てても再生は続く |
| `stop(session, voice, frame)` | `()` | 指定した絶対位置で停止する。未開始で現在位置なら取り消す |
| `stop_all(session)` | `()` | 予約済みのものを含めて停止する |
| `next_frame(session)` | `int` | 次に処理できるフレーム位置を返す |
| `poll(session)` | `Option<AudioNotice>` | `voice`、`frame`、`kind` を返す。通知がなければ `None` |
| `render_wav(session, frames)` | `AudioRender` | 現在位置から指定長を処理する。`wav` は `Bytes`、`clipped` は制限した標本数 |
| `release(session, clip)` | `()` | 素材の登録を解除し、この呼び出しに渡した参照を消費する。発音中の PCM は保持する |
| `close(session)` | `()` | セッションを消費し、予約の停止後に資源を解放する |
| `apply_mix(session, layers)` | `()` | `List<AudioLoop>` のキーごとに短いループを照合し、変更を一括で受理する |
| `bus_gain(session, bus, gain)` | `()` | バスの基準音量を非負の線形倍率で設定する |
| `duck(session, bus, envelope)` | `()` | `AudioDuck` の `db`、`attack`、`hold`、`release` を指定し、一時的に基準音量を下げる |

`AudioClip` は同じセッションの複数のレイヤーで共有できる。登録を解除すると、共有した他の参照から新しく発音する操作も `StaleId` になる。`AudioLoop` は整数の `key`、`clip`、`bus`、`exit_fade` を持つ。キーと素材とバスが同じなら再生位置を維持する。キーの重複や一時的な発音枠の不足で変更が失敗した場合は以前のミックスが残る。時間の単位はフレーム。`db` は0以下を指定する。

`AudioEventKind` は `Started`、`Ended`、`Stopped`、`Cancelled`。終端通知を取り出すと発音枠が空く。処理区間・量子化・標本化周波数の変換は [libaudiomix](../../native/libraries/libaudiomix/README.md) と共通。

## 機器への出力

出力先は[起動時の指定](#機器の選び方)で決まる。実機では `audio.output@stable` を検査してから OS の既定の機器を開く。許可されていないときは `Denied`、出力先がないときは `NoDevice` を返す。入力は開かない。

| 操作 | 成功型 | 規則 |
| --- | --- | --- |
| `connect_output(session)` | `()` | 現在位置を維持して出力先を接続する。二重接続は `Invalid` |
| `pump(session, limit)` | `int` | 待たずに最大 `limit` フレームを供給し、受理された数だけ位置を進める。空きがなければ0 |
| `wait_output(session, length)` | `()` | 追加で `length` フレームを処理し、機器のコールバックが供給済みの全フレームを受け取るまで制御側で待つ。0なら待機だけを行う |
| `disconnect_output(session)` | `()` | 機器を止めて未受領の出力を破棄する。再接続時に処理済みの位置は巻き戻さない |

接続中に `render_wav` は呼べない。`stop` はミキサーに対する予約なので、すでに供給した音声は変更できない。`close` は出力も解放する。機器中断は `Interrupted`、待機中に2秒間進まなければ `TooLate` を返す。コールバックの受領とスピーカーから音が出る時刻は区別する。

[公開 CLI の試験](../../../tools/reml/examples/gui_build/tests.rs)では機器なし、仮想機器、実機の許可なしを区別する。MIR は `REML_AUDIO_MINIAUDIO_DIR` と `orc-jit` を指定して作成した CLI で [Rust の変換処理](../../../compiler/execution/src/engines/mir_audio.rs)を使う。音声を組み込んでいない CLI では、どの操作も `Unavailable` を返す。

## 長い曲

`wait_output` では、制御側で次の読み取り区間を最長2秒待つ。読み取りの失敗や時間切れは呼び出し側に返す。待たない `pump` の欠落規則とは区別する。曲の長さによらず、復号用のキューは2,048フレームの区間を3個まで保持する。処理中の区間と読み取り側の作業領域は別に確保する。

`AudioTrack` はセッションに属するプレーヤーの ID。現在の実装ではセッションごとに1曲を扱う。短い音と同じ PCM 16 bit WAV を使い、曲の位置と長さはセッションの標本化周波数で数える。以下は `Result` の成功型を示す。

| 操作 | 成功型 | 動作 |
| --- | --- | --- |
| `open_track(session, path)` | `AudioTrack` | 通常ファイルのパスを文字列で受け取る。`audio`、`io`、`io.blocking` 効果と `io.fs.read@stable` が必要。最初の区間の準備後に旧曲を置き換える。失敗時は元の曲を保つ |
| `track_position(session, track)` | `AudioPosition` | `frame` は次に読む位置、`length` は全長、`paused` は休止状態。`missing` は累計の欠落数。`gap_start` と `gap_length` は直近の欠落の先頭と長さ。未発生時はどちらも0 |
| `pause_track(session, track, paused)` | `()` | 曲の位置だけを保持する。短音とセッション時刻は進む |
| `seek_track(session, track, frame)` | `()` | 0から全長までの範囲で移動し、古い位置の先読みを破棄する |
| `remove_track(session, track)` | `()` | 読み取りを終了する。交換後、除去後と `stop_all` 後の ID は `StaleId` |

曲の出力は短音に加算した後に振幅を制限する。`pump` では読み込みを待たず、間に合わない範囲では曲だけを無音にして後から重ねない。`render_wav` は次の区間を待って書き出す。すでに機器へ渡した範囲はシークや休止で変更しない。[MIR・AOT の比較例](../../../tools/reml/tests/fixtures/audio/track.reml)は機器を開かず、指定区間を取り出す。

## GUI の待機解除

公開 AOT で `std.gui.native` と併用する場合、`std.audio.wake_at_remaining(session, window, frames)` は `Result<(), AudioError>` を返す。セッションは排他借用、窓は共有借用で受け取り、`audio` と `gui` の両方の効果を持つ。MIR では窓を使うこの操作は未対応。

`pump` の後に呼ぶ。登録時点までに供給した音声が残り `frames` フレーム以下になったら、その窓へ `Wake` を一度送る。0 は供給分を機器が受け取るまで待つ指定。登録前に条件を満たしていても起こす。セッションごとの待機先は一つで、次の登録で置き換える。窓が閉じられた場合は世代の異なる窓に届けない。切断で待機を終了する。

制御側のスレッドが読出し位置を確認する。2秒間進まない場合も機器の状態を確認するため窓を起こす。`Wake` は他の待機解除と合流し得るため、終了の判定には `poll` を使い、`None` になるまで通知を取り出す。通知のフレームはミキサー上の位置を表す。[仮想窓の例](../../../tools/reml/tests/fixtures/audio/wake.reml)も参照。

## 録音と波形

入力を開くには `audio.input@stable` と OS の許可の両方が必要。実機は macOS arm64 でアプリに `NSMicrophoneUsageDescription` があり、既にマイクの使用を許可されている場合だけ開く。ここで許可ダイアログを出さない。許可を照合できない環境では拒否する。試験用の仮想入力はマイクにアクセスしない。入力を自動再生せず、切断後も別の機器に切り替えない。

| 操作 | 成功値と意味 |
| --- | --- |
| `start_input(session, frames)` | `AudioTakeId`。1セッションに録音中のテイクは一つ。チャンネル数を掛けた標本数の上限は16,777,216。開始前に領域を確保する。 |
| `input_level(session, id)` | `AudioLevel` の `frames` と `peak` で経過と音量を表示する。 |
| `finish_input(session, id, mode)` | 0 は確認、1 は手動停止、2 は取消し、3 は制御側での完了待ち。確認で続行中は `None`、確定時は `Some(AudioTakeResult)`。待機中に2秒間入力が進まなければ `TooLate`。その場合はまだ停止・取消しができる。終了済みの ID は再使用できない。 |
| `save_take(take, path)` | `io.fs.write@stable` が必要。`AudioSavedTake` に `id`、`frames`、`clipped` を返す。同じディレクトリで一時ファイルを確定し、既存のファイルは上書きしない。失敗時は再試行できる。 |
| `waveform(take, columns)` | フレーム数と列数の小さい方に合わせて等分し、全チャンネルの最小値 `low` と最大値 `high` を `List<AudioRange>` で返す。 |

`AudioTakeResult` は `id`、`take`、`frames`、`reason`、欠落区間 `gaps`（各 `start` と `frames`）、有効な標本が残ったかを表す `recoverable` を持つ。`AudioTakeReason` のうち `Limit` と `Manual` で空でない録音だけを一度保存できる。`Cancelled`、`Interrupted`、`Missing` は保存対象外。[音日記](../../packages/reml-sound/examples/diary.reml)では録音終了後の保存と波形計算を制御側で行う。

## 有限の音色

[Graph](../../packages/reml-sound/graph.reml) は制御側でノードを組み立てる。準備済みの各発音は位相・フィルター・反射の状態を個別に持つ。分岐元の値は同じフレーム内で共有する。処理済みのフレームには変更をさかのぼって適用しない。

| 操作 | `Result` の成功型 | 動作 |
| --- | --- | --- |
| `check_graph(session, nodes, frames)` | `int` | 有効なら0。違反があれば最初の問題のノード番号。空の列と不正な長さは1、個数超過は65。発音しない |
| `synth(session, nodes, frames, cue)` | `AudioVoice` | 検査後に `cue.start` から指定フレーム数を予約する。反射の末尾も長さに含める。反復指定は拒否 |
| `adjust(session, voice, index, value)` | `()` | 同じセッションの合成音の入力を変更する。位相を継続し、標本化周波数を200で割って切り捨てたフレーム数で新しい値へ移る |
| `control(session, voice, change)` | `()` | `AudioChange` の `owner`、`key`、`kind` が一致する操作対象の値を `frames` フレームで `value` へ線形補間する |

`AudioNode.key` は操作しないノードでは0、操作対象には同じ音色内で重複しない正の整数を設定する。合流とインパルスには割り当てない。別の音色のキーを区別できるよう、音色ごとに異なる `owner` を指定する。`AudioChange` の値は準備済みのノードの上下限・刻みで検査する。長さ0は即時、正の長さは次に生成する標本から変化し、最終標本で目標値に達する。補間中の再指定はその時点の値から開始する。停止位置以後、終了済みの発音、所属や種類の不一致には `StaleId` を返す。旧形式の `AudioNode` を含む成果物は再生成する。

`AudioNode` の番号はリストの先頭から1始まり。`owner` は同じグラフ内で共通の正の整数にする。複数のグラフで分岐を扱うときは異なる番号を指定する。`source` と `other` は先行ノードを指し、入力なしは0。`other` は合流時のみ使用する。最後のノードのチャンネル数をセッションに合わせる。上限は64ノード。出力の標本数と各反射の作業領域（間隔 × 回数 × 2）の合計は1声につき4,194,304個の `f32` まで。

`value` は初期値。`low` と `high` は下表の範囲内で指定し、両端を含む。`step` は下限からの刻みで、0なら連続値を許す。数値には有限値を使う。`first`、`second`、`third` は整数で、未使用なら0を指定する。

| `kind` | 処理 | 設定範囲と補助引数 |
| --- | --- | --- |
| 0 | 正弦波 | 1 Hz〜標本化周波数の0.49倍。モノラル |
| 1 | 包絡線 | 0〜1。立ち上がりの長さ、減衰開始、終了の順にフレーム数を指定。立ち上がりの終了は減衰開始以前、減衰開始は終了より前 |
| 2、3 | 振幅調整 | 2 は0〜16倍、3 は −120〜24 dB |
| 4 | ローパスフィルター | 遮断周波数の範囲は正弦波と同じ |
| 5 | 等パワー定位 | −1〜1。モノラルをステレオへ。負が左 |
| 6 | 合流 | 同じチャンネル数の2入力を加算。設定値0 |
| 7 | 有限反射 | 0〜1の減衰倍率。正の間隔、1〜32回の反射、左右交替の有無（0か1）。交替にはステレオが必要 |
| 8 | インパルス | 先頭の1標本だけを鳴らすモノラル。設定値0 |

## オフラインの波形処理

`AudioBlock` は `start`（素材内の先頭フレーム）、`rate`、`channels` と `samples: List<float>` を持つ。ステレオは左、右の順。機器の出力を接続している間は次の操作を拒否する。

- `read_block(session, clip, start, frames)` は `Result<AudioBlock, AudioError>` を返す。1〜4096フレームを指定し、末尾では残りだけをコピーする。ちょうど末尾なら空、それを越えればエラー。
- `block_clip(session, block)` は `Result<AudioClip, AudioError>` を返す。セッションと同じ周波数・チャンネル数で、有限値の完全なフレームが1〜4096個必要。`start` は非負の位置情報で、再生の予約時刻は `play` で指定する。

[Reml の処理関数](../../packages/reml-sound/processor.reml)が受け取るのは所有できるコピーであり、機器の領域への参照を含まない。[Rust の処理境界](src/processor.rs)では1回の呼び出しに限定して異なる入出力領域を貸す。全体の正規化は対象区間全体を調べてから行う。`@no_alloc` だけでは実時間の実行可否を決められない。独自関数の実機登録は未提供。

## 失敗

`AudioError` は `kind`、`code`、`message`、`context` を持つ。

| 種別 | 意味 |
| --- | --- |
| `Invalid`、`Unsupported` | 引数不正、形式未対応 |
| `Truncated`、`Malformed` | 途中で切れた WAV、長さや構造の不整合 |
| `Capacity`、`StaleId`、`TooLate` | 資源不足、所属・世代の不一致、処理済み時刻 |
| `Engine`、`Unbounded` | エンジンの失敗、有限の終了位置が必要 |
| `Unavailable`、`Denied` | 音声を使えない実行環境、権限不足 |
| `NoDevice`、`Interrupted` | 機器なし、実行中の中断 |
| `File` | 音声ファイルを開けない、または保存できない |

`code` は `std.audio.invalid` のように、`std.audio.` と種別を組み合わせた値になる。権限不足だけは、ほかの標準の操作と同じ `execution.capability.denied` である。

`Unavailable` は、miniaudio を組み込んでいないランタイムか、起動時の権限を渡せない実行で返る。既定のランタイムは miniaudio を組み込まない。使うときは[固定版を用意](../../vendor/miniaudio/README.md)し、`REML_AUDIO_MINIAUDIO_DIR` を設定してランタイムをビルドする。

## 以前の名前からの書き換え

実行プロファイル `profile.audio` とパッケージ `reml-profile-audio` はなくなった。

| 以前 | 今 |
| --- | --- |
| `use package(AudioProfile).profile.audio as Audio` | `use std.audio as Audio` |
| `reml-profile-audio` の依存、ロック、提供元の指定 | 要らない |
| 提供元 `conformance`、`gui_build --virtual-audio` | 起動時の `REML_AUDIO_DEVICE=virtual` |
| `AudioErrorKind.ProviderMissing`、`profile.provider_missing` | `AudioErrorKind.Unavailable`、`std.audio.unavailable` |
| `AudioError.code` の `audio.invalid` など | `std.audio.invalid` など |

操作、ほかの型、権限は変わらない。

## 実行先

| 実行先 | 状況 |
| --- | --- |
| macOS arm64 の LLVM AOT | 機器なしの処理、仮想の機器、権限の不足、窓の待機解除を試験している |
| macOS arm64 の MIR | 同じ試験で AOT と出力を照合している。`wake_at_remaining` は使えない |
| Linux arm64、Windows | `std.audio` へ移した後は確かめていない |
| JIT、Cranelift、Wasm | 確かめていない |

自動の試験は実機で音を出さず、マイクも開かない。操作が返す `Result` は必ず処理する。
