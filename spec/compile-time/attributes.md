# 属性契約

属性の付与対象・引数・検査順と、条件付きコンパイル、警告、互換性の規則を定めます。

<a name="1-9--属性契約"></a>
<a name="章の案内"></a>

## 属性契約の読み方

属性は、宣言やブロックに付けて、検査する契約、コードの採用条件、最適化要求などを指定する。

本章は、コンパイラが名前と意味を定める属性（compiler-owned 属性）の正本である。

属性ごとの正準名、引数の構造、付与できる対象、評価段階（phase）、安定性（stability）は本章を優先する。詳細な意味は各専門章でも説明する。

属性契約を版付きで表す schema は `reml.attribute-contract/1` とする。

属性名が登録されていることや構造検査を通ることだけでは、後段の意味検査や実行を完了したことにはならない。

| 知りたいこと | 参照先 |
| --- | --- |
| 属性の書き方と検査の順序 | 本章[正準構文と namespace](#1-正準構文と-namespace)・[共通構造契約](#2-共通構造契約)。宣言中の例は[属性（Attributes）](#b6-属性attributes) |
| 個々の属性の名前・引数・対象・反復可否 | [versioned catalog](#3-versioned-catalog) |
| 条件を評価してコードを採用する順序 | [条件付きコンパイル](#cfg_attribute) |
| 確保・値の破棄・不安定機能の検査 | [属性固有の検査と警告](#4-選定意味) |
| 検査結果を実行用の成果物へ引き継ぐ契約 | [実行artifact対応](../../compiler/execution/reference/language-implementation.md#5-実行artifact対応) |
| 未対応属性と、安定性・別名・互換性の扱い | [未対応安全契約](#6-未対応安全契約)・[stability・alias・互換性](#7-stabilityalias互換性) |

<a name="1-正準構文と-namespace"></a>

## 属性の書き方と検査順

属性名と引数の書式を確認してから、コードの除去前後に行う検査の順序を読む。

属性は単独で `@name`、`@name(arguments)` と書くか、同じ付与先の属性を `@[pure, inline]` のようにまとめて書く。`@` を開始記号とし、Rust 風の `#[name(...)]` は属性として受理しない。

囲みには一つ以上の項目を置き、コンマで区切る。各項目は名前と任意の引数列からなる。改行でき、末尾のコンマも許す。`@[pure]` と `@[pure,]` は有効。`@[]`、`@[pure inline]`、`@[pure, @inline]`、囲みの入れ子は構文エラーになる。引数内のコンマや角括弧は項目の区切りに数えない。

```reml
@cfg(feature: "fast")
@[pure, no_panic]
@inline("always")
fn identity(x: int) -> int = x
```

単独形と囲み形を併用できる。付与先ごとに囲みを記述順に展開し、すべての項目の名前・対象・引数・反復可否を検査する。`@pure @[inline, pure]` では二度目の `pure` が重複となる。属性ごとの安定性や効果は変わらない。

囲みの中の `cfg` も宣言またはブロック全体の採否を決める。`@[cfg(feature: "fast"), inline]` で条件が偽なら宣言全体が除かれる。複数の `cfg` は記述順に判定し、偽になった時点で後続の条件評価を打ち切る。一つの `all` には合成しない。除去前の構造検査では条件が偽でも未知属性などを報告する。

compiler-owned 属性の名前は、名前空間で修飾しない lower snake case とする。登録されていない名前は `language.attribute.unknown` で拒否する。

`arguments` は、その属性の引数列を表す。位置引数は `@inline("always")` のように書き、名前付き引数は `@ignore(reason: "...")` のように `field: value` と書く。名前付き引数や `@cfg` の照合条件に `=` または `==` を使うと、区切り記号の位置を指して `:` を案内する構文エラーになる。

引数の有無、数、名前、値の種類は[versioned catalog](#3-versioned-catalog)の属性ごとの schema に従う。一般の関数呼出しと同じ引数を自由に指定できるわけではない。

plugin / DSL 固有のメタデータは、compiler-owned 属性名を偽装せず、各拡張機構が所有する修飾された名前空間と schema を用いる。その具体的な記法と解釈は拡張機構の契約に従う。

この区別は、compiler-owned 属性の `@name` に任意の修飾名を指定できるという規則ではない。

検査は次の順序で行う。

1. 構文解析（parse）で、属性とその付与先の構文を読む。
2. 属性の構造検査で、名前、付与対象、引数、反復可否などを確認する。
3. `@cfg` の条件を評価し、採用しない宣言などを除去する（pruning）。
4. 残ったコードの名前を解決する。
5. 型・効果・capabilityの条件を検査する。
6. MIR、backend、runtimeの順に、それぞれが担当する契約を扱う。

`@cfg` で除去された宣言は、名前解決以降の検査対象にならない。

ただし、除去より前にある構文解析と属性の構造検査は省略しない。条件が偽になることを理由に、不正な構文や未知の属性を許すことはできない。

`@cfg` の短絡評価などの詳細は[`@cfg`](#41-cfg)に従う。

一覧の `phase` は、その属性が意味を持つ最初の段階を示す。

たとえば意味をbackendで扱う属性も、名前や引数の構造は除去前に検査する。構造検査の段階と、属性の意味を検査・利用する段階を区別する。

<a name="b6-属性attributes"></a>
<a name="属性attributes"></a>

### 宣言に付ける属性の例

属性の表記と構造検査は[正準構文と namespace](#1-正準構文と-namespace)と[共通構造契約](#2-共通構造契約)、Capability IDは[capability identity](../control/effects.md#42-capability-identity)も参照してください。

属性は宣言やブロックの前に置き、検査する契約・採用条件・最適化要求などを指定します。複数の属性は `@[pure, inline]` とまとめても、`@pure @inline` と並べても、行を分けても同じ順に適用します。

位置引数と名前付き引数を使う形は `@name(value, key: value)` です。ただし、どの引数と付与対象を許すかは属性ごとに異なります。

属性を複数行に分けるときも、項目の間にはコンマを置きます。次の例の `"unit"` と `"fast"` は一つの `tag` の引数です。テストには `tag`、`timeout`、`serial` の三つの属性が付きます。

```reml
@[
  tag("unit", "fast"),
  timeout("2s"),
  serial(reason: "共有の時計を使う"),
]
test adds_values "和を調べる" {
  expect 1 + 1 == 2
}
```

`@` が唯一の正準の開始記号であり、Rust風の `#[name(...)]` は受理しません。

コンパイラが意味を定める属性（compiler-owned属性）の正準名・対象・引数・反復可否・評価段階・安定性は、[属性カタログ](#3-versioned-catalog)が定めます。

「関数に付けられる属性」から「型やtraitにも付けられる」と一般化しないでください。

以下はcompiler-owned属性の構造診断です。

plugin/DSL固有metadataは、その拡張機構が所有するqualified namespaceとschemaに従い、compiler-owned名を偽装しません。

| 構造上の違反 | 診断 |
| --- | --- |
| 登録されていない属性名 | `language.attribute.unknown` |
| 付与対象が許可されない | `language.attribute.invalid_target` |
| 引数の数・名前・値の型などが不正 | `language.attribute.invalid_arguments` |
| 反復不可の属性を重ねる | `language.attribute.duplicate` |

次の宣言例では、`identity`は入力をそのまま返し、`pass`はその関数を呼びます。

`@pure`と`@no_panic`は検査する契約、`@inline("always")`は最適化要求です。

```reml
module sample.attributes

@[pure, no_panic]
pub fn identity(value: i64) -> i64 = value

@inline("always")
fn pass(value: i64) -> i64 = identity(value)
```

対応する [attributes_basic.reml](../../tests/conformance/documents/spec/1-1-syntax/attributes_basic.reml)は `main` から `pass(42)` を呼ぶ確認用の例です。

MIRに属性が伝わることと、LLVMで実際にinline化されたことは別に確認します。

**最適化要求。** `@inline` / `@inline("always")` / `@inline("never")` の対象は関数とimpl内の関数です。実体を持たないtrait項目を対象に広げません。

それぞれTyped/MIRの `inline` / `inline:always` / `inline:never` を経て、LLVMの `inlinehint` / `alwaysinline` / `noinline` 要求へ伝わります。要求の有無で観測可能な意味を変えず、実際のinline化や性能向上までは保証しません。

現行の未対応形である再帰・async関数については、`backend.inline.unsupported_*` で成果物の公開を拒否します。

**Capability要求。** `@requires_capability(id: "...", stage: "...")` は関数またはtestに付け、IDとstageを指定します。IDは小文字ASCIIのsegmentをドットで接続し、stageは `stable` / `beta` / `experimental` のいずれかです。

反復した要求はANDとして扱い、すべての要求について、コンパイル時と実行時の両方で、要求と**同じ ID** の grant が要求 Stage を満たす必要があります。同stageの別IDは代用できず、同一IDの重複も拒否します。

Typed/MIRと `reml.capability-requirement/2` はID、target、宣言stage、compile grant、runtimeで有効なgrantを別々に保持し、backendでも `backend.mir.capability.*` で照合します。

IDを持たないv1 artifactは移行診断の対象です。

realm・Registryとの接続で残る差はF34、FFI呼出しの安全境界はF30で扱います。 実行台帳のF34・F30

**未対応の属性。** `@reentrant` / `@no_audit` は、安全な継続・監査抑止の意味をまだ保証しないため `language.attribute.unsupported` で拒否します。

属性が登録済みであることと、その利用を許すことを区別してください。

**外部関数の属性。** extern関数では `@link_name` / `@target` / `@callconv` / `@ownership` を使います。`extern` 宣言の全体には `@link` を付け、必要な OS のライブラリを指定します。

署名、ABI、symbol、可変長引数の有無、target、呼出規約、引数/返値ごとの所有権契約をTyped/MIRに保持し、呼出式は解決済み `extern_binding` を参照します。

- 所有権の選定形はborrowed parameter、transferred parameter、owned returnであり、pointer/reference型だけに指定します。全pointer subjectを `reml.ffi-ownership/1` で覆う必要があります。
- 旧名 `ffi_link_name` / `calling_convention` と旧 `@ownership("...")` は受理・自動変換しません。
- 固定長scalarのC ABIと選定済みpointer shapeをloweringし、未対応の署名・可変長引数形・ABI や、対象ターゲットと呼出規約の不一致は `backend.mir.extern.*` で拒否します。詳細は[FFI](../boundaries/native-interop.md#45-ffi)を参照してください。

<a name="3-versioned-catalog"></a>

## 属性カタログ

一覧の値を使う際は、対象集合の略記を展開し、構造契約と意味の担当を同じ属性名で照合する。

以下の27属性について、sourceに書くための構造契約と、検査・利用する側の責務を分けて示す。

2つの表は、同じ属性名で対応付けて読む。

属性の安定性と反復可否は別の条件であり、安定性の利用条件は[stability・alias・互換性](#7-stabilityalias互換性)、反復と引数違反は[共通構造契約](#2-共通構造契約)に従う。

| 表の項目・記法 | 読み方 |
| --- | --- |
| 対象（target） | 付与できるASTの区分。名前はcompiler registryの `AttributeTarget` と一致する。名前が似た別の区分へ許可を広げない |
| `Fn` / `ExternFn` | `Fn` は `Function, ImplFunction`、`ExternFn` は `ExternFunction` の略記 |
| 引数schema | `none` は引数なし。`positional` は位置引数で、`1` は1個、`0..1` は省略または1個、`1..N` は1個以上。`named` は名前付きfieldで、`required` は必須、`optional` は任意 |
| 値の種類 | `non-empty string` / `non_empty_string` は空でない文字列リテラル、`string[]` は文字列リテラルの配列、`enum(...)` は列挙された文字列のいずれか。`expression` はRemlの式を読み、要求される型などは個別の意味契約で検査する |
| 評価段階（phase） | 属性が意味を持つ最初の段階。後段のconsumerでも追加の照合を行う場合がある。構文・構造検査の順序は[正準構文と namespace](#1-正準構文と-namespace)を参照する |
| 意味の担当（semantic owner）とcarrier | どの担当が契約を構成・検査し、どの構造や成果物に情報を保持するかを示す。型やfield名の記載だけで、全targetの実装・検証完了を主張しない |

`CfgTargets` は次の18 targetの集合である。

たとえば `ExternBlock` と `ExternFunction`、`Trait` と `TraitMethod` は異なる区分なので、一方の許可を他方へ読み替えない。

| 区分 | `CfgTargets` に含むtarget |
| --- | --- |
| モジュール | `Module`, `ModuleDeclaration` |
| 関数・test | `Test`, `Function`, `ActivePattern`, `FunctionSignature` |
| 型・trait・impl | `Type`, `Struct`, `Enum`, `Trait`, `Impl` |
| 束縛 | `Let`, `Var`, `Const` |
| その他の宣言とblock | `ExternBlock`, `Effect`, `Handler`, `Block` |

**条件付きコンパイルとtestの選出情報。**

| 属性（安定性 / 反復） | 対象 | 引数schema |
| --- | --- | --- |
| `cfg`<br>Stable / Repeatable | CfgTargets（上記の18 target） | positional 1 `cfg_predicate` |
| `tag`<br>Experimental / Repeatable（重複値禁止） | Test | positional 1..N non-empty string |
| `timeout`<br>Experimental / Single | Test | positional 1 non-empty string。正の整数に `ms`・`s`・`m` を続けた時間を文字列で指定する |
| `ignore`<br>Experimental / Single | Test | named required `reason:non_empty_string` |
| `serial`<br>Experimental / Single | Test | named required `reason:non_empty_string` |

| 属性 | 評価段階 / 意味の担当 | 保持・利用する情報（carrier） |
| --- | --- | --- |
| `cfg` | CfgExpansion<br>`frontend.cfg` | `CfgPredicate` |
| `tag` | Discovery<br>`frontend.testing` | test descriptor tags |
| `timeout` | Discovery<br>`frontend.testing` | test timeout |
| `ignore` | Discovery<br>`frontend.testing` | ignore policy |
| `serial` | Discovery<br>`frontend.testing` | schedule constraint |

時間制限は、たとえば `@timeout("250ms")` と書く。test属性の `Discovery` は、タグ・時間制限・無視理由・直列実行条件を選出情報へ保持する段階である。

テスト本体の実行、時間制限の適用、結果の集約までを、この一覧だけで検証済みとしない。

**ネイティブ機能とDSLへの公開。**

| 属性（安定性 / 反復） | 対象 | 引数schema |
| --- | --- | --- |
| `intrinsic`<br>Experimental / Single | Fn | positional 1 non-empty string |
| `unstable`<br>Experimental / Repeatable | Fn | positional 1 enum(`asm`,`llvm_ir`) |
| `dsl_export`<br>Stable / Single | Function, Const | named optional `name:non_empty_string`, `category:non_empty_string`, `version:non_empty_string`, `allows_effects:string[]`, `requires_capabilities:string[]`, `stage_bounds:record` |

| 属性 | 評価段階 / 意味の担当 | 保持・利用する情報（carrier） |
| --- | --- | --- |
| `intrinsic` | TypeEffect<br>`frontend.native` | Typed+MIR attributes |
| `unstable` | TypeEffect<br>`frontend.native` | Typed+MIR attributes |
| `dsl_export` | TypeEffect<br>`frontend.dsl_export` | `DslExportDescriptor` |

`@unstable` は実験的な対象へのopt-inを記録する。正式対応の対象では省略できる。詳細は[native構文の対応表](../boundaries/native-interop.md#c71-ネイティブエスケープハッチinline-asm--llvm-ir)を参照する。

**効果・破棄・capabilityの契約。**

| 属性（安定性 / 反復） | 対象 | 引数schema |
| --- | --- | --- |
| `pure`<br>Stable / Single | Function, ImplFunction, ActivePattern | none |
| `derive`<br>Stable / Single | Type, Struct, Enum | positional 1..N qualified trait name |
| `must_use`<br>Stable / Single | Function, FunctionSignature, ImplFunction, Type, Struct, Enum | none |
| `must_await`<br>Stable / Single | Function | none |
| `no_panic`<br>Stable / Single | Fn | none |
| `no_alloc`<br>Experimental / Single | Fn | none |
| `async_free`<br>Stable / Single | Fn | none |
| `no_blocking`<br>Stable / Single | Fn | none |
| `no_timer`<br>Stable / Single | Fn | none |
| `handles`<br>Experimental / Single | Function, ImplFunction, Handler | positional 1..N qualified effect name |
| `effect_stage`<br>Experimental / Single | Effect | positional 1 enum(`experimental`,`beta`,`stable`) |
| `effect_realm`<br>Experimental / Single | Effect | positional 1 non-empty string |
| `requires_capability`<br>Experimental / Repeatable (AND、同一ID重複禁止) | Function, Test | named required `id:capability_id`, `stage:effect_stage` |

| 属性 | 評価段階 / 意味の担当 | 保持・利用する情報（carrier） |
| --- | --- | --- |
| `pure` | TypeEffect<br>`frontend.effects` | Typed+MIR attributes |
| `derive` | TypeEffect<br>`frontend.typeck` | `MirModule.impls` |
| `must_use` | TypeEffect<br>`frontend.typeck` | `MustUseContracts` |
| `must_await` | TypeEffect<br>`frontend.typeck` | direct-call discard checker |
| `no_panic` | TypeEffect<br>`frontend.effects` | transitive effect row |
| `no_alloc` | MIR<br>`frontend.effects` | `reml.allocation-summary/1` + `reml.allocation-source/1` |
| `async_free` | TypeEffect<br>`frontend.effects` | transitive effect row |
| `no_blocking` | TypeEffect<br>`frontend.effects` | transitive effect row |
| `no_timer` | TypeEffect<br>`frontend.effects` | transitive effect row |
| `handles` | TypeEffect<br>`frontend.effects` | residual-effect checker |
| `effect_stage` | TypeEffect<br>`frontend.effects` | Typed+MIR effect |
| `effect_realm` | TypeEffect<br>`frontend.effects` | Typed+MIR effect |
| `requires_capability` | TypeEffect<br>`frontend.capability` | `CapabilityRequirement` v2 |

**未対応属性と最適化要求。**

| 属性（安定性 / 反復） | 対象 | 引数schema |
| --- | --- | --- |
| `reentrant`<br>Unsupported / Single | Handler | none |
| `no_audit`<br>Unsupported (withdrawn name) / Single | Function, ImplFunction, Handler | none |
| `inline`<br>Experimental / Single | Fn | positional 0..1 enum(`always`,`never`) |

| 属性 | 評価段階 / 意味の担当 | 保持・利用する情報（carrier） |
| --- | --- | --- |
| `reentrant` | Runtime<br>`runtime.effects` | no public carrier |
| `no_audit` | TypeEffect<br>`frontend.audit` | 移行診断のみ。公開carrierなし |
| `inline` | Backend<br>`backend.optimizer` | `TypedFunction.attributes` → `MirFunction.attributes` → LLVMのinline要求 |

**外部関数の契約。**

| 属性（安定性 / 反復） | 対象 | 引数schema |
| --- | --- | --- |
| `link`<br>Experimental / Repeatable | `extern` のまとまり | named: exactly one of `framework:string` / `library:string`。名前は英数字と `_`、`+`、`.`、`-` だけで、先頭の `-` は不可 |
| `link_name`<br>Stable / Single | ExternFn | positional 1 non-empty string |
| `target`<br>Experimental / Single | ExternFn | positional 1 canonical target triple |
| `callconv`<br>Experimental / Single | ExternFn | positional 1 enum(`c`,`system`,`aapcs64`,`win64`) |
| `ownership`<br>Experimental / Repeatable | ExternFn | named: exactly one of `parameter:string` / `result:true`; required `mode`; optional `lifetime`,`mutability`,`nullable`,`allocator`,`destructor` |

| 属性 | 評価段階 / 意味の担当 | 保持・利用する情報（carrier） |
| --- | --- | --- |
| `link` | TypeEffect<br>`frontend.ffi` | `MirExternBinding.links` |
| `link_name` | TypeEffect<br>`frontend.ffi` | `ExternContract.symbol` |
| `target` | TypeEffect<br>`frontend.ffi` | `ExternContract.target` |
| `callconv` | TypeEffect<br>`frontend.ffi` | `ExternContract.calling_convention` |
| `ownership` | TypeEffect<br>`frontend.ffi` | `reml.ffi-ownership/1` |

FFI属性については、`TypeEffect` でextern契約を構成・保持し、その後backendがtarget・callconv等を、backend/runtimeが所有権を照合する。

前段で保持できることと、後段の条件を満たして呼び出せることを区別する。

組合せの制約と選定済みshapeは[FFI](../boundaries/native-interop.md#45-ffi)を参照する。

<a name="2-共通構造契約"></a>

### 対象と引数の共通規則

引数の違反、別名の正規化、属性自体の反復、診断JSONを順に確認する。

compiler-owned 属性の引数は、属性ごとの schema に照らして検査する。次の違反は、入力を黙って無視したり、別の意味を推測して成功させたりせず、拒否する（fail-closed）。

- 定義されていない名前付き引数（未知field）。
- 必須引数の欠落、同じfieldの重複、許された数を超える余剰引数。
- 引数の値の種類や型の不一致、許容値に含まれない列挙値（enum値）。

名前付き引数の別名（field alias）が定められている場合は、入力境界で正準field名へ正規化する。正準名と別名で同じfieldを指定しても、一つへ統合せず重複とする。

どの別名を受理するかは契約に従い、廃止された別名をこの規則によって復活させない。属性名と別名の互換性は[stability・alias・互換性](#7-stabilityalias互換性)を参照する。

属性自体の反復と、引数fieldの重複は別に検査する。

`Single` は同じ付与対象へ一度だけ指定できる属性、`Repeatable` は複数回指定できる属性を表す。

`Repeatable` でも、同じtag値の重複禁止など、属性固有の制約があればそれに従う。

| 違反 | 診断と扱い |
| --- | --- |
| `Single` 属性を同じ対象へ繰り返し指定する | `language.attribute.duplicate` |
| 属性を許可されない対象へ付ける | `language.attribute.invalid_target` |
| 引数が schema に違反する | 互換性のため維持する主診断コードは `language.attribute.invalid_arguments`。違反の詳細は下記のJSON情報で示す |
| `Unsupported` 属性を使う | `language.attribute.unsupported` で拒否し、成功した成果物（artifact）を生成しない |

引数違反の診断JSONでは、`extensions.attribute` に次の情報を載せる。主診断コードが同じでも、理由と対象fieldを区別して読み取れるようにする。

| field | 内容 |
| --- | --- |
| `name` | 属性の正準名 |
| `reason` | 欠落、重複、型の不一致など、違反の理由 |
| `field` | 問題となる引数field。位置引数の違反など、名前付きfieldを指さない場合は `null` |
| `expected` | schema が要求する条件 |
| `actual` | 検査した入力の状態または種類 |

この共通検査を通っても、属性固有の意味や後段の利用条件を満たすとは限らない。対象、引数、安定性、評価段階を一覧で確認したうえで、[選定意味](#4-選定意味)以降の個別契約へ進む。

<a name="41-cfg"></a>
<a name="条件付きコンパイル属性-cfg"></a>
<a name="c1-条件付きコンパイル-cfg-の効果境界と整合性"></a>
<a name="cfg_attribute"></a>
<a name="条件付きコンパイル-cfg-の効果境界と整合性"></a>

## 条件付きコンパイル

`@cfg` はコンパイル要求の条件に従って宣言やブロックを採用・除去する。基本形は `@cfg(key: "value")` である。

### 条件が参照するキー

| よく使われるキー | 記述例 | 解説 |
| --- | --- | --- |
| `target_os` | `@cfg(target_os: "linux")` | コンパイル対象の OS を指定します。 |
| `target_family` | `@cfg(target_family: "unix")` | POSIX系などをまとめて判定する場合に便利です。 |
| `target_arch` | `@cfg(target_arch: "aarch64")` | CPU のアーキテクチャを表します。 |
| `target_abi` | `@cfg(target_abi: "gnu")` | ABI やツールチェーンの識別子を表します。 |
| `target_profile` | `@cfg(target_profile: "desktop-x86_64")` | CLI 等で設定された特定のプロファイルに基づいて判定します。 |
| `target` | `@cfg(target: "desktop-x86_64")` | compile requestのtarget識別子を照合します。 |
| `feature` | `@cfg(feature: "gpu_accel")` | 明示されたfeature集合に含まれるかを判定します。 |
| `capability` | `@cfg(capability: "unicode.nfc")` | compile requestのcapability集合に含まれるかを判定します。 |

ターゲットの値はコンパイル要求から得る。`feature` と `capability` は明示集合にある値を真とする。採用条件の `capability` を満たしても、呼び出し時は `@requires_capability` の要求に従い、同じ ID の付与と Stage を検査する。 [Capability の要求と付与](../control/effects.md#42-capability-identity)

### 構造検査・採否・選択後の検査

| 段階 | 対象と結果 |
| --- | --- |
| 構文解析・属性の構造検査 | 無効になる予定の枝も、ソースの構文と属性の引数・対象を検査する |
| 条件の検証と評価 | 一般式を任意に実行せず、`CfgKey` と `CfgPredicate` の部分言語として評価する |
| 採用・除去 | 偽の宣言/ブロックを除去し、採否と理由を記録する |
| 名前解決・型/効果・Capability検査 | 残ったコードだけを検査する。除去側の未解決名・型不正・`unsafe` / `ffi` / Capability要求は対象にしない |

たとえば条件が偽になったブロックでも、カタログの引数形式に反する属性は構造検査で拒否される。同じブロックにある型の不整合や `ffi` 呼び出しは、除去後の検査へ渡さない。

### 条件式と短絡

`all(...)` / `any(...)` / `not(...)` で条件を組み合わせる。条件全体や内側の条件は丸括弧で囲める。入れ子の照合条件も `@cfg(all(target_os: "macos", not(feature: "legacy")))` のように `:` で書く。

- `all` は左から評価し、偽になった時点で残りの条件を評価しない。
- `any` は左から評価し、真になった時点で残りの条件を評価しない。
- `not` は条件を1件だけ受け取り、その真偽を反転する。

この短絡により評価しなかった条件については、未知keyや評価環境の不足を診断しない。

同じ対象へ複数の `@cfg` を指定した場合はANDとして扱い、先行する属性が偽なら後続属性の条件を評価しない。

条件は `Equals` / `All` / `Any` / `Not` に検証変換します。`@cfg(key: "value")` は一致判定、`all(...)` はAND、`any(...)` はOR、`not(...)` は否定です。

| 条件の状態 | 扱い |
| --- | --- |
| 実際に評価したkeyが規範のkey集合にない | `language.cfg.unknown_key` |
| 実際に評価したtargetのkeyに必要な値が、コンパイル要求にない | `language.cfg.environment_missing` |
| feature / capability集合に指定した値がない | 偽。targetの値が不足している場合とは区別する |

条件に関する診断は `language.cfg.*` を用いる。

未知の演算子、形式不正、`all(...)` 内の同じターゲットキーに対する矛盾した指定も `language.cfg.*` のエラーである。

### 採用する宣言の例

次はfeatureの採否を返値で確かめる例です。同じ名前の関数は片方だけが採用されます。

```reml
@cfg(feature: "gpu_accel")
fn mode_value() -> i64 = 42

@cfg(not(feature: "gpu_accel"))
fn mode_value() -> i64 = 40

fn main() -> i64 = mode_value()
```

[cfg_features.reml](../../tests/conformance/documents/spec/1-1-syntax/cfg_features.reml)は上と同一です。

明示集合に `gpu_accel` がなければ40、あれば42を期待します。

これは採用条件を示す例で、GPU処理の実装は含みません。

### 除外された名前・診断・採否の記録

偽の `@cfg` で除外された宣言を参照すると、`language.cfg.excluded_name` が参照箇所を指し、偽になった条件と属性の位置を関連情報に示す。条件が `capability` を参照する場合は、ビルド時の採用条件であることを示す。同名の有効な宣言が解決できる場合は、その宣言を使う。

`perform` で参照する効果操作や、パターンの照合で参照するアクティブパターンにもこの診断を適用する。除外された効果を参照した箇所では、除外条件を示して検査を止める。除外されたアクティブパターンを含む `match` では、そのパターンを根拠に残りの分岐が到達不能だと判定しない。

**判定の記録。** `reml.cfg-provenance/1` は、評価環境のSHA-256、対象、predicate、採否、理由をRunConfigへ保持し、MIRの `diagnostics_metadata` にも記録します。frontend CLIでは `cfg.environment_sha256` と、判定記録をJSON文字列にした `cfg.provenance` へ投影します。

採用結果は、要求したtarget名だけでなく、記録された評価環境と残った関数から確認します。

条件全体の記録があることを、短絡で省略した条件まで評価・検証したという意味に読んではならない。

CLI、LSP、AOT、JIT、MIR interpreterは、同じ不変の `CfgEnvironment` と評価器を利用する。

libraryのparse APIにcfg/target環境を明示していない場合は、hostを推測して除去しない。

共通の評価規則を定めることと、各入口・engineの実装を検証することは別である。

<a name="実装との照合"></a>

#### 条件式の組立てと短絡

> **フロントエンドの検査範囲。** 同じ論理式では、短絡される部分の未知演算子・形式不正・矛盾も条件式の組立て時に報告する。先行する別の `@cfg` が偽なら、後続の属性の条件式の組立てを省く。これらの構造検査がどこまで短絡に先行するかは F130 で検討している。 実行台帳

指定ターゲットと検出ホストを分ける規則を実行で比較した結果は C37、提供元のない監査 API への適用は[監査・セキュリティ効果](../control/effects.md#c2-監査セキュリティ効果の扱い)を参照してください。 ターゲットの検証

<a name="4-選定意味"></a>

## 属性固有の検査と警告

本節は、[versioned catalog](#3-versioned-catalog)の構造契約に加えて、属性が何を要求し、どの条件で成立するかを説明する。

情報をTyped/MIRへ保持する段階と、その情報を使って後段の条件を検査する段階を区別して読む。

未対応属性の拒否理由と再開条件は[未対応安全契約](#6-未対応安全契約)を参照する。

<a name="44-no_alloc"></a>

### 確保を禁止する `@no_alloc`

禁止する確保の範囲を確認してから、判定点、summaryと根拠、成果物の受理時の検査へ進む。

`@no_alloc` は、Remlプログラムの実行によって生じる、観測可能な動的heap確保を禁止する契約である。

heap/GCの確保、collectionやtextの容量増加、外へ逃げるclosure環境、runtime/stdlib bridgeによる確保、foreign allocatorの呼出しを対象とする。

stack slot、固定長のaggregate、コンパイラや診断実装自身が行うRustの確保は対象外である（[RDAA-D001](decisions/RDAA-D001-allocation-boundary.md)）。

判定は、型検査で呼出し先を解決した後、最適化・inlining前の規定済みtyped MIR入力に対して行う。

最適化で確保が消えることや、ある1回の実行で確保を観測しなかったことを、許可の根拠にしない。

関数ごとの判定結果をallocation summaryと呼ぶ。

次の順序で安全側へまとめ、**`NoAlloc` だけ**が契約を満たす。

| summary | 意味と契約上の扱い |
| --- | --- |
| `NoAlloc` | 対象範囲の確保を行わないことを証明できた。契約を満たす |
| `MayAlloc` | 確保の要因が既知である。契約を満たさない |
| `Unknown` | 確保しないことを保証できない。契約を満たさない |

順序は `NoAlloc < MayAlloc < Unknown` であり、複数の結果のjoinはこの順序で上位を選ぶ。

呼出し先の `MayAlloc` / `Unknown` を呼出し元へ伝播し、再帰する関数群は強連結成分（SCC）ごとに結果が変わらなくなる固定点まで評価する。

再帰があることだけで `Unknown` とも `NoAlloc` とも決めない（[RDAA-D002](decisions/RDAA-D002-allocation-summary.md)）。

確保の要因と保証できない境界は、`reml.allocation-source/1` の根拠へ記録する。

collection/text growth、`mem` 効果、runtime/stdlib bridge、外へ逃げるclosure、extern・間接呼出しについて、要因の種類（kind）、source範囲（span）、呼出し先（callee）、契約の対象となる関数（contract owner）、stable IDを区別して保持する。

`string` の `+` は、両辺が非空になり得る場合に `text_growth` として記録する。一方の値が空リテラルであれば連結で新たな文字列の格納領域を確保しないが、各オペランド式の確保は通常どおり集計する。 C40の検証記録

`string` の既定比較は、元の列を比較するために新しいヒープ領域を確保しない。明示的な `std.text.unicode.eq_canonical` は、NFCの計算に作業領域を確保し得る。 [文字列の比較](../values/text-and-unicode.md#文字列の等価性とハッシュ)

`Option` や `Result` などの組み込み ADT 比較は、ネイティブの比較で型レイアウトを復元する作業領域を確保し得る。 C55の検証記録

`Slot`・`Buffer`・`ReadView` を呼び出し中に借りる処理は、借用の状態を保持するために領域を確保し得る。借用を受ける関数と借用を行う呼び出しには `implicit_lowering` の根拠を記録する。 [格納位置の借用](../../libraries/std/collections/reference.md#20-slot-と-buffer-の試験提供)

未登録bridge、契約なしextern、動的な呼出し先や分類不能なloweringは `Unknown` とする。

根拠がないことを、確保しない証拠として読み替えない。

Typed/MIRからartifactへは、`reml.allocation-summary/1` と根拠を保存する。

summaryは関数名、parameter、戻り値、`body`、`exprs` の正準表現に対するSHA-256と結び付け、別の本体の判定を流用しない。

importするsummaryの欠落や未知versionを `NoAlloc` と推測してはならない。未知schemaでは保証不能であり、artifact受理側では規定のschema検査によって拒否する。

backendとMIR interpreterは、schemaの欠落・未知version、summaryの不一致、digestの欠落・不一致を、artifactの公開・実行より前に拒否する。

`@no_alloc` に `MayAlloc` / `Unknown` を持ち込んでも契約は成立しない。

本体の digest、および summary と根拠の整合をそれぞれ検査する。`NoAlloc` に `MayAlloc` または `Unknown` の根拠がある成果物は、MIR 実行器と LLVM バックエンドが `allocation_summary.evidence_mismatch` を含む診断で拒否する。

成果物に保存したハンドラ本体のダイジェストを読み戻す際の検査は F35 を参照する。 実行台帳

<a name="derive"></a>

### 実装を作る `@derive`

`@derive(Encode, Decode)` は、型の宣言から `std.encode.data` のトレイトの実装を作る。指定できるのは、`use` で導入した `std.encode.data` の `Encode` と `Decode` だけである。`as` で付けた別名も使える。

```reml
use std.encode.data.{Encode, Decode}

@derive(Encode, Decode)
type Shape =
  | Circle(float)
  | Rect { width: float, height: float }
  | Empty
```

- 対象は、直和型、`struct`、レコード型の別名である。ほかの型、`new` で作る型、`..` を含む変種には付けられない。
- 型引数のある型では、すべての型引数に同じトレイトの制約を付けた実装になる。
- 作った実装は、同じ場所に手で書いた実装と同じように扱う。所有と重複の規則も同じである。
- 指定できない名前や対象は、属性の位置で `typeclass.derive.unsupported` として拒否する。欄の型がトレイトを実装していなければ、その理由を属性の位置で報告する。

値の表し方は[型の変換](../../libraries/std/encode/reference.md#自作の型を変換する)で定める。

<a name="46-discard契約"></a>

### 値の破棄と警告

警告する式文、属性ごとの対象、明示破棄、診断の優先順を確認する。

discard契約は、使用を求める値を暗黙に捨てたことを**警告**する。

検査対象は、blockの末尾式（tail expression）以外に置いた式文である。

末尾式はblockの結果として返されるため、この破棄の検査とは区別する。

禁止する効果の契約エラーとの違いは[属性（アトリビュート）による効果契約宣言](../control/effects.md#c-属性アトリビュートによる効果契約宣言)を参照する。

| 属性 | 検査する値と診断 |
| --- | --- |
| `@must_use` | 選定対象の関数の戻り値、または属性付きの型の値を非tail式文で捨てると `effects.contract.must_use` を警告する |
| `@must_await` | 選定対象の関数を直接呼び、そのFuture/Taskの戻り値を非tail式文で捨てると `effects.contract.must_await` を警告する |

属性を付けられる宣言は[versioned catalog](#3-versioned-catalog)に従う。

`@must_use` は関数系と型系の選定対象に、`@must_await` は通常関数に限る。

`@must_await` という名前だけを根拠に、任意の返値型やimpl内の関数へ対象を広げない。

明示的な `let _ = expr` は意図的な破棄である。

これは、値をawaitしたことや、所有権・効果・解放の条件が免除されることを意味しない。

また、値を名前へ束縛した後の全使用経路を追う検査ではない。

不変束縛をたどって呼び出し先の関数を一つに特定できる場合は、その関数の `@must_use` を適用する。`let callback = compute` を経由した `callback()` の警告は、破棄した呼び出しを指し、契約を付けた `compute` を示す。別ソースやロック済み依存成果物から公開関数を導入した場合も、定義元から引き継いだ契約を使う。

動的なコールバックや実装を特定できない呼び出しでは、戻り値の型に付く契約で判定する。`Result` や `Option` の戻り値を暗黙に破棄した場合は、間接呼び出しでも警告する。

同じ破棄が両方の警告に該当する場合、選定checkerは `must_await` を優先し、同じ式に対して `must_use` を重ねて報告しない。

警告を出したことと、契約エラーにより成果物を拒否したことを混同しない。

破棄警告を出したときの CLI の終了状態と MIR の発行は、選定入力の検証記録にある。 実行台帳

### 不安定機能属性 `@unstable`

式の形とnativeの利用条件は[ネイティブエスケープハッチ（Inline ASM / LLVM IR）](../boundaries/native-interop.md#c71-ネイティブエスケープハッチinline-asm--llvm-ir)も参照する。

`@unstable("asm")` / `@unstable("llvm_ir")` は、包含する関数またはimpl内の関数に付ける。実体を持たないtrait項目や、`unsafe`ブロック自体は付与対象外とする。

異なるkindを指定しても必要なkindの代わりにはならず、同じkindの重複も拒否する。

実験的な対象では、対応する `@unstable` に加え、targetを限定する `@cfg`、`native`と`unsafe`の効果・境界、Experimental StageのCapability許可が必要である。正式対応のtargetでは、`@unstable`を省略できる。 [対応表](../boundaries/native-interop.md#c71-ネイティブエスケープハッチinline-asm--llvm-ir)

以下はそれらの宣言位置を示す例で、返値は `Unit` である。

```reml
@cfg(target_arch: "x86_64")
@unstable("asm")
fn native_marker() -> () !{native, unsafe} = unsafe asm { "nop" }
```

必要なgrantは、この例では `native.asm` である。本体の `unsafe` と `!{native, unsafe}` は別の役割を持つ。

オペランド、結果、型付きABIの条件は[ネイティブエスケープハッチ（Inline ASM / LLVM IR）](../boundaries/native-interop.md#c71-ネイティブエスケープハッチinline-asm--llvm-ir)と[`effect {native}` の意味と境界](../boundaries/native-interop.md#effect_native_semantics_boundary)に従う。

条件付きコンパイルで除去された関数の本体は、そのターゲットでの検証対象外となる。

### ネイティブ intrinsic 属性 `@intrinsic`

付与対象と引数、属性の評価段階は[versioned catalog](#3-versioned-catalog)で確認する。

`@intrinsic` は関数または impl 内の関数に付け、LLVM intrinsic などとの対応を指定する。引数は `llvm.sqrt.f64` のような**非空の文字列リテラル1つ**である。

文字列を計算する式は評価しない。

引数と付与対象を検査する。属性を付けた関数には `native` 効果注釈が必要である。

```reml
@intrinsic("llvm.sqrt.f64")
fn sqrt_f64(x: f64) -> f64 !{native} = x

@cfg(target_arch: "aarch64")
@intrinsic("llvm.ctpop.i64")
fn popcount(x: i64) -> i64 !{native} = x
```

この2関数は属性と署名の宣言例である。本体の `x` は型を与えるための仮実装である。

ターゲット別の選択、lowering、実際の演算はバックエンドの検査対象である。

`native` の境界は[`effect {native}` の意味と境界](../boundaries/native-interop.md#effect_native_semantics_boundary)を参照する。

<a name="7-stabilityalias互換性"></a>

## 安定性・別名・互換性

stabilityは属性を利用できる条件と互換性の状態を表す。

catalogへの登録、構文の受理、最終consumerでの対応はそれぞれ別に確認する。

| 状態 | 利用・対応の条件 |
| --- | --- |
| `Stable` | M4相当の最終consumerと公開E2Eを必須とする。edition内のsource/wire契約を維持する |
| `Experimental` | 意味のownerと、未選定のshapeを拒否する境界を持つ。将来互換性は保証せず、利用者の明示記述をopt-inとする |
| `Internal` | public sourceで必ず拒否する。外部利用の互換性は保証しない |
| `Unsupported` | public sourceまたは最終consumerで必ず拒否し、成功artifactを生成しない。既知名への診断を利用許可と読み替えない |

M4では、最終consumerへの到達だけでなくartifact互換性、CLI/LSP/formatter/文書の同期、公開E2Eを確認する。

`Experimental` は、[RACM-D008](decisions/RACM-D008-stability-alias-lifecycle.md)が定めるM3以上を前提とし、使用可能なshapeと個別の利用条件を本章で確認する。

同決定はfeatureまたはexperimental acknowledgementによるopt-inを要求し、その方式が未接続の間も使用可能shapeの明示とsilent downgradeの禁止を求める。

本章の「明示記述」とその方式との対応は照合を要するため、一律のfeature flagが実装済みであるとは扱わない（SRR台帳F150）。

LSPは `Internal` と `Unsupported` を補完候補に表示しない。既知の未対応名に対する理由付き診断とhoverは、候補の提示とは区別する。

`no_audit` の告知・撤去には[未対応の安全契約](#6-未対応安全契約)の決定を適用する。

**aliasの入力と撤去。** 受理するaliasはcanonical entryに定義し、parser境界で一度だけ正準名へ変換する。

Typed/MIR/artifactにはaliasを書かず、LSP・診断のsuggestionでも正準名を主表示とする。

廃止済みの名前を、過去の一覧にあるという理由で再びaliasにしてはならない。

aliasの撤去には、少なくとも一つのeditionまたは告知期間を設ける。

代替名、warning codeと開始条件・開始edition、撤去可能edition、利用件数のbaselineを記録し、公示する。

属性を `Deprecated` とする場合は、RACM-D008に従い元の対応水準を保ち、warningと代替の正準名を示し、最低一つのeditionの移行期間を設ける。

この移行規則は、[versioned catalog](#3-versioned-catalog)に新たな利用可能属性やaliasを追加するものではない。

**artifactの互換性。** readerは、自身が対応する既知schema versionだけを読む。

未知versionや意味identityを欠く旧versionを推測で受理せず、alias撤去後の旧artifactを新しい意味へ暗黙変換しない。

実験時の証明metadataを含むトレイト成果物やMIRは、現行のソースから再生成する。言語の型検査が選択したトレイト実装と辞書の対応は、引き続きトレイト成果物へ記録する。 [トレイトの仕様](../values/traits.md#b2-実装の競合を防ぐルールコヒーレンス)

**拒否する旧名。** 旧source名 `ffi_link_name`、`calling_convention`、旧named引数 `dsl_export.capabilities` は受理しない。

廃止済みの `conductor_contract_target` / `contract_target` もaliasとして受理せず、`language.conductor.retired` を返す。

後二者の廃止は、過去のRACM-D007より後の[conductor撤去決定D007](../control/decisions/RCTP-D001-D007.md#d007-profile-と撤去境界)による。

> 実装照合上の残件: 現行frontendは廃止conductor属性2名を `language.attribute.unknown` で拒否し、旧conductor宣言には `language.conductor.retired` を返す。拒否自体と上記の診断コード要求への適合は分けて扱い、SRR台帳F149へ引き継ぐ。旧属性や専用実行経路は復活させない。

<a name="6-未対応安全契約"></a>

### 未対応の安全契約

この節では、未対応属性の拒否理由と、再検討やregistryからの撤去に必要な条件を確認する。

`reentrant` と `no_audit` は、名前を登録したうえで利用を拒否する `Unsupported` 属性である。

処理系は `language.attribute.unsupported` を返し、成功artifactを生成しない。

名前が既知であることを、利用可能であることと取り違えてはならない。

| 属性 | 拒否する理由 |
| --- | --- |
| `reentrant` | 継続の所有権、同時・入れ子の再開、handler状態の排他に必要なruntime不変条件が未確定である |
| `no_audit` | 全面監査抑止はcapability、unsafe、FFI等の必須eventも隠すため、属性そのものを撤回した |

`reentrant` の再開には、前提RFCの `RDAA-REENTRANT-R1` を満たす必要がある。

継続の状態遷移・所有権を承認し、AOT/JIT/interpreterが同じversion付きcarrierを使い、競合・取消し・入れ子・forwarding・panicの検証とM4の公開E2Eを揃える。

runtimeに並行処理APIがあるだけでは、この条件を満たさない。

引数を真偽値にするか、モードを指定する形にするかは未決定である（[RDAA-D006](decisions/RDAA-D006-reentrant-reopen.md)）。

`no_audit` には現在、利用可能な代替属性はない。

限定的な監査抑止は、実際の要求を確認し、全面抑止と異なる名前・event allowlistを新しい決定で承認した場合にだけ再検討する。

必須eventを抑止可能にするものではない。

少なくとも一つの告知期間は既知の未対応名として撤回理由を診断し、その後のregistryからの撤去も別の決定を要する。

告知期間が過ぎただけで未知名へ切り替えない（[RDAA-D005](decisions/RDAA-D005-no-audit-disposition.md)）。

現行frontendは両属性をfatal errorとし、理由のnoteとしてそれぞれ `language.attribute.reentrant.deferred`、`language.attribute.no_audit.withdrawn` を付ける。

LSPは補完候補から両者を除外するが、既に書かれた名前へのhoverでは `Unsupported` の状態を説明する。

<a name="47-正しさ契約と証明専用関数"></a>

### 撤去した証明属性と証明専用関数

旧 `@requires`、`@ensures`、`@ghost`、`@lemma`、`@law`、`@decreases`、`@invariant` は `language.attribute.unknown` で拒否する。ループの証明節も撤去した。通常の型・効果・所有権の検査と実行時の値の検査は、各機能の仕様に従う。 撤去計画

#### 4.7.1 source契約と証明専用定義

旧属性を使った入力は歴史資料に保管している。 ソースの対照

#### 4.7.2 可変状態とframe条件

値の可変性と書込みの規則は効果・安全性の仕様に従う。 [可変性](../control/bindings-and-ownership.md#a2-可変性writeとデータの不変性)

#### 4.7.3 効果とhandler

効果とハンドラには本章の通常の構造契約と効果検査を適用する。 [handlerと残余効果](../control/effects.md#43-handlerと残余効果)

#### 4.7.4 asyncのsuspensionとcleanup

タスクの終了、取消しと回収の扱いは並行処理の仕様に従う。 [並行処理](../../libraries/std/concurrency/reference.md)

#### 4.7.5 再帰の停止性と機能契約

再帰する関数は通常の関数宣言と型検査の規則に従う。 [関数の構文](../README.ja.md#ソースと名前)

#### 4.7.6 scalar VCの形式モデルと接続

形式モデルと実装時の検証記録は過去の計画にまとめている。 実験時の計画

#### 4.7.7 型の不変条件と検証時の型表現

型の検査は定義元の公開構築・更新APIから行う。旧 `invariant_enforcements` または `loop_contracts` を含むMIRは、LLVMバックエンドとMIR実行器が読込み時に拒否する。 [検査済みの値の公開仕様](../values/values-and-types.md#a41-検査済みの値を公開する)

#### 4.7.8 trait契約とimplの証明

トレイトのメソッドと実装は通常の型検査と名前解決の対象である。 [トレイトと型推論](../README.ja.md#値式型)

#### 4.7.9 moduleとpackageの証明再利用

通常のパッケージ依存と公開項目はパッケージ管理の仕様に従う。 [パッケージ管理](../../tools/reml/reference/package-manager-cli.md)

[この分野の適合例と期待値](cases/README.md)から受理・拒否の条件や試験の実行方法を確認できます。
