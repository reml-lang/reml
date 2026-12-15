# 隠れマルコフモデルで天気を推定する

天気は直接観測できず、傘を見かけたかどうかだけが分かる場面を考えます。天気が「晴れ」か「雨」かで、翌日の天気の確率と、その日に傘を見かける確率が決まります。

- 初日の天気は晴れの確率が `0.6`、雨が `0.4`。
- 翌日も同じ天気である確率は `0.8`、変わる確率は `0.2`。
- 傘を見かける確率は晴れなら `0.2`、雨なら `0.8`。

[main.reml](main.reml) はビタビ法で、傘の観測列が与えられたときに最も確からしい天気の並びを復元します。各日・各状態について、前日までの最良スコアに遷移確率を掛けたものを比べ、勝った経路に当日の観測確率を掛けます。最終日から記録した遷移元を逆にたどると、最良の経路が得られます。

この例では、3日目は傘を見かけていませんが、前後の観測と天気が続く確率から、経路全体では雨と推定されます。最後に表示するスコアは、選んだ経路と観測列の同時確率です。

`Iter.max_with_key` は最良の遷移元とスコアを組で返します。最終状態の選択にも同じ操作を使います。各日のスコアは `float[2]` に書き込み、遷移元は `int[2]` の行として日ごとに記録します。復元では `Iter.range(days - 1, 0, -1)` を使い、最終日から初日の直前まで逆順に走査します。

## 実行する

リポジトリの最上位で実行します。

```bash
reml run --engine mir docs/examples/numerics/hidden_markov_model/main.reml
reml run --engine aot docs/examples/numerics/hidden_markov_model/main.reml
```

[期待出力](expected.stdout)

## 他の言語との比較

5言語とも同じ確率表と傘の観測列を使い、ビタビ法で天気の並びと同時確率を求めます。

- [Python](compare/hidden_markov_model.py) — `max(..., key=...)` で遷移元とスコアを組にして選ぶ
- [Rust](compare/hidden_markov_model.rs) — 固定長配列でスコアを持ち、`mem::swap` で入れ替える
- [Go](compare/hidden_markov_model.go) — 固定長の行を持つ配列に遷移元を記録し、スライスを同時代入で入れ替える
- [Julia](compare/hidden_markov_model.jl) — 遷移候補を行列で計算し、`findmax` で列ごとの最大値と位置を取り出す
- [JavaScript](compare/hidden_markov_model.js) — 型付き配列を使い、スコア関数を受け取る共通処理で最良状態を選ぶ
