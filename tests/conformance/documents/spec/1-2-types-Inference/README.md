# 1.2 型と推論の確認用サンプル

## 合成型の宣言（2026-10-30）

[composite_types.reml](../../../../compatibility/documents/1-2-types-Inference/composite_types.reml)は、[仕様A.2](../../../../../spec/values/values-and-types.md#a2-合成型データ構造の表現)の宣言例と同一である。利用者定義のChoice/Outcomeと、tuple・固定長配列・slice・record・関数・参照のaliasを含む。起動用のmainは持たない。

同じHEADの既存frontendで構文・型検査とAST/MIR出力を確認した。値の実行、参照の寿命、native ABI、全targetの検証を示す例ではない。検証入力、コマンド、診断、SHAと実行範囲は`reports/spec-readability-revision/SRR-20261030-23/`に記録している。

同作業の別入力では、tuple・recordの順序・Neverを含む分岐・Orderingの補助MIR実行を確認した。これらの成功を、宣言例のすべての型や処理系の適合へ広げない。型表記と内部wireの対応、F60/F68/F69の残件は実行台帳を参照する。

## ジェネリクスとニュータイプ（2026-10-30）

- [generic_values.reml](generic_values.reml)は[仕様A.3](../../../../../spec/values/type-inference.md#a3-型変数とスコープジェネリクス)の`id`/`swap`宣言に`main`を加えたもの。`id`の`Int`/`Bool`での利用と、入れ替えたタプルの要素の合計を確認し、42を返す。
- [newtype_values.reml](newtype_values.reml)は[仕様A.4](../../../../../spec/values/values-and-types.md#a4-型エイリアス別名とニュータイプ)の完全例と同一。`Id`の同一性と`UserId`の明示的な生成・受渡しを示し、元の`raw`から42を返す。ニュータイプの分解を実行する例ではない。

両例は既存frontendの構文・型検査と補助MIR実行で確認した。選定した別入力では、aliasの構造的同一性・循環/展開上限、型引数の個数、宣言ごとの型パラメータのスコープを比較した。全称性と本体の検査はF70、newtypeの暗黙変換/分解はF29に差を残している。結果・引数・入力/バイナリSHAは`reports/spec-readability-revision/SRR-20261030-24/`に記録した。公開CLI、全engine、ABI・性能、高ランク/高カインド型の検証ではない。

## 数値cast（2026-10-30）

[numeric_cast_values.reml](numeric_cast_values.reml)は[仕様A.6](../../../../../spec/values/values-and-types.md#a6-数値演算とキャスト型変換の挙動)の完全例と同一である。42をInt8へ縮幅してIntへ戻し、3.75をIntへ0方向に丸め、42を返す。正確な公開入力を既存frontendで静的検査し、同一入力の補助MIR実行も42だった。

選定した別入力では、通常整数演算のoverflow/0除算、castの成功・失敗、Float32丸め、NaN/負のゼロ、標準数値APIのavailabilityを比較した。定数overflowとshiftはF71、castの幅/範囲/診断はF72、浮動小数点の単項負号はF73へ差を残している。検証記録は`reports/spec-readability-revision/SRR-20261030-25/`。debug/release切替え、公開CLI、native/AOT、全engine/型/境界やIEEE全体の適合は検証していない。以前の`type-cast-print-audit/`は過去のパイプライン監査資産として保持する。

## トレイトの宣言と呼出し（2026-10-30）

[trait_values.reml](trait_values.reml)は[仕様B.1](../../../../../spec/values/traits.md#b1-トレイト宣言の基本)と同一の完全例である。`Measure<Int>`の実装を、`Measure::measure`の省略形と`via(Measure<Int> for Int)::measure`の完全形で呼び、結果の和42を返す。正確な公開入力を静的検査し、同一入力の補助MIR実行を確認した。

旧Add例と[sec_b_1.reml](../../../../compatibility/documents/1-2-types-Inference/sec_b_1.reml)は保持する。実装側の型注釈省略を受理できる範囲はF75で、演算子と組込みtrait identity/利用者implの接続はF74で照合する。通常のtrait呼出しの成功を、利用者のAddと`+`が同じ経路で実行される証拠にはしない。入力/診断/引数/AST/MIR/バイナリSHAは`reports/spec-readability-revision/SRR-20261030-26/`に記録した。public MIR/AOT、package artifact、全トレイト/演算子を今回再検証したものではない。

## 関連item・supertrait・where（2026-10-30）

- [associated_values.reml](associated_values.reml)は[仕様B.2.1](../../../../../spec/values/traits.md#b21-関連itemとsupertrait)と同一で、親traitの要求、関連型、default constを使う。viaの型・関数・定数の選択から42を返す。
- [where_values.reml](where_values.reml)は[仕様B.3](../../../../../spec/values/traits.md#b3-トレイトを用いた型の制約where-句)と同一で、Int/Boolの異なるScore実装をgeneric関数経由で呼び42を返す。

正確な公開ファイルの静的検査と、同一入力の補助MIR実行を確認した。別入力ではwhereの二記法・関数alias、alias重複/newtype区別、異なるtrait引数の要求、supertrait/関連型の欠落とcycle、同一moduleの固有implを比較した。package全体の孤児規則の例/手順の差と、同じpackageの別moduleの入口はF76へ残す。記録は`reports/spec-readability-revision/SRR-20261030-27/`。

public CLI/AOT、package artifactの発行・cache・LSP、全高階/再帰経路、fuel上限を今回実行した証拠ではない。[sec_b_3.reml](../../../../../compiler/frontend/tests/regression/documents/1-2-types-Inference/sec_b_3.reml)は前提を省略した旧説明の資産として保持する。

## 型スキームと利用ごとの具体化（2026-10-30）

[polymorphic_values.reml](polymorphic_values.reml)は[仕様C.1](../../../../../spec/values/type-inference.md#c1-型推論の基本ステップhindley-milnerベース)と同一の完全例である。一つの`let id`をInt/Boolで利用し、42を返す。正確な公開ファイルの構文・型検査と、同一入力の補助MIR実行を確認した。型ごとの機械語生成や、全束縛の一般化への適合を示す例ではない。

別入力では、型注釈との不一致、外側の環境への依存、occurs check、明示型パラメータ、関数呼出しとラムダ、単相/多相候補のvar、具体化済みList/Map、tuple/recordの分解を比較した。F70の全称性、F77の値分類・効果・注釈、F78の分解後の量化に差を残した。記録は`reports/spec-readability-revision/SRR-20261030-28/`。旧CH1-INFの2例は正確な入力を検査し、format引数と値制限の拒否を区別して保持した。公開CLI/AOT、効果設定の全モード、全パターン・全engineは今回検証していない。

## リテラルと引数の検査（2026-10-30）

[literal_arguments_values.reml](literal_arguments_values.reml)は[仕様C.4.2](../../../../../spec/values/type-inference.md#c42-ガイドされる関数の型チェック)と同一の完全例である。配列要素をIntと推論し、名前で指定したbaseと、省略したextraの既定値2から42を返す。正確な公開ファイルの静的検査と、同一入力の補助MIR実行を確認した。

別入力ではInt/Floatの既定型、固定幅期待型の伝搬位置、配列の要素型/長さ/空値、名前付き引数と既定式の拒否、Generatorの明示/省略注釈と送出文脈を比較した。F55/F60/F61/F67/F68、診断のF28と評価順/混在のF40/F43、送出境界のF52を保持する。Generatorの正確な宣言例は既存の[generator_values.reml](../1-1-syntax/generator_values.reml)と同じで、現行frontendの拒否を記録している。注釈を省略した対照も補助MIRではyield未処理で停止し、送出・再開を確認したことにはしない。記録は`reports/spec-readability-revision/SRR-20261030-29/`。全数値/配列/呼出し、公開CLI/AOT、全engineの検証ではない。

## recordの構造と伝播の型（2026-10-30）

- [record_values.reml](record_values.reml)は[仕様C.5](../../../../../spec/values/values-and-types.md#c5-レコードの初期化ルール)と同一で、fieldの記述順が違う二つのrecordを同じ引数型へ渡し42を返す。
- [propagate_values.reml](propagate_values.reml)は[仕様C.6.1](../../../../../spec/control/failure-and-cleanup.md#c61-の型制約)と同一で、Option<Int>の成功値を取り出してOption<Bool>を作り、42を返す。

正確な公開ファイルを静的検査し、本文・公開ファイル・補助MIR実行の入力が一致することを確認した。別入力ではrecordの重複/過不足/未知field、ASCII/非ASCII名の評価順、panicの推移的効果と禁止属性、Option/Resultの成功/失敗・境界・error型を比較した。通常の効果注釈とDSL許可集合の照合はF79へ残す。native recordの格納順は実装の読取りで確認した範囲である。記録は`reports/spec-readability-revision/SRR-20261030-30/`。全ABI/効果集合/動的call/全伝播経路、公開CLI/AOTの検証ではない。

## パターンの型と網羅性（2026-10-30）

[pattern_values.reml](pattern_values.reml)は[仕様D.1](../../../../../spec/values/patterns.md#d1-マッチパターンの整合性チェック)と同一の完全例である。tupleからReadingを取り出し、MeasuredのInt payloadをガードと本体で使い、42を返す。ガードのないMeasuredとMissingも処理する。正確な公開入力の静的検査と、同一入力の補助MIR実行を確認した。

別入力ではtuple/constructorのarity、入れ子の型、record/slice/range/guard、網羅性不足・到達不能、型スキームの引継ぎを比較した。整形前後とアーム順・guardのsemantic-queryで、match identity/coverage digestとTyped/MIR digestも照合した。対象型のF80、sliceの被覆・実行時照合のF81、既存F26/F38/F41/F47/F54/F78は未修正である。記録は`reports/spec-readability-revision/SRR-20261030-32/`。公開CLI/AOT、全pattern・全engine、proof全体の適合を示すものではない。

## 公開境界・DSL署名・パーサー型（2026-10-30）

仕様E〜Gでは、公開itemの型情報、利用者が構築する6 fieldのDslExportSignature、共有descriptorとmanifest比較、Parserの成功値型を分けて読む。DSL recordの宣言は前提型を要する断片であり、Gのmap/or_elseは本体を省略した署名の抜粋である。

同一packageの2source moduleで公開generic関数をInt/Boolへ使う入力は静的受理・補助MIRで42、privateの対照は拒否された。別入力ではDSL descriptorの一致と5項目のdrift、公開性・属性、6 field recordの構築とwire専用field混入、mapの型整合を比較した。std.parse.or_elseの未解決とstd.parse.orの受理/異型拒否はF82へ残す。metadataの一致を、F22の公開する値の型やF79の潜在効果の適合へ代用しない。記録は`reports/spec-readability-revision/SRR-20261030-33/`。全package・parser実行・LSPの実通信・公開CLI/AOT・全engineの検証ではない。

[sec_f.reml](../../../../../compiler/frontend/tests/regression/documents/1-2-types-Inference/sec_f.reml)は旧DSL署名のfieldと前提型を含む歴史的な宣言断片、[sec_g.reml](../../../../compatibility/documents/1-2-types-Inference/sec_g.reml)は状態を渡す旧Parserモデルとして保持する。正確な既存ファイルも静的検査したが、未解決の型等で拒否された。現在の6 field recordや抽象Parser型と同一の完全例ではなく、前提不足の拒否を現行APIすべての未実装に読み替えない。

## 診断を読むための拒否例（2026-10-30）

- [diagnostic_type_mismatch.reml](../../../../compatibility/documents/1-2-types-Inference/diagnostic_type_mismatch.reml)は、戻り値Intに対してBoolを返す宣言で、`type.mismatch`を期待する。
- [diagnostic_missing_trait.reml](../../../../compatibility/documents/1-2-types-Inference/diagnostic_missing_trait.reml)はB.3の完全例からBool用Score implを除いたもので、`read_score(true)`の`typeclass.obligation.missing`を期待する。

両方とも[仕様H](../../../../../spec/values/type-inference.md#h-付録分かりやすいエラーメッセージの提供)の表示モデルの前提を含む。正確な公開入力を静的検査し、診断と実行用MIR非発行を確認した。表示モデルは端末の文言・配置・JSON fieldそのものではなく、期待/実際や不足制約、primaryとnotes等を読むための例である。全診断のhint/FixItやCLI-LSPの位置変換の適合を示すものではない。記録は`reports/spec-readability-revision/SRR-20261030-34/`。拒否例のためプログラム実行は行わない。

## 以前の例

[sec_a_2.reml](../../../../../compiler/frontend/tests/regression/documents/1-2-types-Inference/sec_a_2.reml)は、以前のOption/Resultの定義例に対応する資産として保持する。今回も構文・型検査では受理されたが、現在の本文と同一の利用者定義例ではない。他の既存secファイルの検証状態は、それぞれの作業範囲で確認する。
