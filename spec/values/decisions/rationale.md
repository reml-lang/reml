# spec/values の設計判断

比較時の記録から、この領域の判断と理由を収録しています。現在の規則と対応範囲は仕様・API 参照資料を優先します。

## N29 検査済みの型の構築と更新

2026-12-03 JST 採用。`@invariant` の撤去にあたり、型の条件を保証する必要がある値は、内部表現を隠し、検査付きの公開構築APIを通して作る。例えば `Span::new(start, end)` は `start <= end` を確認し、条件違反を `Result` の型付き `Err` で返す。 [撤去前の型不変条件と実行時検査](../../compile-time/attributes.md#477-型の不変条件と検証時の型表現) [Rustの検査付き構築の例](https://doc.rust-lang.org/stable/core/num/struct.NonZero.html#method.new)

検査済みの型の更新には `Span::with_end(span, end)` などの検査付きAPIを使う。複数の値を変更する場合は変更後の組をまとめて検査し、成功すれば新しい値を返す。失敗時も元の値はそのまま使える。通常のレコードの `with` はD10の規則に従う。 D10の設計判断

デコードやFFIでは、外部入力をまず入力用の値として受け取り、検査済みの型へ変換するときに公開構築APIと同じ条件を検査する。例えば `Span::new(3, 10)` は成功し、その区間の終了位置を2に更新する場合も、外部から `(3, 2)` を受け取る場合も、同じ区間の条件で拒否する。 [Serdeの失敗を返す変換](https://serde.rs/container-attrs.html) [Javaレコードの再構築](https://docs.oracle.com/en/java/javase/26/language/records.html)

D23の撤去作業では、必要な実行時検査を構築・更新・デコード・FFIの各入口へ移してから、`@invariant` の属性と汎用計装を撤去する。正常値と不正値、更新失敗後の元の値、各入力経路での条件違反の返却、公開APIの外からの直接構築・更新の拒否を確認する。 D23の撤去計画
