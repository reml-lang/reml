# `std.image`

PNG と JPEG を、画素の並びに展開する。macOS arm64 では OS の ImageIO を使う。ほかの環境では、PNG と JPEG のどちらにも `ImageErrorKind.Unsupported` を返す。

```reml
use std.image as Image
```

メモリ上のバイト列を読むだけなので、実行時の権限も効果の宣言も要らない。ファイルから読むときは、[`std.io`](../io/reference.md) でバイト列にしてから渡す。LLVM AOT で動かす。

## 操作

```reml
pub type Image = { width: int, height: int, pixels: bytes }
pub type ImageError = { kind: ImageErrorKind, message: string }

pub fn decode(input: bytes, max_pixels: int) -> Result<Image, ImageError>
```

```reml
fn size(input: bytes) -> Result<(int, int), ImageError> {
  let image = try Image.decode(input, max_pixels: 4000 * 3000)
  Ok((image.width, image.height))
}
```

`decode` は、形式を先頭のバイトから決める。画像が2枚以上入っているときは、最初の1枚を返す。`input` は読むだけで、呼んだ後も使える。

`max_pixels` は、展開を許す画素数（幅×高さ）の上限で、1以上にする。画素を展開する前に調べるので、小さいファイルが大きなメモリを使うことを防げる。1画素は4バイトになる。

## 画素の並び

`pixels` は、上の行から順に、各行を左から並べる。長さは `width * height * 4` で、行の間に空きはない。

- 1画素は、赤、緑、青、アルファの順の4バイトである。
- 色は sRGB に変換する。
- 赤、緑、青には、アルファを掛けてある。半透明の画素では、元の値より小さくなる。
- JPEG の Exif にある向きは反映しない。保存されたままの向きで返す。

`Image` は普通のレコードなので、プログラムでも作れる。このとき、`pixels` の長さが幅と高さに合うかは調べない。

## エラー

| `ImageErrorKind` | 起きるとき |
| --- | --- |
| `Unsupported` | この OS と CPU では展開できない |
| `UnknownFormat` | PNG と JPEG のどちらでもない |
| `InvalidInput` | 画像が壊れているか、途中で終わっている |
| `InvalidLimit` | `max_pixels` が0以下 |
| `LimitExceeded` | 画素数が `max_pixels` を超える |
| `ProviderFailure` | メモリなど、展開に必要な資源を確保できない |

PNG は、ブロックごとの検査値まで調べる。JPEG は検査値を持たないので、画素のデータだけが壊れていると、気づかずに誤った色を返すことがある。どちらの形式でも、画像の後ろに続く余分なバイトは読まない。

## 確かめたこと

2027年1月2日に、macOS arm64 の LLVM AOT で[展開とエラーの試験](../../../tools/reml/tests/fixtures/image/decode.reml)を動かした。MIR インタプリタ、JIT、Wasm は対象にしていない。

`std.image` は、以前は実行プロファイル `profile.media` だった。パッケージ `reml-profile-media`、提供元の指定、権限 `media` は要らない。`decoders`、`decoder`、`finish` と、分けて渡す入力はなくした。入力をつなげてから `decode` に渡す。設計の経緯は[描画系のプロファイルの記録](../../../runtime/profiles/gpu-gui/decisions/)にある。
