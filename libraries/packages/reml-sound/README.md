# reml-sound

[用途別の選び方と旧 API からの移行](../../../docs/guides/sound.md) ・ 実行環境別の確認結果

[sound.reml](sound.reml) は [profile.audio](../../../runtime/profiles/audio/reference.md) の操作をまとめた Reml ライブラリ。`Frame` は絶対位置、`FrameCount` は長さを表す。`Clip` はセッションに登録した素材、`Voice` は一度の発音の ID。`Sound.cue` をレコード更新して定位や反復を指定できる。

```reml
let at = Sound.frame(63)
let pan = -0.5
let options = Sound.cue(at).{ pan, gain: 0.75 }
try let voice = Sound.play(session, clip, options)
```

[2回鳴らして保存する例](../../../tools/reml/tests/fixtures/audio/pair.reml) は、ステレオの1フレームの `pulse.wav` を読み、63・127フレーム目に配置し、320フレームの `pair.wav` を生成する。左は8192、右は−16384。入力は[比較用の生成器](../../native/tests/audio/README.md)で用意する。作業ディレクトリは新しく作成する。既存の `pair.wav` があると上書きする。

## セッションを使う範囲

```reml
let format = Sound.stereo().{ rate: 44100, voices: 4 }
let result = Sound.with_offline(format) <| s => {
  try Sound.render_wav(s, Sound.frames(64))
  Sound.next_frame(s)
}
```

`result` は `Result<Sound.Frame, Sound.SessionError>`。`with_offline` は機器を開かず、`with_output` は接続してから本処理を始める。`with_input` でマイクを開くのは `record` の時点。コールバックは `&write AudioSession` を受け取り、`Result<T, AudioError>` を返す。セッションを外に返したり、中で `close` したりすることはできない。

`mono()` と `stereo()` は 48 kHz、32声、2バス、16素材。28音を予約する作例と、BGM と効果音を分ける作例に対応する。発音枠ごとにミキサーの状態と通知・命令各2件、バスごとにゲインと減衰、素材ごとに未登録の枠を先に確保する。大量の事前確保を防ぐため、この3つの入口では発音枠1〜4,096、バス1〜256、素材枠1〜65,536に制限する。低水準の `offline` の制限は従来どおり。

枠数は `InvalidFormat`、セッション生成は `Open`、接続と本処理は `Body`、終了は `Close` で失敗を区別する。本処理と終了の両方で失敗したときは `Both(本処理, 終了)` にそれぞれの `AudioError` が残る。供給した音を最後まで聴くときは、終了前に `wait_output` で受領を待つ。

## 時間を指定してチャイムを保存する

[チャイム](examples/chime.reml)は5音を200 msずつずらし、左右を入れ替えた反射を2回加える。`Sound.write_sequence` は予約中の最も遅い終了位置までを生成する。1音だけなら `Sound.write_wav("bell.wav", format, tone)` を使う。音色は `Graph.output_with_tail()` で長さを推定するか、`Graph.output(frames: n)` で指定する。

```sh
tools/reml/target/debug/examples/gui_build --capability io.fs.write \
  libraries/packages/reml-sound/examples/chime.reml "$work/chime" \
  libraries/packages/reml-sound/graph.reml libraries/packages/reml-sound/sound.reml
(
  cd "$work/chime" || exit 1
  REML_LAUNCH_CAPABILITIES=io.fs.write@stable ./build/reml/chime/native/program
)
```

`work` には新しい作業場所の絶対パスを使う。`chime.wav` は1.85秒。成功時にフレーム数とクリップした標本数を返す。生成中の失敗では既存のファイルを変更しない。生成後の保存は `std.io.write_bytes` で上書きするため、書き込み自体の失敗では部分ファイルが残り得る。短い予約列用に全音を先に予約するので、発音枠は予約数以上に設定する。一括出力の上限は全チャンネル合計16,777,216標本。

## 場面ごとのループ

[ループを切り替える例](../../../tools/reml/tests/fixtures/audio/mix.reml)では `Sound.mix` で残したい音を指定し、`Sound.apply_mix` にキーを安定した整数へ変換する関数を渡す。同じ曲を再指定しても再生位置は戻らない。リストの順番が変わっても同じキーには同じ番号を割り当てる。別のキーに同じ番号を割り当てると重複として扱う。

