# GPUでアフィン変換

`f32` の各要素に `x * scale + offset` を適用します。`Gpu.with_device` の本体で、CPUの `f32[*]` を `Gpu.upload` で転送し、`Gpu.zeros` で出力用のバッファを用意します。`Gpu.affine_into` が返す `Submission` を待ってから、`Gpu.download` で結果を読み戻します。長さ0・1・4103の入力で、CPUの参照値と全要素を照合します。

macOS arm64のMetalデバイスと、LLVM AOT用にビルド済みのRemlツールチェーンを使います。検証スクリプトは一時ディレクトリで `system` 提供元の成果物を用意し、`gpu` の起動権限で例を実行します。

```bash
python3 docs/examples/numerics/gpu_affine/verify.py
```

2026-12-14 に macOS 15.8.3 arm64 の Metal 実機で LLVM AOT を実行し、読み戻した 4104 要素がすべて CPU の参照値と一致することを確認しました。

[Remlコード](main.reml) · [期待する出力](expected.stdout) · [GPUプロファイルの仕様](../../../../runtime/profiles/gpu-gui/reference.md#型付きバッファと計算)
