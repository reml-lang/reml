# `std.gpu`

GPU を列挙して開き、CPU との転送と、バッファへの計算を行う。macOS arm64 では Metal を使う。ほかの環境では、どの操作も `GpuErrorKind.Unsupported` を返す。

```reml
use std.gpu as Gpu
```

実行時に権限 `gpu` が要る。`reml run --capability gpu main.reml` のように渡す。渡さないと `GpuErrorKind.Denied` になる。LLVM AOT で動かす。

## 操作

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

## デバイスを選ぶ

`devices` は、使えるデバイスの情報 `GpuDeviceInfo` を返す。項目は `id`、`name`、`backend`（`"metal"`）、`command_codecs`、`max_command_bytes` である。成功して空のリストなら、環境は対応しているがデバイスがない。

`open` と `with_device` には、`devices` が返した値をそのまま渡す。同じ項目のレコードを自分で作って渡すと、`InvalidDescriptor` になる。別の起動で得た値や、今の列挙結果と合わない値も同じである。

`DeviceLimits` で、開いたデバイスの上限を決める。範囲の外は `InvalidLimits` になる。

| 項目 | 範囲 |
| --- | --- |
| `max_command_bytes` | 1 バイト以上、1 MiB 以下 |
| `max_in_flight_submissions` | 1 以上、64 以下 |

## バッファと計算

`GpuBuffer<T>` は、長さが決まった GPU のバッファである。今は `GpuBuffer<f32>` だけを扱う。バッファは、作ったときの `GpuDevice` に属する。同じ機器を開き直した別の `GpuDevice` と組み合わせると `InvalidCommands` になる。

- `upload` は CPU の値をコピーする。元の `f32[*]` は、その後も使える。効果 `panic` は、CPU 側の借用の検査による。
- `zeros` は、指定した数の `0.0` で埋めたバッファを作る。0 個も作れる。負の数や、デバイスの上限を超える数は `InvalidCommands`、メモリを確保できないときは `ProviderFailure` になる。
- `affine_into` は、すべての要素に `dst[i] = src[i] * scale + offset` を行う。掛け算と足し算は、別々の `f32` の演算である。`dst` と `src` には、長さが同じ別のバッファを渡す。
- `download` は、GPU の値を新しい CPU のバッファにコピーする。

計算中のバッファを次の計算や `download` に渡すと `Busy` になる。計算に失敗したバッファは、読み出しや入力に使うと `ProviderFailure` になる。別の計算で書き直せば、また使える。

`submit` は、形式の名前 `codec` と `bytes` を持つ `CommandBuffer` を送る。今ある形式は `"reml.gpu.noop/1"` だけで、送信と完了を確かめるために使う。`bytes` は、空か、0 のバイトだけにする。ほかの形式や内容は `InvalidCommands` になる。Metal の命令を直接は送れない。

## 待つ

`affine_into` と `submit` は、処理を始めて `Submission` を返す。終わるのを待つには、`var` に入れて `wait` へ渡す。

- 期限が来ると `Timeout` を返す。同じ `Submission` を、新しい期限でもう一度待てる。
- 終わった後は、何度呼んでも同じ結果を返す。
- `Submission` を手放しても、処理は最後まで進む。
- 終わっていない処理の数が `max_in_flight_submissions` に達すると、次の送信は `Busy` になる。

`wait` は、呼んだスレッドを止める。ほかの処理と並べるときは `spawn` の中で呼ぶ。

## 所有権と終了

`GpuDevice`、`GpuBuffer`、`Submission` はコピーできない。使い終わると自動で解放する。

`with_device` は、開いたデバイスを `body` に貸し、`body` の結果を返す。デバイスは、`Err`、パニック、取り消しのときも閉じる。貸したデバイスは、返り値やクロージャに入れて持ち出せない。`body` の効果は、呼び出した側の効果になる。

`open` で開いたデバイスは、`close` に渡すと閉じる。成功しても失敗しても、渡した変数はもう使えない。終わっていない処理があっても `Ok(())` を返し、処理が終わってから解放する。`Submission` は、デバイスを閉じた後も待てる。

## エラー

`GpuError` は、`kind`、`code`、`message`、`context` を持つ。`code` は `std.gpu.denied` のように、`kind` を細かくした文字列である。

| `GpuErrorKind` | 起きるとき |
| --- | --- |
| `Unsupported` | この OS と CPU では使えない |
| `Unavailable` | 起動時の権限を確認できない。Metal の資源を用意できない |
| `Denied` | 権限 `gpu` を渡していない |
| `InvalidDescriptor` | デバイスの情報が、`devices` の結果と合わない |
| `InvalidLimits` | `DeviceLimits` が範囲の外 |
| `InvalidCommands` | 送る内容、バッファの組み合わせ、長さが誤っている |
| `Busy` | バッファを計算中。または、処理の数が上限に達した |
| `Timeout` | 期限までに終わらなかった |
| `Closed` | 閉じたデバイスを使った |
| `ProviderFailure` | Metal の処理に失敗した |

## 確かめたこと

2027年1月2日に、macOS arm64 の Metal デバイスと LLVM AOT で、[送信と終了の試験](../../../tools/reml/tests/fixtures/graphics/system-metal.reml)と[アフィン変換の例](../../../docs/examples/numerics/gpu_affine/README.md)を動かした。例は、長さ 0、1、4103 の結果を CPU の計算と全要素で照合する。MIR インタプリタ、JIT、Wasm は対象にしていない。

`std.gpu` は、以前は実行プロファイル `profile.gpu` だった。パッケージ `reml-profile-gpu` と提供元の指定は要らない。`GpuErrorKind.ProviderMissing` はなくした。設計の経緯は[描画系のプロファイルの記録](../../../runtime/profiles/gpu-gui/decisions/)にある。
