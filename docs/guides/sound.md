# Reml で音を鳴らす、作る、録る

[開発環境を準備する](../../libraries/packages/reml-sound/README.md#開発環境での準備) ・ [`std.audio` の契約](../../libraries/std/audio/reference.md) ・ 環境別の試験結果

## 最初の一曲

機器や入力素材なしで[5音のチャイム](../../libraries/packages/reml-sound/examples/chime.reml)を作れる。空の作業場所で[書き出しの手順](../../libraries/packages/reml-sound/README.md#時間を指定してチャイムを保存する)を実行すると、左右に移動する音と2回の反射を含む `chime.wav` ができる。48 kHz で 88,800 フレーム、1.85 秒。既存の同名ファイルは上書きする。

次は `use package(Sound).sound as Sound` を置いたアプリで、目的に合わせて一つずつ使う例。各呼び出しは終了まで待つ。戻り値は `match` で成功と失敗を扱う。

```reml
let excerpt = Sound.preview("chime.wav", duration: Sound.sec(1))
let whole = Sound.play_file("chime.wav")
let take = Sound.capture_for(Sound.sec(5))
let diary = Sound.record_file("diary.wav", duration: Sound.sec(5))
```

| 用途 | 起動時の許可 | 途中で操作するとき |
| --- | --- | --- |
| メモリ上の合成と譜面 | なし | `Sound.with_offline` でフレームを指定 |
| WAV の保存 | `io.fs.write@stable` | 区間ごとの書き出しは [Music](../../libraries/packages/reml-sound/performance.reml)・[Processor](../../libraries/packages/reml-sound/processor.reml) を使う |
| WAV の試聴 | `io.fs.read@stable`、`audio.output@stable` | `with_output` 内で `start_file` を呼び、`pump`、`pause_file`、`resume_file`、`stop_file` で操作 |
| マイク入力 | `audio.input@stable`、保存時はさらに `io.fs.write@stable` | `capture` と `capture_event` でレベル表示、停止、取消し |
| 窓との連携 | 上記の必要な許可に `gui@experimental` を追加 | [確定ボタン](../../libraries/packages/reml-sound/examples/confirm.reml)・[星集め](../../libraries/packages/reml-sound/examples/stars.reml)・[音日記](../../libraries/packages/reml-sound/examples/diary.reml) |

ファイルを読む処理には `io.fs.read@stable` が必要。実機を使わずに試す場合は、起動時に環境変数 `REML_AUDIO_DEVICE=virtual` を指定する。このときは機器の許可が要らない。仮想入力は無音。実機の許可がないときに自動で仮想機器には切り替わらない。

## 旧コードからの移行

| 対象 | 移行方法 |
| --- | --- |
| A　セッション | 手動で生成と終了を対にしていた範囲を `with_offline`・`with_output`・`with_input` で囲む。`Sound.stereo().{ rate: 44100 }` で一部の設定だけ変更できる |
| B　時間・音量 | `Sound.at(format, Sound.ms(i * 200))` で毎回原点から位置を計算する。長さは `Sound.length`。倍率は `Graph.gain`、dB は `Graph.level(Sound.db(-10.0))` |
| C　保存・試聴 | 一音は `Sound.write_wav`、複数なら `Sound.schedule` と `Sound.write_sequence`。終端が決まる音は `Graph.output_with_tail()`、切り詰める音や連続音は `Graph.output(frames: n)`。音量や無音の埋め方を指定するなら[明示的な試聴](../../libraries/packages/reml-sound/examples/preview.reml)を使う |
| D　作曲 | 旧 `Music.cycle(values, per_bar, gate)` は `Music.pattern(values, per_bar, gate)` に改名。下の書き方では小節数を変えても発音数や出力長を指定せずに済む |
| E　音色の操作 | `Graph.adjust` のノード番号を [型付きの操作対象](../../libraries/packages/reml-sound/examples/timbre.reml)に替える。たとえば `pan_control` を `controlled` に渡し、同じ対象を `set`・`ramp`・`smooth` で動かす |
| F　GUI とゲーム | `SoundView.run` では更新からモデルと命令を返す。ゲームは固定更新で効果音を発行し、継続音はキー付きのミックスで指定。`Sound.buses` には列挙値ごとに異なる安定した番号を返す関数を渡す |
| G　録音 | 録音中フラグと ID の管理を `capture_event` にまとめる。空でない手動停止・期限到達だけを保存する。既存の録音は上書きしない。`CaptureError.Save(done, error)` なら `Sound.save(done.take, 別のパス)` で再試行できる |
| H　独自処理 | [区間を手で読む例](../../libraries/packages/reml-sound/examples/blocks.reml)から [process_file](../../tools/reml/tests/fixtures/audio/process.reml) へ。利用者関数は次の状態と同じ長さの標本列を返す。入力 WAV は最大 32 MiB の一括復号、処理は 1〜4,096 フレーム単位 |
| I　書き方 | 信号を `|>` の先頭引数にし、失敗する操作には `try let` や `|> try` を使う。同名引数も `gain: gain` と書く。[呼び出し](../../spec/values/cases/calls/calls.reml)、[単位の区別](../../spec/values/cases/calls/units.reml)、比較した構文と判断を参照 |

[3対4の作例](../../libraries/packages/reml-sound/examples/rhythm.reml)では `use package(Music).music as Score` で譜面、`use package(Performance).performance as Music` で演奏を読み込む。以下はその抜粋。`clock` はテンポと拍子、`gate` は各音の長さ。`bass` と `bell` を素材から合成音に替えても発音位置は変わらない。

```reml
try let left = Score.cycle([c3, g3, c4, g3]) |> Score.divide(4) |> Score.gate(gate) |> Score.bars(4, clock)
try let right = Score.cycle([e5, g5, b5]) |> Score.divide(3) |> Score.gate(gate) |> Score.bars(4, clock)
Music.song(clock, [Music.part(left, bass), Music.part(right, bell)])
```

`Music.play(song)` は音声出力、`Music.write_wav("song.wav", song)` はファイル出力。後者では報告の `clipped` を確認する。区間ごとの保存では最後まで成功してから保存先を置き換える。短い音の `Sound.write_sequence` は一括書き込みなので、書き込み途中の失敗では部分ファイルが残ることがある。

## フレーム単位の制御に戻す

[セッションの試験](../../tools/reml/tests/fixtures/audio/session.reml)では、セッションを閉じる処理を任せたまま長さと位置を指定する。次の例では4フレームを生成し、次の位置が4になったことを確認できる。

```reml
let config = Sound.stereo().{ rate: 44100, voices: 4 }
try let frames = Sound.with_offline(config) <| s => {
  try Sound.render_wav(s, Sound.frames(4))
  Sound.next_frame(s)
}
```

音を配置する位置は `Sound.frame(63)`、生成する長さは `Sound.frames(320)` と書き分ける。出力機器を使う場合は `with_output` 内で `wait_output` に残りの長さを渡す。供給済みの音を待つだけなら `Sound.frames(0)` を指定する。途中で失敗しても借用中のセッションを自分で閉じない。`Sound.SessionError` の `Body` と `Close` で原因を区別し、同時に失敗したときは `Both` で両方を取得する。

セッションを所有して寿命を決める場合は、[2音を配置する完全な例](../../tools/reml/tests/fixtures/audio/pair.reml)のように `try var session = Sound.offline(format)` で生成し、本処理の結果を退避してから `Sound.close(session)` を呼ぶ。本処理の途中で所有者から早期に戻ると終了処理を飛ばすため、失敗し得る操作を別の関数にまとめる。
