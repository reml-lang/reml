# 温度変換

摂氏と華氏の二つの入力欄を連動させます。どちらかに温度を入力すると、もう一方に換算した値が表示されます。

## この例で分かること

- `TextField` の `on_change` で、どちらの欄を編集したかを伝える
- `Result` で数値に変換できた場合と入力途中の場合を分ける
- `Math.round_to` で換算結果を小数第2位までに丸める

[コード](#コード) · [実行する](#実行する) · [出力](#出力)

## コード

たとえば `-40` を入力する途中には、欄に `-` だけが入る瞬間があります。`Model` は両方の欄を文字列で持ち、まだ数値になっていない入力も受け取れます。

二つの `TextField` には別々の `key` を付けます。`on_change` は、編集した欄に応じて `Celsius` か `Fahrenheit` のメッセージを送ります。

| 編集した欄 | もう一方の欄に表示する値 |
| --- | --- |
| 摂氏 C | F = C × 9 ÷ 5 + 32 |
| 華氏 F | C = (F − 32) × 5 ÷ 9 |

`Convert.parse_finite_float` が `Err` を返したら、古い換算結果を消して案内を出します。入力を空にすると案内も消えます。

[main.reml](main.reml)

## 実行する

[GUI の準備](../../README.ja.md#gui-の準備)を済ませ、リポジトリの最上位で実行します。

```bash
python3 docs/examples/gui/run.py temperature
```

1. 摂氏の欄に `25` と入力します。華氏の欄が `77.0` に変わります。
2. 今度は華氏の欄を `33` に書き換えます。摂氏の欄に `0.56` が表示されます。
3. 「クリア」を押すと両方が空になり、ボタンが無効になります。

## 出力

`--stdout` を付けると、ウィンドウを開かずに検証結果を標準出力に書き出します。

```bash
python3 docs/examples/gui/run.py temperature --stdout
```

摂氏に `0`、華氏に `98.6`、摂氏に `-40` を順に入力したときの両方の値と、`-` だけを入力したときの案内を表示します。丸めの結果とクリア後のボタンの状態も検査します。

[expected.stdout](expected.stdout)

<details>
<summary>検証用コードを見る</summary>

[check.reml](check.reml)

</details>

## 関連する文書

- [GUI のイベント受信と描画](../../../../runtime/profiles/gpu-gui/reference.md#イベント受信と描画)
- [文字列と数値の変換](../../../../libraries/std/text/reference.md#54-portable検索scalar変換契約)
- [標準ライブラリの数値演算](../../../../libraries/std/math/reference.md)
