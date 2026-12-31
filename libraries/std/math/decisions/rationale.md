# libraries/std/math の設計判断

比較時の記録から、この領域の判断と理由を収録しています。現在の規則と対応範囲は仕様・API 参照資料を優先します。

## N52 検査付き整数演算と `clamp` の境界

2026-12-02 JST 採用。`base.intrinsics.checked.add`、`sub`、`mul`、`div` の返値を `Result<T, ArithmeticError>` に揃える。整数の表現範囲を超える場合は `Err(Overflow)`、除数がゼロの場合は `Err(DivisionByZero)` を返す。呼び出し元は複数の演算の失敗を `try` で伝播できる。これまで加減乗算の `Some` / `None` を処理していた箇所は `Ok` / `Err` に移行する。 [検査付き整数演算の現行仕様](../../../base/intrinsics/reference.md#整数の演算) 伝播構文の決定

`std.math.clamp` は下限が上限を超える場合や、上下限のいずれかが `NaN` の場合に `panic` で知らせる。下限と上限が等しい範囲は有効とする。境界を外部入力から受け取る箇所向けに、同じ条件を検査し、不正な境界で `Err` を返す `std.math.checked_clamp` を設ける。境界エラーは `ClampError` とし、逆順は `ReversedBounds`、上限か下限がNaNなら `NaNBound` で区別する。 [通常の `clamp` の現行仕様](../reference.md#4-数値プリミティブと集計)

仕様・処理系への反映時には、加減乗除の成功とオーバーフロー、除数ゼロ、複数の演算からの `try` による伝播を確認する。両方の `clamp` について、通常範囲、上下限が等しい範囲、逆順、下限または上限が `NaN` の場合を公開実行経路で確認する。 変更前の公開実行結果

## N51 標準の逐次集計と公式の配列集計

2026-12-03 JST 採用。平均と分散の基本集計は `std.math.mean` と `std.math.variance` で提供し、標準ライブラリだけで `Iter<Float>` を一度走査して集計できるようにする。初回リリース前に、現在の公開名と引数を使う `Result<Float, StatisticsError>` の署名へ移行する。空入力、非有限入力、演算上の失敗はN50の規則に従う。 [変更前の標準の集計API](../reference.md#4-数値プリミティブと集計) N50の設計判断

`official.math.mean` と `official.math.variance` は、`ArrayView<Float>` と明示的な設定を受ける配列向けAPIとする。`NaN` の除外、最低件数、標本分散などは、用途に応じて設定で選ぶ。標準の分散と、公式側で母分散を選んだときの分散には、N50で定めた同じ計算規則を適用する。 [公式パッケージのAPI](../../../plugins/math/reference.md#3-api) [公式パッケージの統計規則](../../../plugins/math/reference.md#6-統計意味論)

標準APIを使う既存コードの `Some`・`None` の分岐は `Ok`・`Err` へ移し、失敗の伝播には前置 `try` を使える。公開名、利用箇所、仕様と処理系の同期、および標準と公式の両方の検証を実行計画に記録する。 D12の設計判断 実施項目と検証
