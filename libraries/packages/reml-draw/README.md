# Reml の図形と描画

[実装](draw.reml) ・ [図形の試験](../../../tools/reml/tests/fixtures/graphics/draw.reml) ・ [実窓の試験](../../../tools/reml/tests/fixtures/graphics/draw_frame.reml)

`use package(Draw).draw as Draw` で読み込み、型名を書くときは `use package(Draw).draw.{Rect, Color, DrawCommand}` のように必要な型を取り込む。描画は `Gui.with_frame` の中で `&write Canvas` を一時的に借りる。

```reml
fn draw(canvas: &write Canvas, x: int) -> Result<(), GuiError> !{gui, write} {
  let goal = Draw.rect(136, 58, 48, 24)
  let box = Draw.rect(x, 64, 12, 12)
  let label = if Draw.encloses(goal, box) then "成功" else "もう少し"
  try Draw.clear(canvas, Draw.size(320, 144), Draw.hex(0x112544))
  try Draw.fill(canvas, goal, Draw.hex(0x008471))
  try Draw.fill(canvas, box, Draw.hex(0xFFD630))
  Draw.text(canvas, Draw.point(16, 30), label)
}
```

## 座標と色

左上から右・下へ進む整数の論理座標を使う。`point` と `rect` の座標は符号付き32ビット、幅と高さは0〜2147483647に収める。`contains` は左端と上端を含み、右端と下端を除く。`encloses` は二つの矩形の端が一致しても成功する。空の矩形は包含されず、塗りも発生しない。描画先の倍率を適用するのはランタイムで、呼び出し側で座標を倍にしない。

`rgb` は不透明。`rgba` は各成分を0〜255に収め、最後の値をアルファとする。`hex` は整数の `0xRRGGBB` を0〜0xFFFFFFに収める。`Color.Argb` と `argb` で `0xAARRGGBB` との間を変換する。`.White`、`.Black`、`.Red`、`.Green`、`.Blue`、`.Transparent` を用意した。色は乗算前の値を渡す。`clear` は指定した寸法の原点から背景色を重ねる。透明色の塗りで既存の画素は消えない。

## 描画順と失敗

`text` の点は文字列の左端と基線。既定はシステムフォントの16、白。1〜1024の大きさと改行・NUL のない文字列を渡す。`image` は [PaintImage の契約](../../../runtime/profiles/gpu-gui/reference.md#profilegui) に従う。

`Draw.draw(canvas, commands)` は構築済みの `List<DrawCommand>` を先頭から実行する。`.Fill`、`.Text`、`.Image` の引数はリストを作る段階ですべて評価される。命令の実行が失敗したら直ちにそのエラーを返す。フレームに失敗を返すと途中の記録は提示されない。後続の引数の評価自体を止めたい場合は、上の例のように逐次実行する。
