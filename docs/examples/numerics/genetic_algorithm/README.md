# 遺伝的アルゴリズムでビット列を探索する

32個の16ビット列を初期集団とし、目標のビット列と一致する位置の数を適応度にします。毎世代、2個体ずつを比較して親を選び、親のビットを位置ごとに組み合わせます。子の4分の1でビットを一つ反転し、前世代の最良個体も一つ残します。

個体は `u16` で表し、`Buffer.max_by_key` で適応度が最高の個体を選びます。現在の集団を読みながら次世代を別のバッファに作り、そろったら `var` の再代入で二つのバッファを持ち替えます。目標に一致するか100世代に達すると終了し、`{:016b}` でビット列を表示します。

## コード

[main.reml](main.reml)

## 実行する

リポジトリの最上位で実行します。`reml` の用意は[はじめる](../../../site/getting-started.md)を参照してください。

```bash
reml run --engine aot docs/examples/numerics/genetic_algorithm/main.reml
reml run --engine mir --timeout-ms 90000 docs/examples/numerics/genetic_algorithm/main.reml
```

## 出力

`Random.seeded` のシードは `42` です。同じシードと同じ呼び出し順で実行結果を再現できます。[expected.stdout](expected.stdout)

[乱数の標準ライブラリ仕様](../../../../libraries/std/crypto-identity/reference.md#6-deterministic-random-api) · [数値演算の仕様](../../../../libraries/std/math/reference.md#4-数値プリミティブと集計)

## 他の言語との比較

5言語とも、Reml の `RandomAlgorithm.Stable` と同じ SplitMix64 の遷移を使います。シード、乱数を引く順序、適応度が同じ場合に先の個体を選ぶ規則を揃えると、[expected.stdout](expected.stdout) と同じ結果が得られます。

- [Rust](compare/genetic_algorithm.rs) — `u16` の個体と、`Vec` の入れ替えによる世代更新
- [Go](compare/genetic_algorithm.go) — スライスと `math/bits.OnesCount16`、ビットクリア演算子 `&^`
- [C++20](compare/genetic_algorithm.cpp) — `std::vector::swap` と `std::popcount`
- [Python](compare/genetic_algorithm.py) — `max(..., key=fitness)` による選択と、新しいリストによる世代更新
- [Julia](compare/genetic_algorithm.jl) — `UInt16`、`count_ones`、左から順に選ぶ `foldl`