`Sound.looping(key, clip, bus, exit_fade)` の終了フェードは、その音をミックスから外したときに始まる。`Sound.duck` は同じバスの減衰を更新し、`Sound.bus_gain` で設定した最新の基準値へ戻る。

## 試聴と仮想出力

```reml
let excerpt = Sound.preview("music.wav", duration: Sound.sec(3))
let song = Sound.play_file("music.wav")
let recording = Sound.record_file("diary.wav", duration: Sound.sec(5))
```

各行は単独で使える。`preview` は指定時間と曲の短い方まで、`play_file` は最後まで待つ。48 kHz、ステレオで再生し、受領を待ってから `AudioPosition` を返す。ファイルの読み取りに `io.fs.read`、実出力に `audio.output` が必要。素材を繰り返し鳴らすときは `decode` と `play` で同じクリップを使い回せる。

対話中は `with_output` の中で `start_file(s, path)` を使う。最初に最大256フレームを送り、`Playback` を返す。以後はループから `pump` で供給するか、`wait_file(s, player)` で残りを待つ。休止中は現在位置を返す。`file_position`、`pause_file`、`resume_file`、`stop_file` で操作する。曲の交換・停止後は前のハンドルを使えない。[再生と保存の試験例](../../../tools/reml/tests/fixtures/audio/files.reml)を参照。

`capture_for(Sound.sec(5))` はモノラル48 kHzで完了まで待ち、録音結果を返す。`record_file` はさらに保存を行う。実入力には `audio.input`、保存には `io.fs.write` が必要。既存の録音は上書きしない。`CaptureError.Save(done, error)` の場合は `Sound.save(done.take, 別のパス)` で再試行できる。中断・欠落のある録音は `Incomplete` で返す。

`Sound.offline` でセッションを作り、試聴時だけ `Sound.connect_output` を呼ぶ。[無音で出力を確かめる例](../../../tools/reml/tests/fixtures/audio/output.reml)では、先に128フレームを送ってから残りを待ち、切断と再接続を行う。音声を使わないアプリには機器の許可は不要。

`gui_build --virtual-audio` を指定すると、実機を使わずに同じ処理を試せる。省略した場合は OS の既定機器を使い、実行時の `audio.output@stable` がなければ機器を開く前に失敗する。`pump` の戻り値は実際に送れた長さ。`wait_output` はその後に追加する長さを受け取るので、二重に数えない。

[CLI の試聴例](examples/preview.reml)は、作業ディレクトリの `preview.wav` を読み、先頭2秒を振幅の倍率0.25で出力する。4 MiB 以下の PCM 16 bit WAV を用意する。短い素材は残りを無音で埋める。仮想出力を使う場合は次の手順で動かせる。

```sh
tools/reml/target/debug/examples/gui_build --virtual-audio --capability io.fs.read \
  libraries/packages/reml-sound/examples/preview.reml "$work/preview" libraries/packages/reml-sound/sound.reml
REML_LAUNCH_CAPABILITIES=io.fs.read@stable "$work/preview/build/reml/preview/native/program"
```

実機で試聴するにはビルド時に `--virtual-audio` を外し、新しい出力先を指定する。起動時は `REML_LAUNCH_CAPABILITIES=io.fs.read@stable,audio.output@stable` を指定する。録音や書き込みの権限は不要。

## 更新と通知

[固定更新の例](../../../tools/reml/tests/fixtures/audio/updates.reml)は更新結果を `Sound.Step<Model, Action>` で返す。`Sound.commands(tick, step.actions)` を更新ごとに一度呼ぶと、指示に更新番号と0から始まる連番が付く。描画のたびに再発行すると音が重なる。`Sound.message` には `AudioNotice` をアプリのメッセージへ変換する関数を渡し、`None` になるまで順に取り出す。

## 開発環境での準備

