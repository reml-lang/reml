# Reml の立体描画

[実装](scene3d.reml) ・ [低水準の契約](../../../runtime/profiles/gpu-gui/reference.md#立体の場面) ・ [作例](../../../tests/examples/gui/README.md#立体の作例)

状態から場面の値を作り、[Game.run](../reml-game/game.reml) の `draw` で描く。窓、入力、時刻は `Game.run` が受け持つ。`use package(Scene3d).scene3d as Space` で読み込む。[reml-gltf](../reml-gltf/README.md) に依存する。

```reml
fn view(angle: float) -> Scene = Space.scene(
  camera: Space.look_at(vec3(0, 2, 5)),
  nodes: [
    Space.sun(vec3(-1, -2, -1)),
    Space.mesh(Space.cube(1), Space.paint(0x4F8CFF, shine: 0.5), turn: Quat.rotate(Vec3.unit_y(), angle)),
  ])
```

描画は `Space.draw(canvas, view(angle))`。文字や図形は、この後に描くと手前に重なる。先に描いたものは背景に隠れる。

## 場面

- 座標は右手系で、上が +y。角度はラジアン、色は `0xRRGGBB` の sRGB。
- `mesh` と `group` の `at`、`turn`、`size` は、大きさ、回転、移動の順に効き、子にも及ぶ。
- 横の画角は窓の縦横比から決まるので、窓の大きさを調べる必要はない。
- 同じ形を何度使ってもよい。描く側が同じメッシュをまとめ、GPU へは中身が変わったときだけ送る。形を `let` で1度だけ作っておくと、毎回組み立てる時間も省ける。

| 種類 | 作る関数 |
| --- | --- |
| 形 | `triangle`、`plane`、`cube`、`sphere`、`torus`。独自の形は `{ vertices, indices }` で作る |
| 表面 | `paint`（光を受ける。`shine` は反射の強さ、`gloss` は鋭さ）、`glow`（光の影響を受けない） |
| 光 | `lamp`（全方向、距離の2乗で弱まる）、`sun`（平行光）。合わせて8個まで |
| まとめる | `group`、`mesh` の `children` |

## glTF

`Space.model(data)` は glTF 2.0 のバイト列を1つの `Node` にする。`.glb` と、データを中に含む `.gltf` を受け取る。読める範囲と失敗の内容は [reml-gltf](../reml-gltf/README.md) にある。

## 制限

- GPU で描く窓が必要。CPU の窓では `Unavailable` を返す。動作を確認したのは macOS arm64 だけ。
- 半透明、画像、影、動きには対応していない。
