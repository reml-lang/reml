# マルコフ連鎖で天気をシミュレーションする

今日の天気で遷移表の行を選び、その行に従って翌日の天気を抽選します。前日までの履歴を保持せず、現在の状態だけを次の抽選に使います。

| 今日から翌日へ | 晴れ | 曇り | 雨 |
| --- | ---: | ---: | ---: |
| 晴れ | 6/8 | 2/8 | 0 |
| 曇り | 2/8 | 4/8 | 2/8 |
| 雨 | 1/8 | 3/8 | 4/8 |

コードでは確率の分子を重みとして `int[3][3]` に保存し、今日の行を `Random.weighted_index` に直接渡します。各行の重みの合計は8なので、64ビット乱数の上位3ビットが `0`〜`7` の抽選値になります。例えば曇りの日に `6` を引くと、曇りまでの累積重みが `6`、雨までが `8` なので翌日は雨です。

[main.reml](main.reml)

## 実行する

リポジトリの最上位で実行します。

```bash
reml run --engine mir docs/examples/numerics/markov_chain/main.reml
reml run --engine aot docs/examples/numerics/markov_chain/main.reml
```

初期状態を晴れ、乱数シードを `1` として12回遷移します。 [期待出力](expected.stdout)

[天気を列挙型で表す版](typed.reml)では、遷移先と重みを `(Weather, int)` の組で書き、`Random.float` で抽選します。両方の版で同じ経路を再現できます。

[累積重みを使う版](thresholds.reml)では、`Random.int(rng, 0..8)` で整数を引き、`Iter.find` で抽選値を初めて超える列を選びます。遷移確率は共通で、乱数から抽選値を作る方法が違うため、シード `1` から別の経路が得られます。 [累積重み版の期待出力](thresholds.stdout)

```bash
reml run --engine mir docs/examples/numerics/markov_chain/thresholds.reml
reml run --engine aot docs/examples/numerics/markov_chain/thresholds.reml
```

## 他の言語との比較

5言語とも同じ遷移表と SplitMix64 を使い、上位3ビットから同じ順序で抽選します。

- [Python](compare/markov_chain.py) — `accumulate` で累積重みを作り、`bisect_right` で列を選ぶ
- [Rust](compare/markov_chain.rs) — 状態を `enum` で表し、抽選値から候補の重みを引きながら選ぶ
- [Go](compare/markov_chain.go) — `iota` で状態を定義し、固定長配列の行を `range` で走査する
- [Julia](compare/markov_chain.jl) — 行列の各行を `cumsum` で累積し、行のビューから `findfirst` で列を選ぶ
- [JavaScript](compare/markov_chain.js) — `BigInt` で64ビットの乱数を作り、累積重みが抽選値を初めて超えた列を `findIndex` で選ぶ