1. [固定版の取得条件](../../native/tests/audio/README.md)に従い `miniaudio.h` と `LICENSE` が入ったディレクトリを `REML_AUDIO_MINIAUDIO_DIR` に指定する。ビルド中に外部から取得しない。
2. [作業領域と成果物の管理](../../../dev/storage/README.md)を確認する。公開フロントエンド、LLVM バックエンド、CLI、音声対応の Rust 静的ランタイム、[パッケージ解決用の補助](../../../tools/reml/examples/gui_build.rs)を同じ版で構築する。ランタイムの静的ライブラリを既定の探索先以外に置く場合は `REML_RUST_RUNTIME_PATH` を指定する。
3. 以下をリポジトリ直下で実行する。`work` は生成器の `pcm/` がある作業ディレクトリ。音声のみの例では GUI 権限、出力機器、マイクを使わない。

```sh
mkdir "$work/consumer"
cp libraries/packages/reml-sound/sound.reml "$work/consumer/"
cp tools/reml/tests/fixtures/audio/pair.reml "$work/consumer/"
cp "$work/pcm/pulse.wav" "$work/consumer/"
tools/reml/target/debug/examples/gui_build --capability io.fs.read --capability io.fs.write \
  "$work/consumer/pair.reml" "$work/app" "$work/consumer/sound.reml"
(
  cd "$work/consumer"
  REML_LAUNCH_CAPABILITIES=io.fs.read@stable,io.fs.write@stable \
    "$work/app/build/reml/pair/native/program"
)
```

ビルド補助は `AudioProfile` と `Sound` の識別情報、ロック、公開成果物を作成し、`reml build --engine aot` を呼び出す。`--capability` によるファイル権限の指定は CLI から直接実行する場合に使う。上記のように実行物を直接起動する場合は `REML_LAUNCH_CAPABILITIES` で付与する。実行先ごとの確認状況は試験記録に記載する。

譜面パッケージのビルドは、音声機器と音声対応ランタイムがなくても確かめられる。合成と保存を含む作例の試験には、上の手順 1・2 の準備と `orc-jit` 対応の CLI が必要になる。

```sh
cargo test --locked --manifest-path tools/reml/Cargo.toml --example gui_build score_package
cargo test --locked --manifest-path tools/reml/Cargo.toml --features orc-jit --example gui_build offline_audio -- --ignored
```

## 確定ボタンと星集め

音声を使う画面だけ [SoundUi](sound_ui.reml) を追加する。出力接続済みのセッションを窓ごとに渡し、`window` が終了時に監視と出力を解除する。`SoundView.run` は更新で `{ model, command }` を返し、専用セッションで一度に一つ再生する。`Started` では待ち続け、終了・取消し・失敗で指定したメッセージを返す。取消しでも既に機器へ送った区間は変化しない。ゲームでは `Sound.buses` に列挙値の識別関数を渡す。識別値の重複、未登録、バス数の上限を検査し、宣言順に番号を割り当てる。

