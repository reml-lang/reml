# 言語機能と処理系の接続

ターゲットの解決から型検査、型付き AST と MIR の出力、ネイティブ実行へ、処理系が情報を引き継ぐ順に説明します。ソース上の規則は[言語仕様書](../../../spec/README.md)、実行入力の版と互換性の検査は[実行モード](execution-modes.md#1-共有境界)を参照してください。

## ターゲット解決と型検査

<a name="c8-runconfigtarget-と型検査の整合"></a>

### `RunConfigTarget` と型検査の整合

担当ごとの責務、説明モデル、診断への接続の順に読む。モデル名の位置付けは[用語集](../../../docs/reference/project/glossary.md)、profile照合とbridgeの責務境界は[std.system §30.1](../../../runtime/reference/diagnostics-audit-capabilities.md#301-bridge-と-target-の責務境界)を参照する。

`RunConfigTarget` は、OS・CPU・ABI・profile・feature・Capabilityなど、target解決の結果をまとめる説明上のモデルである。

主な構築・検証の責務はSystem/Adapter/CLI側にあり、型検査は必要な情報を参照する。

`target.profile.missing` / `target.abi.mismatch` などのTargetドメイン診断を、型の単一化失敗へまとめて置き換えない。

| 担当 | 情報の役割 |
| --- | --- |
| target解決側 | 要求されたtargetと検出したhostを区別し、profile・feature・ABI等を解決する。 |
| 型検査側 | 解決された情報を参照する。Rustの `native_target` は、native escape hatchのtarget条件を照合する文脈である。 |
| 診断・監査側 | `RunConfig.extensions["target"]` や `Diagnostic.extensions["cfg"]` を使って、要求・検出・判定の情報を表示する。 |

次は、従来から本章で用いる最小情報の**説明モデル**である。

`Set` / `Map` / `SemVer`などの定義を前提とした断片であり、この型名で利用者が構築できる公開recordや、Rust struct・JSON wire・native ABIそのものを定義する例ではない。

[用語集のRunConfigTarget](../../../docs/reference/project/glossary.md)も参照する。

```reml
type RunConfigTarget = {
  os: string,
  family: string,
  arch: string,
  abi: Option<string>,
  vendor: Option<string>,
  env: Option<string>,
  profile_id: Option<string>,
  triple: Option<string>,
  features: Set<string>,
  feature_requirements: Set<string>,
  capabilities: Set<string>,
  stdlib_version: Option<SemVer>,
  runtime_revision: Option<string>,
  diagnostics: bool,
  extra: Map<string, string>
}
```

`feature_requirements` は `@cfg(feature: "...")` 等から要求されるfeatureを表し、有効な `features` との差を検査するための情報である。

上の集合や `SemVer` という説明と、Rust adapterの `Vec<String>` / `Option<String>` 等による内部保持を区別する。

現在のtarget拡張も、単にこのrecordを平らにJSON化した形ではなく、`requested` と `detected` を持つ。

**診断との接続。** `diagnostics = true` の場合は、`Diagnostic.extensions["cfg"]` にtarget判定の詳細を添付する。

現行frontendはfalseの対照でも `cfg` を添付しており、このflagを診断拡張全体の有無のスイッチとはみなさない。

選定したoverrideでは、要求したLinux/x86_64と検出したmacOS/aarch64を別々に保持した。

これはcross-targetのnative実行や全ABIの適合を確認した結果ではない。

ターゲット条件の適用範囲は課題 F36で追跡する。

profile情報をruntime bridgeへ渡す責務は[std.system §30.1](../../../runtime/reference/diagnostics-audit-capabilities.md#301-bridge-と-target-の責務境界)、対象の選び方は[クロスコンパイルの手順](../../../docs/guides/runtime/cross-compilation.md)を参照する。

型検査がtarget情報を参照することから、profile・ABIに関するすべてのエラーを型検査だけで検出できるとは結論しない。

<a name="c9-typecheckconfig-と-typeck-debug-ログ"></a>

### `TypecheckConfig` と `typeck-debug` ログ

設定の既定値、モード名、保存先、監査情報の順に読む。型推論の実装は[コンパイラ本 V06](../../../docs/books/compiler/volumes/V06-type-representation-constraint-inference.md)、モードの位置付けは[コンパイラ内部での効果管理](../../../spec/control/effects.md#f1-コンパイラ内部での効果管理)、利用者向け診断の方針は[エラー発生時の的確なレポート方針](../../../spec/values/type-inference.md#c7-エラー発生時の的確なレポート方針)で確認する。

`TypecheckConfig` はRustフロントエンドの型検査設定である。

設定値、CLIによる上書き、監査用JSONの表記を分けて確認する。

現行structの項目と、`TypecheckConfig::default()` の値は次のとおりである。

CLIはtargetや環境・設定ファイルを反映するため、structの既定値をそのまま使うとは限らない。

| 項目 | 役割とRustでの既定値 |
| --- | --- |
| `effect_context` | Stage/Capabilityの判定文脈。runtimeはStable以上、CapabilityはBeta以上を初期条件とする。CLIはstage指定等から解決する。 |
| `type_row_mode` | 型行の扱い。既定は `Integrated`。表記の違いは下表を参照する。 |
| `recover` | 期待トークン・文脈ヒントの出力と候補数。既定は両方true、候補上限3である。 |
| `experimental_effects` | 実験的な効果構文の許可。既定はfalseである。 |
| `runtime_capabilities` | 実行時Capabilityの入力。既定は空である。 |
| `native_target` | nativeのtarget条件を検査する文脈。structの既定はNone、CLIはtarget推論から構築する。 |
| `trace_enabled` | 詳細トレースの有効化。既定はfalseである。 |
| `production_lints` | release/production向けlint。既定はfalse、CLIのbuild profileで切り替える。 |

**モード名の表記。** `--type-row-mode` の入力、debug JSON、RunConfigの監査ラベルは、同じenumに対して異なる文字列を使う。

| CLIで使う値 | debug JSONの `type_row_mode` | RunConfigの監査ラベル |
| --- | --- | --- |
| `integrated` | `Integrated` | `ty-integrated` |
| `metadata-only` | `MetadataOnly` | `ty-metadata-only` |
| `dual-write` | `DualWrite` | `ty-dual-write` |

現行CLIは `ty-integrated` も受理するが、`ty-metadata-only` / `ty-dual-write` は引数値として受理しない。

監査ラベルをそのまま引数へ渡せるという規則ではない。

統合・旧成果物の読取り互換・移行検証の位置付けは[コンパイラ内部での効果管理](../../../spec/control/effects.md#f1-コンパイラ内部での効果管理)に従う。

**設定とファイル出力。** `--recover-expected-tokens` / `--recover-context` / `--recover-max-suggestions` は `recover` を構成する。

`--trace` と `--no-trace` はトレースを制御する。

一方、`--emit-typeck-debug <PATH>` はdebug JSONの保存先の指定であり、トレースを有効にする引数ではない。

トレースがfalseでもdebug JSONを出力できる。

- 単体の出力は、`--emit-typeck-debug` で指定したPATHへ保存する。
- run/caseラベルとrootを指定するdual-writeでは、`<root>/<run>/<case>/typeck/typeck-debug.rust.json` へも保存する。モードの選択とラベルによる保存先の準備は別である。
- これらは検証・監査のための実装成果物である。保存時に対象のモードとrun/caseを記録し、同じ条件の検証結果を比較する。

**必須の監査情報。** debug JSONには、従来の最低限のキーを保持する。

| キー | 確認する内容 |
| --- | --- |
| `schema_version` | 読み取る形式の版。 |
| `effect_context` / `stage_trace` | Stage/Capabilityの文脈と、その決定過程。 |
| `type_row_mode` / `recover` / `runtime_capabilities` / `trace_enabled` | 型検査時の設定の観測値。 |
| `used_impls` / `metrics` | 実装側で集めたimpl・処理量の監査情報。 |
| `violations` | 型検査が収集した違反。利用者向けに整形された診断JSONとの対応も確認する。 |

現行出力には `active_patterns`、`match_lowerings`、`mir` などの追加情報もある。

これは `TypecheckConfig` 全体をそのままserializeしたものではない。

また、`used_impls` は現行collectorが `ImplBound` 制約から集める情報であり、これだけを全トレイト解決の有無や完了の証拠にしない。

型エラー時にも、`violations` や監査用MIRを含むdebug JSONが保存される場合がある。

ファイルの存在は型検査の成功や、`--emit-mir` による実行用artifactの公開を保証しない。

設定を比較するときは、終了状態、診断、`stage_trace`、`violations`、実行用MIRの公開結果を合わせて確認する。

診断・監査への接続は[std.system §34](../../../runtime/reference/diagnostics-audit-capabilities.md#34-stdsystemdiagnostics-cli-診断と監査)と監査成果物ガイドを参照する。



## 型付き出力の値と型

<a name="a22-コンパイラ内部typedmirでの型文字列表記"></a>

### コンパイラ内部（Typed/MIR）での型文字列表記

この項では、出力に現れる型tokenと表示ラベルを読みます。公開ソースでの型の書き方は[合成型（データ構造の表現）](../../../spec/values/values-and-types.md#a2-合成型データ構造の表現)、数値型のidentityは[数値型identityとlayout型](../../../spec/values/values-and-types.md#a11-数値型identityとlayout型)と照合してください。

内部表現は、型の種類、要素、field、引数・戻り値、参照の可変性などの意味情報を保持します。

ただし、**ソースの綴り、Typedの表示ラベル、MIR wireの型tokenは同じ文字列とは限りません**。各出力形式の契約に従って読み、表示文字列だけからソースの型宣言や公開ABIを再構成しないでください。

Typedの型構造には、関数の引数列と結果、型constructorと型引数、recordのfield、sliceの要素型、参照先と可変性などがあります。

JSONの型情報も、出力によって`ty`、`return_type`、引数の型などのfieldへ保持します。すべての出力が一つの`ty` fieldや、同じ表示形式を使うという意味ではありません。

以下は `frontend-mir/0.8` の `functions[].return_type` の例です。対応する引数型にも同じ表記を使います。

| ソースの型 | 確認したMIRの型token・ラベル |
| --- | --- |
| `(int, bool)` | `Tuple<i64, bool>` |
| `{ x: int, y: bool }` | `{x: i64, y: bool}` |
| `[int]` | `[i64]` |
| `[int; 3]` | `[i64; 3]` |
| `&int` / `&write int` | `&i64` / `&mut i64` |
| `(int, bool) -> string` | `(i64, bool) -> string` |
| `int -> bool -> string` | `(i64) -> (bool) -> string` |

内部の`Tuple<...>`を、公開タプルが固定arityのnominal型である根拠にはしません。

`i64`などは[数値型identityとlayout型](../../../spec/values/values-and-types.md#a11-数値型identityとlayout型)の数値型に対応するMIRトークンです。

固定長配列の長さは型検査からMIR出力まで保持されます。`&write [int]` に `int[N]` を渡すときも、引数側の借用には `N` を記録します。LLVM の呼び出しではこの長さと借用先のアドレスを渡します。 [固定長配列の配置](execution-modes.md#41-cli-で選ぶ代替ネイティブ-aot)

この表は出力を読むための観測例です。すべての型やwire版の完全な文法ではなく、backendのcarrier・メモリ配置・借用安全性の証明でもありません。

artifactの版とconsumerの検査は[実行モード](execution-modes.md)、型名とcarrierの区別は[数値型identityとlayout型](../../../spec/values/values-and-types.md#a11-数値型identityとlayout型)、fieldの評価・格納は[レコードの初期化ルール](../../../spec/values/values-and-types.md#c5-レコードの初期化ルール)を参照してください。

<a name="e11-mirjson-のリテラル表現frontend-出力"></a>

### MIR/JSON のリテラル表現（Frontend 出力）

整数リテラル `1` を含む `functions[].exprs[].kind` の例を示します。式の `id`、`ty`、`span` などは省略しています。実行時のメモリ表現は[ネイティブの ABI](#e12-リテラル実行時-abibackendruntime)を参照してください。

```json
{
  "kind": "literal",
  "value": {
    "kind": "int",
    "value": 1,
    "raw": "1",
    "base": "base10"
  }
}
```

`value`の内部は、整数なら`kind: "int"`と値・元の綴り`raw`・基数`base`を持ちます。

`base`は`base10` / `base2` / `base8` / `base16`です。

文字列（`string`）は`kind: "string"`と文字列値、`string_kind: "normal"` / `"raw"` / `"multiline"`を持ちます。

これらは内部のタグ名であり、ソース型名を`String`へ戻す規則ではありません。

レコード構築は式の `kind: "record"` と `fields` を持ち、型名を前置した場合は `type_name` も含みます。各fieldは `name` と型付き初期化式の ID `value` を保持し、配列の順はソースの記述順です。既存の `kind: "literal"` にレコードを埋め込む形式も LLVM と MIR インタープリタが読み取ります。

識別子には名前とソース位置`Span`があり、MIR JSONに名前が残ることと、nativeのrecord payloadにfield名を格納することは別です。

版と受理するwireの契約は[実行モード](execution-modes.md)を参照してください。

## 効果行の内部表現と互換性

**型行モードの役割。** `type_row_mode` の既定は統合モードです。次の `ty-` 付き名称は本章で使うモード名・監査ラベルです。

CLI の入力値と debug JSON の表記は [`TypecheckConfig` と `typeck-debug` ログ](#c9-typecheckconfig-と-typeck-debug-ログ)を参照してください。個々の API の効果は [`std.platform` 直アクセス API の既定効果](../../../libraries/std/language-api-context.md#b4-stdplatform-直アクセス-api-の既定効果)に記載しています。

| モード | 使用目的と正本の扱い |
| --- | --- |
| `ty-integrated`（既定） | 型へ統合した効果行を扱う通常のモード |
| `ty-metadata-only` | 旧成果物の読取り互換に使う。新しい型検査結果の正本にはしない |
| `ty-dual-write` | 移行検証に限って使う。新しい型検査結果の正本にはしない |

### 公開照会に出力する効果

`reml_frontend semantic-query --function NAME` の `effects` は、呼び出し元へ公開する効果行です。`effect_details` は、宣言した上限を `declared_upper_bound`、本体の推論を `inferred_effects`、DSLの許可集合を `dsl_allowed_effects` に記録します。注釈を省略した関数は `declared_upper_bound` を省き、明示的な `!{}` は空の配列になります。呼び出し先の効果が確定できなかった場合、`inference_complete` は `false` になります。権限属性を使う入力は `--capability ID` または `--capability ID@STAGE` で照会時の付与を指定できます。MIRの投影には要求と付与を記録します。

### 型付き AST・MIR・依存成果物の効果行

> **実装との照合（2026-12-06）。** Rustの `Type::Arrow` が呼び出し時の効果行 `call_effects` を保持します。確定した空の行は純粋な呼び出しを表します。動的な関数値などの効果を確定できない場合は、行を省略します。型変数の置換、量化を開く処理、型別名の展開で行を引き継ぎます。
>
> 型付きASTは `callable_type`、公開照会は `signature.call_effects` に関数型から得た情報を出力します。公開照会は、その項目がない既存形式を読み取り、両方の行を持つ成果物では `effects` との一致を検査します。
>
> 公開MIRの `call_effects` は、判明した効果の集合と確定状態 `complete` を保持します。既定の統合出力ではこの項目を使い、`--type-row-mode dual-write` は照合用に旧項目 `effects` も出力します。MIRの読取りでは、両方がある場合に集合として照合し、旧形式だけの場合は宣言した上限または確定状態付きの推論結果から復元します。古い効果一覧しかない場合、その一覧は既知部分として扱います。不一致の場合は診断を返し、MIRの再生成を案内します。
>
> 依存パッケージの公開関数と関数値も `call_effects` を基準にし、移行中は旧項目を併記します。読取り時には旧項目と照合し、宣言した上限や確定状態から復元できる旧成果物を受理します。依存先の情報が足りず、呼び出し側が効果の上限や純粋性の確認を必要とする場合は、依存パッケージの再ビルドと解決ロックの更新を案内します。
>
> モード別成果物の移行をF100、注釈・関数値とcalleeの効果伝播をF79、一般化をF77で追跡します。

## ネイティブの値表現とレイアウト

<a name="e12-リテラル実行時-abibackendruntime"></a>

### リテラル実行時 ABI（Backend/Runtime）

MIR JSONに保持する名前やタグは[MIR/JSON のリテラル表現（Frontend 出力）](#e11-mirjson-のリテラル表現frontend-出力)、field式の評価順と値の格納順の区別は[レコードの初期化ルール](../../../spec/values/values-and-types.md#c5-レコードの初期化ルール)で確認してください。以下では、nativeの値ポインタとpayloadの境界を扱います。

この項はnative runtimeのボックス化された値とrecord payloadのABIを説明します。

LLVM内で整数などを直接値として扱う経路と、ヒープ上の値ポインタへ包む境界を区別します。

すべてのリテラルが、すべてのengineで同じヒープ表現を取るという意味ではありません。

宣言元は[reml_runtime.h](../../../runtime/native/include/reml_runtime.h)です。

| 型 | タグ | 備考 |
| --- | --- | --- |
| Int | `REML_TAG_INT` | 値ポインタとの境界では`reml_box_i64` / `reml_unbox_i64`を使う |
| Float | `REML_TAG_FLOAT` | `reml_box_float` / `reml_unbox_float` |
| Record | `REML_TAG_RECORD` | `reml_record_t` |
| Char | `REML_TAG_CHAR` | `reml_char_t`。サロゲートを除くUnicodeスカラ値 |

```c
typedef uint32_t reml_char_t; // U+0000..U+D7FF / U+E000..U+10FFFF
typedef struct {
    int64_t field_count;
    void** values;
} reml_record_t;
// これはrecordのpayload。object header、Tuple/Arrayの定義は上記headerを参照。
```

**レコードの正規化順について**

レコードの`values`配列は、field名の**Unicodeスカラ値の昇順**で格納します。

`{ b: 1, a: 2 }`では、field式は`b`、`a`の順に評価し、得た値を`a`、`b`の順で格納します。

ソース順・型定義順と格納順を区別する規則は[レコードの初期化ルール](../../../spec/values/values-and-types.md#c5-レコードの初期化ルール)も参照してください。

このnative record payloadの`values`にはfield名を格納せず、コンパイル時に確定したfieldのindexでアクセスします。

`reml_record_from` は受け取った各フィールドの参照を保持します。`reml_record_get` は正規化順で指定したフィールドを借用し、対象タグとindexの範囲を検査します。

MIR interpreterが内部で名前付きの値を保持することと混同しないでください。

同じ名前のfieldを重複して指定すると`type.record.literal.duplicate_field`で拒否します。

> **検証範囲（2026-10-30）。** 補助MIRではASCII名と非ASCII名のfield式が記述順に評価されることを確認しました。native側は、headerのpayload定義と、backendがfield式を評価した後に正準順へ並べ替える経路を読み合わせた範囲です。native objectの実行・全targetのABI適合を検証した結果ではありません。

macOS arm64 では、LLVM・QBE・Cranelift で、初期化式の評価順、非 ASCII 名の射影、レコードを含む値の所有権を実行して照合しました。検証記録

<a name="a12-検証用固定幅整数意味論"></a>

## 検証用固定幅整数意味論

固定幅整数の共通モデル `reml.fixed-integer-semantics/1` は、演算の入力型に整数の幅と符号を含める。演算・変換を次のように分類する。実プログラムの演算子と失敗を返すAPIの規則は[数値演算とキャスト（型変換）の挙動](../../../spec/values/values-and-types.md#a6-数値演算とキャスト型変換の挙動)を参照する。

| 結果 | 条件 |
| --- | --- |
| `Value` | 演算または変換の結果が対象型の値域内に収まる |
| `Overflow` | 加減乗算の結果が範囲外、または符号付きの最小値を `-1` で除算する |
| `DivisionByZero` | `/` または `%` の右辺が0 |
| `InvalidCast` | 整数castで、元の値を変換先の値域に保持できない |

符号付き除算は0方向へ丸め、剰余の符号は被除数に従う。たとえば `i8` の `127 + 1` は `Overflow` になる。境界値の例はMIR実行器の照合にも使う。 [境界値のfixture](../../../tests/examples/schema/fixed-integer-semantics-v1.json)

**対象ターゲットとレイアウト。** `MemoryLayout<T>` のsize・alignment・strideは、選択されたtarget triple、CPU、feature、ABI、およびDataLayoutに従う。別のターゲットで観測した値は流用しない。MIR実行時に対象型の情報を取得できない場合は、診断を出す。 総称関数の型引数は、AOTでは呼び出し元が渡すレイアウトの表から読み、MIR実行では `execution.mir.layout_type_unsupported` で拒否する。 `MemorySize`、`MemoryOffset`、`MemoryAddress`、`size_t`、`ptrdiff_t` は同じ幅の整数へloweringされる場合でも、型の同一性と符号の有無を個別に保持する。 [型名と問い合わせ](../../../spec/values/values-and-types.md#a11-数値型identityとlayout型) [外部宣言のABIと借用](../../../spec/boundaries/native-interop.md#45-ffi)

実行時の資源上限と停止の扱いは[型付き MIR インタープリタの評価と資源制限](execution-modes.md#評価と資源制限)を参照する。

<a name="b85-実行可能-mir-graph-の-current-scope"></a>

<a name="実行可能-mir-graph-の-current-scope"></a>

## 実行グラフの対応範囲

graphの機械可読形状は[execution-graph.schema.json](../schemas/execution-graph.schema.json)、engineと実行診断の共通境界は[実行モード](execution-modes.md)を参照してください。

実行graphのMIR契約は `reml.execution-graph/1` です。

node identity、呼出先、型付きinput/output、data/order edge、有限capacity、resource hint、cleanup/cancel policyを保持します。

静的なAPI合成の抽出と、動的builderが検証して生成するgraphを同じ検証境界へ接続します。

型検査の成功だけを、任意のAPI・構築形が実行可能なwireへ変換済みである証拠にはしません。

現行の公開実行器はMIR interpreterの `deterministic_sequential` です。

DAGを依存順に実行し、その順序を宣言順に基づいて決定的に安定させます。

同順位nodeの具体的な処理順に正しさを依存させず、必要な順序はorder edgeで明示します（[設計契約 §6](../../../spec/control/decisions/execution-graph.md#6-実行寿命失敗)）。

interpreterのresource budget、cancellation token、bounded channel stateを共有し、成功時は最終値とnode順序を返します。

成功・失敗のどちらでも開始済みnodeを逆トポロジカル順にcleanupします。

cycle、port型不一致、未知target、0または上限超過capacityは構築/実行前の検証へ、budget超過やcancelは実行境界の構造化診断へ接続します。

MIRの式loweringやruntimeの対応差はF38、F26、F35で追跡します。

LLVM AOT/JIT、Wasm/WASI、native による graph 実行は current scope 外です。

未対応 engine は効果発生前に `execution.engine.unsupported` で fail-close します。

公開 CLI は型付き MIR を受け取った時点で、グラフ成果物とグラフ操作のIDを検査します。未対応エンジンでは、その検査で `execution.engine.unsupported` を報告します。 公開エンジンごとの検証

## 検証の履歴

<a name="5-実行artifact対応"></a>

### 実行artifact対応

数値・レイアウト・メモリの証明を実行用成果物に結び付ける実験を行った。撤去した機能と成果物は撤去記録に記載している。 正しさ証明機能の撤去
