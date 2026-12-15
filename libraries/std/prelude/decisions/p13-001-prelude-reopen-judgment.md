# P13-001 Prelude core型 reopen judgment

現在の対応範囲は仕様・API 参照資料を優先します。

判断日: 2026-09-05  
対象slice: `P13-001-prelude`  
対象API: `Never`、`Option<T>`、`Range<T>`、`Record`、`Result<T,E>`、`String`、`Tuple`

## 結論

7型は公開prelude型として維持する。ただし現行v3の一律`opaque`判断は、言語構文と実装の意味を表していないためreopenする。公開分類を次のように固定する。

| 型 | 公開分類 | 型parameter / shape | 構築・値表現 |
| --- | --- | --- | --- |
| `Never` | 言語core builtin bottom型 | 0 | 値を持たない。通常のconstructorとruntime allocationはない |
| `Option<T>` | 言語core builtin closed ADT | 1 | `Some(T)` / `None`は言語core constructor。stdlib constructor surfaceには重複計上しない |
| `Range<T>` | 言語core builtin値型 | 1 | `start .. end`で構築し、両端は同じ`T`。内部carrierは2要素owned aggregate |
| `Record` | 言語core structural型 | label付きrow shape | `{ field: T, ... }`構文で構築。`Record<T>`固定arity nominal型ではない |
| `Result<T,E>` | 言語core builtin closed ADT | 2 | `Ok(T)` / `Err(E)`は言語core constructor。stdlib constructor surfaceには重複計上しない |
| `String` | 言語core builtin UTF-8文字列 | 0 | 公開正準名は`String`。frontend/backend内部の`Str`は同じ型identityへの正規化名 |
| `Tuple` | 言語core structural型 | 0個以上の位置付き要素 | `(T1, ..., Tn)`構文で構築。`Tuple<A,B>`固定arity nominal型ではない |

## Finding判断

### P13-PF01: Tuple可変arity

採用する。仕様の`(T1, T2, …, Tn)`を正とし、v3型surfaceはtype parameterを固定列として持たないbuiltin structural tupleへ変更する。frontendの`Type::app("Tuple", elements)`、backendの`RowTuple`、native `reml_tuple_t { len, items }`を実装ownerとする。明示的な`Tuple<A,B>`を正準ソース表記にはせず、タプル型構文を使う。

### P13-PF02: Record row shape

採用する。仕様のlabel付き構造的等値性を正とし、v3型surfaceは`Record<T>`をやめ、type parameterを固定列として持たないbuiltin structural recordへ変更する。frontendのfield型列だけでは公開row shapeを完全に表せないため、P13-001では少なくともfield labelの順序非依存、異なるfield集合の不一致、任意field数を試験する。row polymorphismの追加構文はこのsliceで発明しない。

### P13-PF03: Option / Result constructor

言語core constructorとして解決する。`Some` / `None` / `Ok` / `Err`は型検査器・pattern exhaustiveness・generic ADT carrierが所有する組込みconstructorであり、標準ライブラリの名称移行対象constructor 117件へ追加しない。v3型surfaceは`opaque`ではなくbuiltin ADTとし、runtime layout ownerをgeneric Reml ADTへ接続する。constructor arity、payload型伝播、網羅性をfrontend試験で固定する。

### P13-PF04: String / Str正規化

公開正準名を`String`とする。`Str`は現行ソース互換名、`Text`は既存parser互換表記として同じ`BuiltinType::Str`へ正規化するが、最終referenceの主導線には出さない。v3型surfaceに互換aliasを記録し、型検査では3表記が同じ型identityであること、backend/nativeでは`reml_string_t`を使うことを固定する。削除はP20/P80のM4条件と別承認なしに行わない。

## Rangeの実装差分

現行frontendは`..`を`BinaryOp::Custom("..")`として両辺をunifyした後、結果を数値型へ落としている。backendは同演算子をunsupportedとしてnullへ回復する。この状態は`Range<T>`公開型を実装済みとは証明しない。

P13-001では次を行う。

1. `start .. end`の推論結果を`Range<T>`にする。
2. MIRで型を`Range<T>`として保持する。
3. LLVM loweringで両端を2要素owned aggregateへ格納する。
4. 両端型不一致を`type.mismatch`で拒否する。
5. AOT smokeでrangeを構築・copy/dropし、最終live owner 0を確認する。

Rangeの包含端、step、iteration APIは別の関数契約が必要になるため、この型sliceでは追加しない。現行`..`は半開区間の構築構文とし、公開内部layoutは安定ABIとしない。

## 所有権とavailability

- `Never`は値が存在せずlifecycle非該当。
- `String`、`Tuple`、`Record`、`Option`、`Result`、`Range`のheap/nested payloadはReml ARCまたは即値boxingを用い、aggregate dropが各owned payloadを一度だけ解放する。
- frontend/MIRはportable。
- native AOTは現行macOSで実測し、Linux/Windows/Wasm/JITは未採取をavailableへ外挿しない。
- constructorはcore構文として利用可能だが、stdlib constructor manifestの件数には含めない。

## 変更範囲

- `docs/spec/1-2-types-Inference.md`
- `compiler/contracts/src/stdlib/v3/declaration_catalog/prelude.rs`
- `compiler/contracts/src/stdlib/v3/declaration_catalog/mod.rs`
- contract生成投影
- frontendのrange推論とprelude型試験
- backendのrange aggregate loweringと試験
- Reml fixed-pipeline smoke
- P13 domain/closure evidence、ledger、queue、state、handoff

既存の117論理constructor、281物理constructor surface、その他のAPI母数は変更しない。

## 終了条件

- 7型の生成契約が上表の分類・shape・ownerを表す。
- `Tuple` / `Record`を固定arity型として表示・検査しない。
- `Option` / `Result` constructorのarity・payload・exhaustiveness試験がPASSする。
- `String` / `Str` / `Text`の型identity同値性と、正準表示名`String`を証拠化する。
- `Range<T>`のsuccess、異型境界failure、MIR、LLVM、AOT lifecycleがPASSする。
- closure evidence v2のG0〜G11、formal gate、7 APIの`complete / input-ready`が揃う。