[確定ボタン](examples/confirm.reml)は確定時に75 ms の音を予約する。再生中はボタンを無効にし、[窓の待機解除](../../../runtime/profiles/audio/reference.md#gui-の待機解除)で届いた通知を使って戻す。再描画だけでは再生しない。

[星集め](examples/stars.reml)は空白キーで開始し、左右キーでかごを動かす。得点すると効果音を鳴らし、BGM を一時的に9 dB 下げる。3回取り逃すと曲をフェードアウトする。スピーカーで試す前に音量を確認する。

次は GUI と音声を有効にした静的ランタイムを使う。`work` は空の作業ディレクトリの絶対パス。[素材の生成器](examples/tones.rs)は48 kHz、モノラル、16 bit の WAV を4個作る。出力先 `sounds` が存在すると停止する。`preview.wav` は CLI の例にも使える。

```sh
rustc --edition 2021 libraries/packages/reml-sound/examples/tones.rs -o "$work/tones"
"$work/tones" "$work/sounds"
helper=tools/reml/target/debug/examples/gui_build
"$helper" --capability io.fs.read libraries/packages/reml-sound/examples/confirm.reml "$work/confirm" \
  libraries/packages/reml-gui/events.reml libraries/packages/reml-sound/sound.reml libraries/packages/reml-gui/gui.reml \
  libraries/packages/reml-sound/sound_ui.reml libraries/packages/reml-sound/sound_view.reml
"$helper" --capability io.fs.read libraries/packages/reml-sound/examples/stars.reml "$work/stars" \
  libraries/packages/reml-gui/events.reml libraries/packages/reml-sound/sound.reml \
  libraries/packages/reml-draw/draw.reml libraries/packages/reml-game/game.reml libraries/packages/reml-sound/sound_ui.reml
(
  cd "$work/sounds" || exit 1
  export REML_LAUNCH_CAPABILITIES=gui@experimental,io.fs.read@stable,audio.output@stable
  "$work/confirm/build/reml/confirm/native/program"
  "$work/stars/build/reml/stars/native/program"
)
```

音を出さずに画面を操作するには、ビルド時に `--virtual-audio` を加え、起動時の `audio.output@stable` を外す。自動試験は仮想窓と仮想出力を組み合わせて `application(true)` を呼ぶ。画面の見た目や実機での遅延は別に確認する。

## 長い曲を扱う

`Sound.open_track(session, "music.wav")` で曲を開く。次の曲を開くと、最初の区間の復号に成功した時点で前の曲が止まる。`Sound.pause_track` で曲だけを休止しても操作音は鳴らせる。`Sound.position` の `frame` は曲中の位置。`Sound.next_frame` の値は曲を止めている間もセッションの処理に従って進む。

[区間を書き出す例](../../../tools/reml/tests/fixtures/audio/track.reml)は `tones.rs` の `music.wav` を休止中にシークして再開し、指定区間を `segment.wav` に保存する。`star.wav` への交換後、古い曲の ID が使えないことも確かめる。実行時に `io.fs.read@stable,io.fs.write@stable` を指定する。既存の `segment.wav` は上書きする。

## 5秒の音日記

`Sound.capture` で録音状態を作り、`capture_event` に次の操作と `on_level`・`on_finish`・`on_cancel`・`on_error` を渡す。戻り値は次の状態と画面へのメッセージ。録音中だけ40 msを目安にレベルをまとめて読み取る。終了後に同じ状態を渡しても通知を繰り返さない。空でない手動停止と期限到達の結果だけ保存する。保存が失敗したら空白キーで同じ録音を `diary-1.wav`、`diary-2.wav` の順に再試行できる。

[diary.reml](examples/diary.reml) は空白キーで録音を開始する。5秒経過するか、もう一度空白キーを押すと保存する。C キーで取り消せる。既存の `diary.wav` は上書きしない。次の例は仮想入力の無音を使う。マイクとスピーカーは使わない。

```sh
tools/reml/target/debug/examples/gui_build --virtual-audio --capability io.fs.write \
  libraries/packages/reml-sound/examples/diary.reml "$work/diary" \
  libraries/packages/reml-gui/events.reml libraries/packages/reml-sound/sound.reml libraries/packages/reml-draw/draw.reml \
  libraries/packages/reml-sound/sound_ui.reml
(
  cd "$work" || exit 1
  REML_LAUNCH_CAPABILITIES=gui@experimental,io.fs.write@stable \
    ./diary/build/reml/diary/native/program
)
```

`Sound.level` は直前の照会からの最大振幅と録音開始からのフレーム数を返す。`Sound.recording` に `.Check`、`.Finish`、`.Discard` のいずれかを渡し、完了時に返った `take` を `Sound.save` と `Sound.waveform` に使う。実入力の条件と検証範囲は[音声プロファイル](../../../runtime/profiles/audio/reference.md)を参照。

## 譜面を二つの音色で演奏する

[3対4のリズム](examples/rhythm.reml)は、左に4音、右に3音を置いた小節を4回演奏する。両方の音がそろう位置は 48 kHz・120 BPM なら96000フレームごと。短い WAV で鳴らした `rhythm.wav` と、合成音で鳴らした `synth.wav` を作る。

```reml
use package(Music).music as Score
use package(Performance).performance as Music

fn melody(piano: Music.Instrument) -> Result<Music.Song, Score.MusicError> {
  try let clock = Score.clock(48000, Score.bpm(120))
  try let c = Score.pitch(.C, 4)
  try let e = Score.pitch(.E, 4)
  try let g = Score.pitch(.G, 4)
  try let notes = Score.cycle([c, e, g, e])
    |> Score.divide(4)
    |> Score.gate(Score.eighth())
    |> Score.bars(4, clock)
  Music.song(clock, [Music.part(notes, piano)])
}
```

`C4` は MIDI 60、`A4` は 440 Hz。`.Cs` と `.Db` は同じ高さになる。範囲は MIDI 0〜127。音価には `quarter()`、`eighth()`、`half()`、任意の有理数には `beats(n, d)` を使う。`note` と `chord`、`rest` は同じ譜面型を返す。`sequence` は連結、`parallel` は並行、`shift` は半音数による移調。`cycle` の音列は小節を越えて続く。`divide` は小節内の分割数、`gate` は各音の長さを指定する。旧 `cycle(values, per_bar, gate)` と整数拍の `take_bars` を組み合わせていた場合、前者を `pattern` に改名してもよい。

[演奏用のパッケージ](performance.reml)だけが音声を必要とする。`.Sample(wav, gain, pan)` は短い WAV を同じ音高のまま鳴らし、`.Synth(make)` は MIDI 番号と長さを受け取ってステレオのグラフを作る。譜面の検査は `Music.song` で済ませる。`Music.play(song)` と `Music.write_wav("song.wav", song)` の第2・第3引数には、それぞれ開始かどうかとフレーム位置を受け取る任意の `trace` 関数を渡せる。両者とも `Report` に出力長、開始数、終端数、ファイル出力時のクリップ数、最大予約枠数を返す。

譜面と位置はメモリに保持し、発音は4,096フレームの半開区間ごとに予約して通知を取り出す。1区間の予約と前区間から残る音の合計は256枠まで。超過時は `audio.capacity`。時刻順のパートは次の音符から再開し、順序が入れ替わる譜面では元の発音順を優先して走査する。グラフが譜面の末尾を超えるときは余韻まで出力する。演奏時は機器の許可、ファイル保存時は `io.fs.write` が必要。

[music.reml](music.reml) は機器を開かない。`Beat` は拍位置、`Beats` は長さ。`Music.transport` に拍子、開始位置、拍位置0から昇順に並べたテンポ表を渡す。毎分1〜1000拍。`Music.frame_at` はテンポ変更をまたぐ端数を保ち、原点からの絶対位置で切り捨てる。音ごとに切り捨てた長さを足すと、7等分などでずれが蓄積する。

`Music.window` で終端を含まない区間の発音を取り出し、予約を受理した区間だけを `Music.commit` で確定する。遅れた発音の扱いは `Skip` と `Immediately` から選べる。`pause`、`resume`、`cancel` は曲ごとの予定を更新する。すでに発音を予約した声を止めるときは、その声の ID を使う。[テンポ変更と取消しの例](../../../tools/reml/tests/fixtures/audio/music.reml)も参照。

## 音色を組み立てる

[星の音色](examples/star_tone.reml)では、包絡線とフィルターを通した音を左右に動かし、有限回の反射を追加する。[graph.reml](graph.reml)の信号を先頭の引数に置くと、処理順に書ける。

```reml
let pan = Graph.pan_control(owner: 1, key: 1, value: -1.0, smoothing: 240)
let tone = Graph.sine(Graph.hz(880.0), owner: pan.owner)
  |> Graph.db(-14.0)
  |> Graph.controlled(pan)
  |> Graph.output(48000)
try let issue = Graph.issue(session, tone)
try let voice = Graph.play(session, tone, 0)
try Graph.ramp(session, voice, pan, to: 1.0, duration: Sound.frames(24000))
```

`issue` が0なら準備できる。問題があれば1から数えたノード番号が返る。`owner` は音色ごとに、正の `key` は音色内で一意にする。処理の順序を変えても `pan` をそのまま使える。`set` は即時、`smooth` は定義の `smoothing` フレーム、`ramp` は指定した長さで変更する。上の例では 48 kHz で0.5秒かけて右へ移る。[GUI で操作する例](examples/timbre.reml)と[オフラインの例](examples/star_tone.reml)は同じ操作定義を使う。画面では `pan.param` の範囲・刻み・単位に従って A・D で定位を調整し、空白キーで再生する。

## 波形を区間ごとに処理する

`use package(Processor).processor as Dsp` で読み込む。次はクリップ全体のピークを0.8に合わせてから、先頭の480フレームをフェードインし、区間ごとに倍率を半減する。

```reml
let filter = Dsp.processor(1.0) <| (level, block) => {
  let sound = block |> Dsp.fade_in(480) |> Dsp.gain(level)
  { state: level * 0.5, samples: sound.samples }
}
try let report = Dsp.process_file("in.wav", "out.wav", filter, chunk: 1024, normalize: Some(0.8))
```

入力は32 MiB までの WAV を一括で復号する。既定は 48 kHz・ステレオ。`rate` と `channels` で変更できる。`chunk` は1〜4,096フレーム。`normalize` を指定したときは変換前の全区間を調べる。利用者の関数は最後の短い区間も含めて各区間1回だけ実行する。標本数が変われば `InvalidBlock(開始位置)` を返し、一時ファイルを破棄する。成功時だけ保存先を置き換え、`state`・`frames`・`blocks`・`clipped` を返す。`io.fs.read` と `io.fs.write` が必要。[分割・保存失敗の試験](../../../tools/reml/tests/fixtures/audio/process.reml)を参照。

[blocks.reml](examples/blocks.reml) はステレオの短い音を2区間に分けて [processor.reml](processor.reml) に渡す。`Dsp.read` は開始位置と実際に読めたフレームのコピーを返す。`Dsp.process` はユーザー関数に状態と波形を渡し、次の状態と同じ長さの波形を受け取る。位置や長さが合わないと `None` になる。`Dsp.clip` で新しい素材を作り、開始位置を指定して演奏する。機器を切断してから使う。

```reml
fn attenuate(level: float, block: Dsp.Block) -> Dsp.Output<float> {
  let faded = Dsp.fade_in(block, 2)
  let scaled = Dsp.gain(faded, level)
  { state: level * 0.5, samples: scaled.samples }
}
```

全体を一定のピークに合わせるときは、`Dsp.peak(block, previous)` で全区間を調べる。ピークが正のときだけ、2回目の走査で同じ倍率をすべての区間に適用する。

## オフライン例の実行

先に `tones.rs` で用意した `"$work/sounds"` と、上記の開発環境を使う。出力先は例ごとに新しく作成する。既存の同名 WAV は上書きする。

```sh
helper=tools/reml/target/debug/examples/gui_build
src=libraries/packages/reml-sound
"$helper" --capability io.fs.read --capability io.fs.write \
  "$src/examples/rhythm.reml" "$work/rhythm" \
  "$src/music.reml" "$src/graph.reml" "$src/sound.reml" "$src/performance.reml"
"$helper" --capability io.fs.write "$src/examples/star_tone.reml" \
  "$work/star_tone" "$src/graph.reml" "$src/sound.reml"
"$helper" --capability io.fs.write "$src/examples/blocks.reml" \
  "$work/blocks" "$src/processor.reml" "$src/sound.reml"
(
  cd "$work/sounds" || exit 1
  REML_LAUNCH_CAPABILITIES=io.fs.read@stable,io.fs.write@stable \
    "$work/rhythm/build/reml/rhythm/native/program"
  export REML_LAUNCH_CAPABILITIES=io.fs.write@stable
  "$work/star_tone/build/reml/star_tone/native/program"
  "$work/blocks/build/reml/blocks/native/program"
)
```

## ゲームの音声を移行する

1. 旧 `gh_sound_*` の素材が PCM 16 bit WAV か確認する。8 bit の素材は先に変換する。アプリの初期化時に一度だけ `Sound.offline` でセッションを作り、短音を `Sound.decode` で登録する。
2. 機器に出す構成だけで `Sound.connect_output` を呼ぶ。固定更新で得た指示を1回ずつ送る。画面描画は再生を開始しない。効果音には `Sound.play`、継続する BGM には `Sound.apply_mix` または `Sound.open_track` を使う。
3. `Sound.pump` で次の区間を供給し、通知を回収する。終了時は必要な音を最後まで供給し、機器を切断してセッションを閉じる。失敗時もセッションを閉じる。[星集め](examples/stars.reml)では最後の得点音と終了音を残す。
4. 移植中の OS では従来のゲーム経路と別々に比較する。同時に二つの経路を開かない。検証状況は実行記録を参照。
