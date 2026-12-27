# Reml の glTF 読み込み

[実装](gltf.reml) ・ [試験](../../../tools/reml/tests/gltf_package.rs) ・ [立体描画](../reml-3d/README.md)

glTF 2.0 のバイト列から、場面に置かれた三角形の集まりを取り出す。標準ライブラリだけを使い、窓や GPU は要らない。

```reml
use package(Gltf).gltf as Gltf

fn count(data: bytes) -> Result<int, DecodeError> {
  let pieces = try Gltf.read(data)
  Ok(pieces.len())
}
```

`read` は、1つのファイルにまとまった `.glb` と、データ URI だけを使う `.gltf` を受け取り、`List<Piece>` を返す。

| `Piece` の欄 | 内容 |
| --- | --- |
| `vertices: List<float>` | 位置と法線を6個ずつ |
| `indices: List<int>` | 三角形の頂点の番号を3個ずつ |
| `transform: Mat4` | 場面全体での変換 |
| `color: int`、`unlit: bool` | `0xRRGGBB` の sRGB と、光の影響を受けないこと |

- 読むのは既定の場面にある三角形、法線、親子関係、基本色、`KHR_materials_unlit`。法線がなければ面ごとに付ける。
- 同じメッシュを使う部品は、同じリストを共有する。
- 画像、骨格、動き、金属と粗さは無視する。

失敗は `DecodeError` で返す。

| `code` | 場合 |
| --- | --- |
| `gltf.invalid` | 参照や範囲が正しくない |
| `gltf.unsupported` | 別のファイルへの参照、疎なデータ、三角形の一覧以外の形、必須の拡張（圧縮など）、約105万頂点を超えるモデル |
| `std.encode.*` | JSON や base64 が壊れている、値の種類が違う |
