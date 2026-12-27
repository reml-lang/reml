# `std.text`

`std.text`は、文字列の保持・構築、検索・置換、テキストI/Oの基礎面を定める主系列である。本章を、基礎テキストと`std.text.unicode`、後半の`regex` / `template` / `pretty` / `doc`を読むための正本とする。

文字列型と操作を確認する場合は§5・§6、文字列への収集は§4、I/O・診断との接続は§7を参照する。Unicodeと高度な領域への読み順は§1に示す。

## 0. 仕様メタデータ

| 項目 | 内容 |
| --- | --- |
| ステータス | 正式仕様 |
| 効果タグ | `@pure`, `effect {mem}`, `effect {unicode}`, `effect {io}` |
| 正準名 | `std.text` |
| 契約参照モジュール | `std.errors.diagnostic`, `std.system.diagnostics`, `std.system.audit`, `std.io`, `std.parse.cst`, `std.text.unicode` |
| 相互参照 | [標準ライブラリ overview](../stdlib-overview.md), [`std.io`](../io/reference.md), [`std.parse`](../parse/reference.md), [`std.system`](../system/reference.md) |

効果タグは本章で扱う操作の分類であり、すべてのAPIが4種類の効果を持つという指定ではない。個々の署名・条件で必要な効果を確認する。正式仕様という文書の位置付けも、各engine・targetの実装対応や検証済みの範囲とは分けて読む。

契約参照モジュールは、型・変換・診断・監査などの契約を読み合わせる先である。実装のimport / link依存とは区別する（[標準ライブラリの概要 §0](../stdlib-overview.md#0-仕様メタデータ)）。

## 1. 位置付け

本章は`std.text`主系列の基礎面を定義する正本章である。文字列の値を扱う操作と、その結果をI/O・診断・監査・parserへ渡す処理は、責務を分けて読む。

本章では文字列型 `string`、借用型 `&string`、構築器 `TextBuilder` を扱う。組み込み型名の互換規則は[A.1](../../../spec/values/values-and-types.md#a1-プリミティブ基本型)に従う。

正規化やセグメンテーションの中核は`std.text.unicode`が担う。本章§8は、その正本を章内へ統合した基盤節である。`regex` / `template` / `pretty` / `doc`も、旧advanced系列ではなく本章後半の`std.text.*`節として読む。

| 確認したいこと | 読む範囲 |
| --- | --- |
| 文字の反復子から文字列を収集する | [§4](#4-iterchar-からの収集)。入力の`char`、結果、失敗情報を確認する |
| 文字列の型を選び、検索・置換・構築を行う | [§5](#5-文字列型の層構造)・[§6](#6-検索置換ビルダー)。借用・消費・解放は[§6.1](#61-所有権とaggregate-cleanup)も読む |
| 補間や書式指定を使い、I/O・診断へ接続する | [§6.2](#62-文字列補間と-format)・[§7](#7-io--diagnostics-との接続) |
| Unicodeの型、位置のcache、統計を確認する | [Unicode節§4](#4-unicode-型と基本契約)・[§4.2](#42-graphemeseq-の-index-cache--stats-契約) |
| 正規化・ケース変換・幅、データ版、安全性、外部符号化を確認する | Unicode節の[§5](#5-正規化ケース変換幅調整)・[§5.2](#52-component別unicode-data)・[§7](#7-セキュリティと運用)・[§8](#8-エンコーディング境界-api) |
| regexの現行APIと計画する連携を確認する | [§10](#10-stdtextregex)。currentとplannedを読み分ける |
| templateと公式packageの契約を確認する | [§11](#11-stdtexttemplate)。移行関係は[§11.8](#118-officialtext-product境界)、package-nativeの型・制限は[§11.9](#119-reml-official-text-v01-contract)を読む |
| 幅に応じた整形とCSTのテキスト化を行う | [§12](#12-stdtextpretty)。`Doc`の構成、レイアウト、CST変換、例の順に読む |
| コメントから文書を抽出・描画し、doctestの方針を確認する | [§13](#13-stdtextdoc)。抽出・描画と、コードの実行・診断・監査の担当を区別する |

切り出しの位置単位は関数名に含まれる。[§5.2](#52-stdtextstring-の-scalar-index-契約)の `slice_by_scalar` はスカラ値、`slice_by_byte` はバイト、`slice_by_grapheme` は拡張書記素クラスタの位置を使う。[§5.3のdecoder](#53-ordinary-text-の反復分割変換契約)は、通常の入力を借用し、`feed` はデコーダを可変借用し、`finish` は消費する。

§4〜§8を基礎面とし、§9以降を高度なtext領域として読む。基本型の綴りと借用は上記の1.2、文字の単位・ソース上の規則は[文字モデル](../../../spec/values/text-and-unicode.md)を読み合わせる。

| 連携先 | 責務の境界 |
| --- | --- |
| diagnostics / audit | 基本モデルは`std.errors.diagnostic`、report / transportは`std.system.diagnostics`、監査の命名は`std.system.audit`が定める |
| parser metadata / CST | それ自体の意味論は`std.parse.*`、そのテキスト化・整形は`std.text.*`が担う |

互換名や移行由来の説明は、現在の公開契約と分けた補足注記として読む。同§1.1にあるsubset・実装追従の記録も、文書の対象範囲、個別の公開宣言、実行経路ごとの対応を読み分けて確認する。

### 1.1 current implementation-follow-up subset

**実装追従の履歴（2026-04-03〜04-04）:** 当時は`Base Text + Unicode`をmainlineの最小subsetとし、後半の4領域をextension clusterとして分けた。以下はその時点の作業範囲と観測先であり、現在の公開API全体を限定する一覧ではない。

| 当時の範囲 | 最小subsetとして扱った面 |
| --- | --- |
| Base Text | `TextBuilder`、`find` / `replace`、`byte_len` / `display_width` / `slice`、`decode_stream` / `encode_stream` |
| Unicode | `log_grapheme_stats`、`normalize`、`prepare_identifier`、grapheme / width / casefoldの最小façade |

当時のowner案内では、`byte_len` / `display_width` / `slice`をBase Text first gateのbyte-range最小面で、`log_grapheme_stats`をUnicode側で観測した。これは観測範囲と配置の記録であり、すべての長さ・位置・幅の単位をbyteへ統一する規則ではない。現在の単位と入力条件は§5の個別契約で確認する。

当時の本文は、次の代表例をfixed pipelineで実証したと記録し、2026-04-04時点で4領域全体をexecution-confirmedとしていた。代表例と保管ログは、当時の記録を読む入口として残す。

| 当時の代表範囲 | 代表例 | 当時の出力名 |
| --- | --- | --- |
| Base Text | [canonical.reml](../../../tests/examples/practical/std_text/base_text/canonical.reml) | [文字列の記録](../decisions/smoke-history.md#stdtext) |
| pretty（2026-04-03） | [layout_width_basic.reml](../../../tests/examples/practical/std_text/pretty/layout_width_basic.reml) | [整形の記録](../decisions/smoke-history.md#stdtext) |
| doc（2026-04-04） | [basic_generate_ok.reml](../../../tests/examples/practical/std_text_doc/basic_generate_ok.reml) | [文書生成の記録](../decisions/smoke-history.md#stdtext) |
| regex（2026-04-04） | [canonical.reml](../../../tests/examples/practical/std_text/regex/canonical.reml) | [正規表現の記録](../decisions/smoke-history.md#stdtext) |
| template（2026-04-04） | [canonical.reml](../../../tests/examples/practical/std_text/template/canonical.reml) | [テンプレートの記録](../decisions/smoke-history.md#stdtext) |

prettyは`text` / `softline` / `concat` / `nest` / `group` / `render`、docは`extract` / `render_markdown` / `render_html` / `run_doctest`、regexは`compile` / `is_match` / `run` / `to_diagnostic`、templateは`TemplateFilterRegistry.empty` / `compile` / `render_to_string` / `to_diagnostic`を当時のextension範囲としていた。

**保存証拠の範囲:** 現在の4 extension保管先にはstdout/stderrが各1件ずつ残る。prettyには幅10/5の整形結果、docには`add`の出力があるが、これだけで現在の代表例と実行時の入力・compiler・target・終了状態の同一性を確認したとはしない。regex/templateの空stdoutも、正常終了や失敗のどちらかを示す証拠にはしない。Base Textの保管ログも含め、当時の入力path・日時と現在の例/成果物への対応はF287で追跡する。

当時は、`cst_doc` / `cst_printer`、より広いdoctest runner、regexのtimeout/capability、templateのfilter registry/streaming sinkを別laneへ切り出す方針だった。この「今後」の案内も履歴として読む。後続のP50 text第7 test-only sliceはscalar/case処理・FilterRegistry owner等の接続と当時の実証を記録し、[P80最終handoff](../maintenance.md)は統合計画の完了を記録している。過去のmainline/extension区分や次のlaneを、現在のbacklogとしてそのまま再開しない。

`decode_stream` / `encode_stream`のReader / Writerと返値を含むtransport signatureは`std.io`を正本とする。本章はencoding option、Unicode変換の意味論、失敗metadataを担う。後続の公開型・個別契約と実装経路の適合は、それぞれ確認する。

## 2. 初期 API 範囲

本節は、基礎面で扱う型と操作の範囲を示す。名前だけで無修飾の呼び出し方を決めず、名前空間・完全な署名・所有権・効果・失敗条件は参照先で確認する。

| 目的 | 型・操作の案内 | 詳細 |
| --- | --- | --- |
| 値の層を選ぶ | `bytes`、`string`、`TextBuilder` | §5 |
| 段階的に構築する | `builder`、`push_str`、`push_bytes`、`finish` | §5内§2.1の正準署名と§6 |
| 検索・置換する | `find`、`replace` | §6 |
| I/O境界で符号化を変換する | `decode_stream`、`encode_stream` | §7と[`std.io`](../io/reference.md) |

本章後半には`std.text.unicode` / `regex` / `template` / `pretty` / `doc`の正本を置く。基盤Unicodeは§8、高度な領域は§9の見取り図から読む。

## 4. `Iter<char>` からの収集

`std.text` は、文字の反復子を文字列へ収集する契約を定める。入力の `char` は、[A.1の基本型](../../../spec/values/values-and-types.md#a1-プリミティブ基本型)で定めるUnicodeスカラ値である。バイト、スカラ値、書記素クラスタの違いは[テキストと Unicodeの文字モデル](../../../spec/values/text-and-unicode.md#1-文字モデルの基本概念-core-concepts)を参照する。

次は型と関数の宣言断片であり、単独で実行するプログラムではない。

```reml
type StringCollector

fn collect_string(iter: Iter<char>) -> Result<CollectOutcome<string>, StringError> // `effect {mem}`
```

`collect_string` は `Iter.collect_string` の終端メソッドと同じ契約を共有する。成功時は `Ok` の中の `CollectOutcome` を読み、文字列本体と監査情報を区別する。

| 読み取る情報 | 意味 |
| --- | --- |
| `CollectOutcome.value` | 訪問順に収集した `string` 本体 |
| `CollectOutcome.audit` | 文字列構築過程の監査情報 |

結果の共通の形は[std.collections §5.1](../collections/reference.md#51-公開収集結果エラー型)に従う。`StringCollector` は `std.text` 側の責務とし、文字列構築、エンコーディング、診断整形との整合を本章で扱う。

**公開入口と実装の照合（F268）:** 上の宣言と終端メソッドの契約共有は仕様上の規則である。正準path・公開型・engineへの接続は実行台帳F268で照合中であり、Rust補助実装の存在だけで公開操作の対応完了を意味しない。

### 4.1 契約

入力の `Iter<char>` の訪問順は、そのまま `string` の文字順へ反映される。収集はメモリ確保を伴うため `effect {mem}` を明示する。文字列化の処理で無効なコードポイントやエンコーディング違反を検出した場合は、`StringError` へ正規化する。

`StringError` は、操作が生成するnominal readonly recordである。利用者はfieldを読めるが、record literalから直接構築できない。次は公開されるfieldの宣言である。

```reml
pub readonly record StringError {
  offset: int,
  byte: uint,
  detail: string,
}
```

| field | 単位・値の範囲・意味 |
| --- | --- |
| `offset` | 入力先頭から数えた失敗バイト位置。0以上 |
| `byte` | 問題となったバイト値。0〜255 |
| `detail` | UTF-8の検証や文字列の数値変換で失敗した理由 |

`offset` の単位はバイトである。入力の `char` の個数や、書記素クラスタの位置として読まない。collectorや数値parseの上位エラーへ変換する場合も、これら3 fieldを構造化情報として保存し、表示文字列だけへ不可逆に潰してはならない。

**失敗情報の照合（F268・F288）:** `char` は有効なスカラ値を表す。入力の型の規則と、エンコーディング違反を検出した場合の失敗規則は分けて読む。Rustの `StringCollector` 補助実装はバイトを受け取り、失敗を `CollectError` へ変換する。`StringError` 自体には3 fieldを公開recordへ射影する補助関数があるが、この失敗経路では表示文字列へ変換している。バイト検証と公開操作の対応、構造化情報の保存、終端の不完全列を含む失敗の接続は実行台帳F268・F288へ引き継ぐ。公開入力をバイトへ、失敗型を `CollectError` へ変更したものではない。

### 4.2 他 collector との役割分担

収集する値と、その後の文字処理に応じて参照先を選ぶ。

| 処理 | 契約を定める箇所 |
| --- | --- |
| `collect_map` / `collect_set` / `collect_table` | `std.collections` の各collector |
| `collect_string` | 本節の `std.text` の文字列収集契約 |
| 文字列をバイトや書記素の単位へ変換・走査する高度な処理 | `std.text.unicode` と `std.text.*` の各節 |

高度な変換は、`Iter<char>` からの収集とは別の操作として、その単位と返値を各APIの契約で確認する。

## 5. 文字列型の層構造

文字列処理では、生のバイト列、内容が確定した文字列、構築中のバッファを区別する。`bytes` は不変のバイト列を所有し、`string` は不変の UTF-8 文字列を所有する。I/O で書き込む領域には `Buffer<u8>` を使う。`TextBuilder` は、複数回の追加操作を経て `string` を得るための構築器である。次は型と操作の宣言概要であり、実行例ではない。

```reml
pub type TextBuilder

fn builder() -> TextBuilder
fn decode_stream(reader: &write IO.Reader, options: TextDecodeOptions) -> Result<string, Diagnostic>
fn encode_stream(writer: &write IO.Writer, text: string, options: TextEncodeOptions) -> Result<int, Diagnostic>
```

| 型 | 役割 | 関連する操作名 | 効果の概観 |
| --- | --- | --- | --- |
| `bytes` | 生バイト列を所有する。UTF-8の妥当性は復号時に検査する。IOや圧縮との境界で使う。 | `bytes.from_list`, `bytes.slice_by_byte`, `utf8.encode`, `utf8.decode` | `@pure` / `effect {mem, io}` |
| `string` | 不変の UTF-8 文字列を所有する。借用は `&string` と書く。 | `len_bytes`, `from_str`, `to_bytes`, `into_bytes`, `from_bytes` | `@pure` / `effect {mem}` |
| `TextBuilder` | 段階的構築器。 | `with_capacity`, `reserve`, `push_str`, `push_bytes`, `finish` | `effect {mem}` |

表の操作名は各型に関連する操作の見取り図である。Remlの公開署名は直下の「基礎文字列・builder・Bytes変換の正準署名」、Rust補助APIの一覧は§5.1を参照する。たとえば、Rust側の`len_bytes`と、公開入口の`byte_len`を、名前だけで同じcallableとして扱わない。効果も型ごとに一律に付くものとは読まず、個別操作の宣言と照合する。

- 所有する文字列は `string`、その借用は `&string` と書く。 [基本型の名前](../../../spec/values/values-and-types.md#a1-プリミティブ基本型)
- `bytes` の厳密復号は `Result` を返す。置換を選ぶ場合は `std.text.utf8.decode_lossy` を使う。

`bytes.from_list(List<int>)` は生バイト列を構築する。各整数が `0..=255` に入らなければ `InvalidRange` を返す。`utf8.decode` は不正UTF-8に `InvalidUtf8` を返し、最初の不正列より前の有効バイト数を `offset` に保持する。

**公開名・効果の照合（F289）:** 冒頭の`builder()`という宣言概要と、直下の正準署名`builder.new()`の公開pathへの対応は照合が必要である。表の補助API名、個別の`effect {mem}` / `effect {write}`、catalogの効果情報も実行台帳F289で追補する。宣言概要から新しいaliasや一律の効果集合を導入しない。

### 2.1 基礎文字列・builder・Bytes変換の正準署名

以下の名前は`std.text`からの相対名である。宣言断片に続く表で、入力を借用する操作と、構築器を消費する操作を読み分ける。

```reml
fn append(left: string, right: string) -> string
fn utf8.encode(text: string) -> bytes
fn byte_len(text: string) -> int

fn builder.new() -> TextBuilder
fn builder.push_str(builder: &write TextBuilder, text: string) -> () // effect {write}
fn builder.finish(builder: TextBuilder) -> string

fn utf8.decode(bytes: bytes) -> Result<string, UnicodeError>
fn bytes.from_list(values: List<int>) -> Result<bytes, UnicodeError> // effect {mem}
```

#### メソッド形の呼び出し

`string` と借用型 `&string` の値には、次のメソッド形を書けます。それぞれ対応する操作と同じ意味です。同じ名前のトレイトメソッドや固有メソッドが `string` に実装されている場合は、そのメソッドを呼びます。

| 表記 | 同じ意味の操作 |
| --- | --- |
| `text.len()` | `std.text.byte_len(text)`（UTF-8のバイト数） |
| `text.is_empty()` | `std.text.is_empty(text)` |
| `text.starts_with(prefix)` | `std.text.starts_with(text, prefix)` |
| `value.to_string()` | `value` だけを埋め込んだ文字列補間 `"{value}"` |

`TextBuilder` の値にも、同じ形でメソッドを書けます。`out.push_str(text)` は `std.text.builder.push_str(out, text)`、`out.finish()` は `std.text.builder.finish(out)` です。`push_str` は可変の借用を受け取るので、`let out` で束縛した値を追加できます。自分の関数へ渡すときは、仮引数を `&write TextBuilder` にします。[実行例](../../../spec/values/cases/calls/text-builder-methods.reml)

```reml
use std.text as Text

fn row(out: &write TextBuilder, y: int) -> () {
  for x in 0..3 { out.push_str("{x},{y};") }
}

fn main() -> int {
  let out = Text.builder.new()
  row(out, 1)
  let image = out.finish()
  0
}
```

`to_string()` は `string`、`&string`、数値、`bool`、`char` の値で使えます。型が呼び出し位置で定まらないレシーバーは、この置き換えの対象外です。[実行例](../../../spec/values/cases/calls/string-methods.reml)

| 操作 | 入力・返値・所有権 |
| --- | --- |
| `append` | 2つの文字列を連結し、入力ownerと独立したowned `string`を返す |
| `utf8.encode` | 入力のスカラ値列を保ち、UTF-8のバイト列を、入力と独立した所有値 `bytes` として返す |
| `byte_len` | UTF-8のバイト数を返す。Unicodeスカラ値数ではない |
| `builder.new` | 新しい`TextBuilder`を得る。公開 MIR と LLVM AOT で実行できる |
| `builder.push_str` | builderを可変借用して追加する。返値は`Unit`であり、builderのownerは返さない |
| `builder.finish` | builderのownerを消費し、独立したowned `string`を返す。終了後のbuilder再利用はfail-closedとする |
| `utf8.decode` | 入力 `bytes` を借用し、成功時は独立した所有値 `string` を返す。不正UTF-8では `UnicodeError::InvalidUtf8` と最初の不正バイト位置を返す |
| `bytes.from_list` | 全要素を検証し、入力ownerと独立したowned `bytes`を構築する。非整数carrierや`0..=255`外の値を部分的に切り詰めてはならない |

従来の `std.text.as_bytes` と `bytes.from_slice` は `std.text.utf8.encode`、`bytes.decode_utf8` は `std.text.utf8.decode` に移行する。

公開 MIR、macOS arm64 LLVM AOT、LLVM JIT で、UTF-8 の符号化、厳密復号、置換付き復号の返値を照合している。初期 Wasm Core・Component にこれらの変換 API は提供しない。[公開実行の検証例](../../../tests/examples/runtime_smoke/std-text-utf8-canonical-smoke.reml)

P50 text 第1 test-only slice に、移行前の8 APIの署名・提供元と独立 C 試験を記録している。builder の再利用拒否、独立した所有値と借用、空の列、効果に関する各経路の提供範囲は F289 の検証対象である。

#### 文字分類

文字分類の7操作は、1つの `char` が対応する Unicode property を満たすかを `bool` で返す。

```reml
fn char.is_alphabetic(value: char) -> bool
fn char.is_alphanumeric(value: char) -> bool
fn char.is_digit(value: char) -> bool
fn char.is_numeric(value: char) -> bool
fn char.is_punctuation(value: char) -> bool
fn char.is_symbol(value: char) -> bool
fn char.is_whitespace(value: char) -> bool
```


文字分類はruntimeに固定したICU4X Unicode property dataを正本とする。依存データを更新する場合は、分類結果の互換性監査を行う。

| 操作 | 判定するproperty・General Category |
| --- | --- |
| `is_alphabetic` | `Alphabetic` |
| `is_alphanumeric` | `Alphabetic ∪ Nd` |
| `is_digit` | `Nd`（十進数字） |
| `is_numeric` | `N*`（数に属するcategory全体） |
| `is_punctuation` | `P*`（句読点に属するcategory全体） |
| `is_symbol` | `S*`（記号に属するcategory全体） |
| `is_whitespace` | `White_Space` |

`is_digit`と`is_numeric`は、上の異なる集合を調べる操作である。すべての数を十進数字として扱わない。`char`自体の有効範囲は[A.1](../../../spec/values/values-and-types.md#a1-プリミティブ基本型)を参照する。

**提供状態とデータ版の照合:** P50 text第2 test-only sliceは、当時の独立copy・Unicode分類・ICU4X 2.1.2とDarwin arm64の独立C AOTを記録している。ICU4Xの依存ライブラリ版とUnicodeデータ版は分けて確認する。componentごとのデータ由来と更新監査は実行台帳F110、公開経路・補助MIRの未対応やコピー/所有権の追補はF289へ引き継ぐ。

#### 識別子文字・文字位置・文書描画

この8 APIは、識別子に使える文字の判定、文字の長さ・位置・表示幅、文書の抽出と描画を扱う。以下は`std.text`からの相対名による宣言断片である。

```reml
fn char.is_xid_continue(value: char) -> bool
fn char.is_xid_start(value: char) -> bool
fn char.utf8_len(value: char) -> int
fn char_at(text: string, index: int) -> char !{panic}
fn display_width(text: string) -> int
fn doc.extract(source: string) -> Result<DocPage, DocError>
fn doc.render_html(page: DocPage) -> string
fn doc.render_markdown(page: DocPage) -> string
```

| 操作 | 単位・判定対象 | 契約 |
| --- | --- | --- |
| `char.is_xid_start` / `char.is_xid_continue` | Unicode property | runtimeに固定したICU4X 2.1.2の`XID_Start` / `XID_Continue` dataを用いる |
| `char.utf8_len` | UTF-8バイト数 | 1つのUnicodeスカラ値を符号化した長さ、1〜4を返す |
| `char_at` | Unicodeスカラ値の位置 | `index`はバイト位置ではない。負数・範囲外は安定実行失敗とし、NUL文字を番兵に使わない |
| `display_width` | 表示上の幅 | `unicode-width` 0.1.14の規則に従う。単独の結合文字は幅0、全角文字は幅2として数える |

物理ABIでは、成功時に所有権付きの `char` ボックスを返し、範囲外を `NULL` で表す。LLVM native AOT は成功値を取り出してボックスを解放し、`NULL` を受け取ったときは `panic` を伝播して到達済みの `defer` を実行する。この扱いは `std.text.string.char_at` にも適用する。`display_width` の値も、バイト数・スカラ値数・書記素クラスタ数とは区別する。各入口・engineとの照合は実行台帳F106・F107へ引き継ぐ。

**実行時の診断照合（2026-12-01）。** 両 `char_at` の負数と末尾位置を試したところ、公開 MIR は `execution.mir.index_out_of_bounds`、LLVM AOT は `execution.program.panic` を返した。両経路とも終了値は1で、到達済みの `defer` を実行した。共通契約が指定するのは範囲外での実行失敗と NUL 値との区別である。 N07 の対照

`doc.extract`は、成功時に`DocPage`を`Result`へ格納する。公開の`DocPage`は`items: List<DocItem>`を持つrecordであり、項目とエラーの形は[§13.3](#133-型と-api)を参照する。`doc.render_html`と`doc.render_markdown`はページのownerを借用し、独立したowned文字列を返す。HTML描画では本文をHTML escapeする。

**DocのownerとABIの照合（F290）:** 旧説明のforeign owner表記は、§13.3と現在のcatalog・providerが持つ公開recordの形へ同期した。不正なowner入力を空のABI文字列へfail-closeする境界は保持する。Rust補助関数がページ値を受け取ることと、公開ABIが入力recordを借用して内部値を再構築することは別の層の契約である。P50 text第3 test-only sliceのC1/C2に残るforeign ownerという履歴表記、C3の公開record graph、現在の生成・借用・解放経路の対応は実行台帳F290へ記録する。

`string`は内部で`Vec<u8>`を利用してよい。公開契約ではtext層の型として扱う。書記素単位の走査や正規化は、本章後半のUnicode節を通じて`std.text.unicode`の契約を確認する。

### 5.1 API ステータス区分

この区分は、操作群の仕様上の位置付けを示す。Rust補助APIの表記を含むため、一覧の綴りをすべて同名のReml callableとして読まない。公開名・署名は各節の正準宣言で確認する。「正式API」という区分と、各engine・targetでの提供状況も別々に確認する。

**正式APIの操作群:**

| 対象 | 関連する操作名 |
| --- | --- |
| `bytes` | `from_list`, `from_vec`, `from_vec_with_mode`, `from_slice`, `slice`, `decode_utf8`, `into_utf8`, `into_string` |
| `string` | `len_bytes`, `from_str`, `push_str`, `to_bytes`, `into_bytes`, `from_bytes`, `iter_graphemes` |
| `TextBuilder` | `new`, `with_capacity`, `reserve`, `push_bytes`, `push_str`, `push_grapheme`, `finish_with_effects`, `finish` |
| 検索・置換 | `TextPattern.Literal`, `TextPattern.GraphemeSeq`, `find`, `find_grapheme`, `replace` |
| IO・診断との接続 | `decode_stream`, `encode_stream`, `log_grapheme_stats` |

Unicodeの比較には `eq_bytes`、`eq_codepoint`、`eq_canonical` を使う。

公開名・互換面・提供状態と、計画APIの適用範囲は実行台帳F105・F106で照合する。既存の正式・current・計画の区分を、型検査の受理やRust補助実装の有無だけで変更しない。

### 5.2 `std.text.string` の scalar index 契約

`std.text.string`の低位文字操作は、Unicodeスカラ値を0始まりで数えた位置を使う。UTF-8バイト位置や書記素クラスタ位置とは異なる。次の宣言断片の名前は、すべて`std.text.string`からの相対名である。

```reml
fn char_at(text: string, index: int) -> char !{panic}
fn char_len(text: string) -> int
fn repeat(text: string, count: int) -> string
fn slice_by_scalar(text: string, start: int, end: int) -> string !{panic}
fn slice_from_scalar(text: string, start: int) -> string !{panic}
```

| 操作 | 有効な入力と結果 | 失敗・境界 |
| --- | --- | --- |
| `char_len` | Unicodeスカラ値の個数を返す | 結合文字列やemoji sequenceを1文字と数える保証はしない |
| `char_at` | `0 <= index < char_len(text)`の位置の`char`を返す | 負数・範囲外は安定したindex-out-of-bounds実行失敗。NUL文字その他の番兵へ置換しない |
| `slice_from_scalar` | `0 <= start <= char_len(text)`で、`start`から末尾を返す | `start == char_len(text)`は合法で空文字列。負数・範囲外は安定したindex-out-of-bounds実行失敗 |
| `slice_by_scalar` | `0 <= start <= end <= char_len(text)`の半開範囲`[start, end)`を返す | それ以外は安定したindex-out-of-bounds実行失敗 |
| `repeat` | 非負の`count`について入力スカラ値列を`count`回連結し、独立したowned `string`を返す | 負数、算術overflow、16 MiBを超える結果は安定実行失敗。部分結果を返さない |

各切り出しは0始まりで、終点を指定する場合は半開範囲 `[start, end)` を使う。入力は借用し、返した値は独立して保持できる。

| 公開入口 | 位置単位・戻り値 | 境界・範囲外 |
| --- | --- | --- |
| `std.text.slice_by_byte(text, range)` / `std.text.slice_from_byte(text, start)` | UTF-8 バイト位置、`Result<string, TextPositionError> !{mem}` | `Utf8ByteRange` または `uint` の開始位置を受け取る。元の位置で `InsideScalar`・`Reversed`・`OutOfBounds` を区別する |
| `std.text.bytes.slice_by_byte(bytes, start, end)` | 任意のバイト位置、`Result<bytes, UnicodeError> !{mem}` | UTF-8境界に関係なく切り出せる。負数・逆順・末尾超過は `Err` の `kind` が `InvalidRange` となる |
| `std.text.unicode.grapheme.slice_by_grapheme(text, start, end)` | 拡張書記素クラスタ、`Result<string, UnicodeError> !{mem, unicode}` | 書記素クラスタを丸ごと保持する。負数・逆順・末尾超過は `Err` の `kind` が `InvalidRange` となる |

たとえば `"α🙂"` の `[0, 2)` はバイト位置で `"α"`、スカラ値位置で `"α🙂"` になる。`"e\u{0301}🙂"` を書記素位置 `[0, 1)` で切り出すと `"e\u{0301}"` が得られる。文字列の元のバイト列を取り出す場合は `std.text.utf8.encode` で `bytes` に変換してから `std.text.bytes.slice_by_byte` を呼ぶ。

文字列のバイト長と同じ位置を始点・終点に指定した範囲は有効な空範囲で、`slice_by_byte` は `Ok("")` を返す。`slice_from_byte` で末尾を指定した場合も同じである。スカラ値の切り出しで有効な空範囲を指定した場合は、`string` の空文字列を直接返す。空の `bytes` を `decode_utf8` に渡すと空の `string` が得られる。

```reml
fn std.text.slice_by_byte(text: string, range: Utf8ByteRange) -> Result<string, TextPositionError> !{mem}
fn std.text.slice_from_byte(text: string, start: uint) -> Result<string, TextPositionError> !{mem}
```

`"猫A"` のバイト範囲 `[0, 3)` は `Ok("猫")`。終点を `1` にすると、元のバイト位置 `1` を持つ `Err` になる。先に範囲の前後関係を検査し、次に始点と終点の順で範囲内とスカラ値境界を検査する。`bytes` では同じ `[0, 1)` を取り出してから別に復号できる。 [位置と範囲の型](#81-位置単位と範囲変換)

旧 `std.text.slice` / `slice_from` は `slice_by_byte` / `slice_from_byte` に、旧 `std.text.string.slice` / `slice_from` は `slice_by_scalar` / `slice_from_scalar` に移行する。スカラ値の範囲が無効なときは到達済みの `defer` を実行して失敗する。 従来の境界対照

`std.text.string` の操作は明示的に選んで使う。

**範囲・失敗と実装の照合（F106）:** `char`の返値表記は基本型の正準名へ同期した。P50 text第7 test-only sliceには、当時のscalar範囲・bounded repeat・Darwin arm64独立C AOTの実証がある。物理ABIの`NULL`や空のABI文字列は、公開契約の正常な空文字列や安定実行失敗と区別して接続を検証する。`repeat`の個数と結果バイト数の上限、公開名ごとのbyte/scalar範囲、各engineでの失敗の扱いは実行台帳F106へ引き継ぎ、内部の失敗carrierを正常な返値として許可しない。

<a name="bytes-を読む"></a>

#### `bytes` を読む

次の宣言の名前は、すべて `std.text.bytes` からの相対名である。`bytes` の値には、`data.len()`、`data.get(i)`、`data.slice(start, end)` とメソッドでも呼べる。

```reml
fn len(bytes: bytes) -> int
fn get(bytes: bytes, index: int) -> Option<int>
fn at(bytes: bytes, index: int) -> int !{panic}
```

| 書き方 | 結果 | 範囲外 |
| --- | --- | --- |
| `data.len()` | バイト数 | — |
| `data.get(i)` | 0 から数えた位置 `i` のバイトを `0` から `255` の `int` で返す | 負数と末尾以降は `None` |
| `data[i]` | `at(data, i)` と同じバイト | `panic` |
| `data.slice(start, end)` | `slice_by_byte(data, start, end)` と同じ | `Err` の `kind` が `InvalidRange` |
| `for byte in data { … }` | 先頭から順に `int` を取り出す | — |

読み取りは `bytes` を写さず、1回にかかる時間は長さによらない。`slice` は、切り出した範囲を写した独立の `bytes` を返す。途中の数値をまとめて読むには、[`std.encode.binary.read_u32` など](../encode/reference.md#bytes-の途中から数値を読む)を使う。

### 5.3 ordinary text の反復・分割・変換契約

```reml
fn std.text.unicode.chars(text: string) -> Iter<char>
fn std.text.unicode.graphemes(text: string) -> Iter<string>
fn std.text.is_empty(text: string) -> bool
fn std.text.join(parts: Iter<string>, separator: string) -> Result<string, UnicodeError>
fn std.text.generate(count: int, init: (int) -> char) -> Result<string, CollectError> !{mem, panic}
fn std.text.lines(text: string) -> Iter<string>
fn std.text.split(text: string, separator: string) -> Iter<string>
fn std.text.split_once(text: string, separator: string) -> Option<(string, string)>
fn std.text.trim(text: string) -> string
fn std.text.utf8.decode(bytes: bytes) -> Result<string, UnicodeError>
fn std.text.utf8.decode_lossy(bytes: bytes) -> string
fn std.text.utf8.encode(text: string) -> bytes
fn std.text.utf8.decoder(limits: DecodeLimits) -> Utf8Decoder !{panic}
fn std.text.utf8.decoder_lossy(limits: DecodeLimits) -> Utf8Decoder !{panic}
fn std.text.utf8.feed(decoder: &write Utf8Decoder, bytes: bytes) -> Result<string, UnicodeError> !{write}
fn std.text.utf8.finish(decoder: Utf8Decoder) -> Result<string, UnicodeError>
fn std.text.string.to_lowercase(text: string) -> string
fn std.text.string.to_uppercase(text: string) -> string
fn std.text.template.filter_registry.empty() -> TemplateFilterRegistry
```

返却する `string`、`Iter`、互換 `List` は、入力ストレージから独立した所有値である。

入力の所有権は、通常の入力、decoderの更新、decoderの終了で読み分ける。旧説明の「入力はすべてborrowed」は、同節の署名と終了契約に合わせて次のように明確化する。

| 入力・操作 | 所有権 |
| --- | --- |
| 通常の文字列・`bytes`・反復入力 | 借用する |
| `utf8.feed`のdecoder | 可変借用して状態を更新する |
| `utf8.finish`のdecoder | 所有権を消費する。終了後は再利用しない |

**走査・結合・分割:**

| 操作 | 要素・返値 | 境界条件 |
| --- | --- | --- |
| `unicode.chars` | 先頭からUnicodeスカラ値を返す`Iter<char>` | UTF-8バイトや書記素ではない。空入力は空iterator |
| `unicode.graphemes` | 拡張書記素クラスタごとの`Iter<string>` | 結合文字列やemoji ZWJ sequenceは1要素。各要素は独立したowned `string` |
| `join` | `parts`を1回だけ左から反復し、空文字列の要素も含めて要素間だけにseparatorを挿入する | 空iteratorは空`string`。区切り文字を含む出力がUTF-8で16 MiBを超えると連結全体が失敗し、`EncodeFailure`、phase `std.text.join`の`Err`を返す |
| `lines` | LFまたはCRLFで分割し、終端記号を含めない | 末尾改行だけの追加空要素は作らず、空入力は空iterator。単独CRは改行にしない |
| `split` | 空でないseparatorを左から右へ非重複で照合する | 先頭・末尾・隣接separatorの空fieldを保持。空separatorでは各スカラ値を1要素の`string`とし、空入力は空iterator |
| `split_once` | 最初のseparatorの前後のowned `string`を組にした`Some` | separatorがなければ`None`。空separatorでは前方が空文字列、後方が入力全体 |
| `trim` | 前後の`White_Space` propertyに属するスカラ値だけを除く | 内部の列は変更しない。全スカラ値が空白なら空`string` |

`join` は公開 MIR と Darwin arm64 の LLVM AOT で提供する。出力のバイト数が上限を超えた場合は `offset` に上限のバイト数を入れる。 [経路の頂点名を区切り文字で結合する例](../../../docs/examples/collections/shortest_path/main.reml)

`generate(count, init)` は、添字 `0` から `count - 1` まで順に一度ずつ `init` を呼び、各 `char` を UTF-8 にして文字列に追加する。`count` は Unicode スカラ値の個数であり、出力の上限は UTF-8 で 16 MiB とする。`count` が `0` なら `init` を呼ばず、空文字列を返す。

負の件数、16,777,216 を超える件数、UTF-8 への格納中に上限を超える出力は `Err` の `kind` を `CapacityOverflow` とする。領域を確保できない場合は `OutOfMemory` を返す。上限を超えたスカラ値が得られた時点で生成を打ち切り、途中までの文字列は破棄する。`init` の効果は呼び出し元にも適用され、途中で `panic` が発生した場合は追加の呼び出しを止めてその `panic` を伝える。`init` には繰り返し呼べる関数を渡す。

`generate` は公開 MIR と Darwin arm64 の LLVM AOT で提供する。 [球の陰影を一行ずつ生成する例](../../../docs/examples/numerics/sphere_shading/main.reml)

**UTF-8の変換とdecoder:**

- `utf8.decode`は`bytes`を厳密にUTF-8検証する。成功値は入力の寿命から独立する。不正列では`UnicodeErrorKind.InvalidUtf8`を返し、最初の不正列より前の有効バイト数を`offset`へ保存する。
- `utf8.decode_lossy`は不正なUTF-8の最大部分列ごとにU+FFFDを一つ出力し、独立したowned `string`を返す。たとえば `E3 81` は `�`、`E3 81 42` は `�B` になる。`utf8.encode`は正準UTF-8バイト列を新しいowned `bytes`として返す。
- `DecodeLimits`は`max_output_bytes: uint`、`max_chunk_bytes: uint`をこの順で持つreadonly recordである。両値は1以上16 MiB以下でなければならない。範囲外のrecordからdecoderを構築するABI呼び出しはnullでfail-closeし、正準frontendはその範囲外の値を生成しない。

**実装確認。** `DecodeLimits` のfieldを整数リテラルやその定数式で指定して範囲外になる場合、型検査で `language.decode_limits.out_of_range` を報告する。macOS arm64のLLVM AOTでは、動的な値が範囲外でABIがnullを返すと、`decoder` の呼び出しで `execution.program.panic` を報告する。 C60の検証

`Utf8Decoder`はcopy不能なunique ownerである。`utf8.decoder` は厳密モードを、`utf8.decoder_lossy` は置換モードを選ぶ。どちらも同じ `feed` と `finish` を使う。

| 操作・状態 | 結果・次の状態 |
| --- | --- |
| `feed` | decoderを可変借用する。1 chunkは`max_chunk_bytes`以下。完全なスカラ値までをその呼出しのowned `string`として返す |
| chunk終端に未完のスカラ値がある | 最大3バイトの未完suffixだけを次回へ保持する。chunk境界でスカラ値を分割しても結果を変えない |
| 不正列を検出する | 厳密モードでは `InvalidUtf8` を返し、`offset` に入力先頭から数えた不正列の開始バイト位置を入れる。置換モードでは最大部分列ごとにU+FFFDを一つ出力する |
| stream出力が`max_output_bytes`を超える | `DecodeFailure` を返す。置換で出力するU+FFFDもUTF-8で3バイトとして数える |
| `finish` | decoderを消費する。未完列が残っていれば厳密モードで `InvalidUtf8`、置換モードで `�` を返す。未完列がなければ空の `string` を返す |
| failure状態、finish後の`feed`、二重finish | `DecodeFailure`でfail-closeする |

`feed` が失敗した場合はエラーだけを返し、decoderを終了状態にする。それまでに成功した呼び出しの `string` は引き続き使える。処理上限内であれば、成功値を呼び出し順に連結した結果は一括デコードと一致する。

MIRとネイティブLLVMは同じ逐次デコーダを使用する。どちらも入力先頭からの最初の不正バイト位置を返し、チャンクの切り方によって位置や置換結果は変わらない。

canonical draftの`LimitExceeded`と`Utf8Error`は、単独の公開型surfaceを持たない。current contractでは`std.text.UnicodeError`へ統合するpost-freeze型補正として扱い、診断化時も`kind`、`offset`、`phase`を失わない。

**大小変換・registry・互換面:**

`to_lowercase`と`to_uppercase`は、locale非依存のUnicode default case mappingをスカラ値列全体へ適用する。1スカラ値から複数への展開を保持し、ASCII-only変換へ縮退しない。正規化、case folding、locale固有規則は暗黙に行わない。locale-aware変換の契約は`std.text.unicode.to_lower` / `to_upper`を参照する。

`filter_registry.empty`はentryを持たないopaque `TemplateFilterRegistry`のowned ownerを返す。native layoutは非公開で、最後の`dec_ref`がpayloadを一度だけ解放する。既存template APIはregistryを借用し、所有権を消費しない。

旧`std.text.string.chars`と`std.text.string.split`は、同じ要素列をeagerなowned `List`へ収集するcompatibility-forwarderである。旧`string.is_empty`と`string.trim`も、対応する正準入口へ意味を変えずforwardする。旧名をこの判断だけで削除しない。これらの入口はすべてdeep explicit-import面であり、preludeへ再exportしない。

**公開接続と状態検査の照合（F291）:** 返値の要素列・独立ownerと、decoderの可変借用・消費・上限・terminal状態は別々に検証する。P50 portable text第3 sliceの当時の状態機械・独立C AOT記録、現在の型/ownership検査・provider/consumer、選定補助MIRの対応範囲は実行台帳F291で追補する。型受理だけで状態の制約や全engineの実装完了を保証しない。

### 5.4 portable検索・scalar変換契約

```reml
fn empty() -> string
fn from_char(value: char) -> string
fn from_int(value: int) -> string
fn len(text: string) -> int
fn contains(text: string, needle: string) -> bool
fn ends_with(text: string, suffix: string) -> bool
fn convert.format_bool(value: bool) -> string
fn convert.format_int(value: int) -> string
fn convert.format_float(value: float) -> string
fn convert.parse_bool(text: string) -> Result<bool, ParseError>
fn convert.parse_int(text: string) -> Result<int, ParseError>
fn convert.parse_float(text: string) -> Result<float, ParseError>
fn convert.parse_finite_float(text: string) -> Result<float, ParseError>
```

以下の操作では、文字列の生成・長さ・比較と、scalar値のformat/parseを区別する。

| 操作 | 返値・比較規則 |
| --- | --- |
| `empty` | ownedの空`string` |
| `from_char` / `from_int` | 順に1 Unicodeスカラ値の文字列、符号付き10進表現 |
| `len` | Unicodeスカラ値数。空入力は0。`byte_len`や書記素数とは区別する |
| `contains` / `ends_with` | UTF-8バイト列として完全な`string`を比較。正規化・case foldingは暗黙に行わない。空needle/suffixは常に一致。入力は借用、結果は`Copy` |
| `format_bool` | `true` / `false`だけを返す |
| `format_int` | 符号付き10進表現。正数に`+`、0以外に先行0を付けない |
| `format_float` | 有限値はRust `f64`の最短round-trip可能な10進表現を基礎とし、整数形にも`.0`を付ける。正負の0は`0.0` / `-0.0`、特殊値は`NaN` / `+Inf` / `-Inf` |

parseの成功条件と失敗は、formatの出力規則とは分けて確認する。

| 操作 | 成功条件・失敗 |
| --- | --- |
| `parse_bool` | ASCII小文字の`true` / `false`だけを受理する |
| `parse_int` | `int`の10進範囲を超える入力をoverflowとして`Err(ParseError)`へ写像する |
| `parse_float` | 符号と指数部を指定できるASCIIの10進表記を受理する。`NaN`、`+Inf`、`-Inf` はそれぞれ NaN、正の無限大、負の無限大に変換する |
| `parse_finite_float` | `parse_float` と同じ10進表記を受理し、`NaN`、`+Inf`、`-Inf` には `std.text.convert.non_finite_float` を返す |

`parse_float(format_float(value))` は、有限値と無限大を復元し、ゼロの符号を保つ。NaN の往復では NaN であることを保つ。10進入力は最も近い `float` に丸め、同距離では仮数の最下位ビットが偶数となる値を選ぶ。絶対値が極めて小さい入力は符号付きゼロに丸められる。`1e9999` のように10進入力の丸め結果が無限大となる場合、両方の浮動小数点解析関数が `std.text.convert.float_out_of_range` を返す。

各 parse API は前後の空白、桁区切り、ロケール固有の表記を許可しない。不正な浮動小数点表記のコードは `std.text.convert.invalid_float` とする。真偽値と整数の失敗にはそれぞれ `std.text.convert.invalid_bool` と `std.text.convert.invalid_int` を使う。エラーの値は所有される `ParseError` とし、入力のバイト位置0、1行目の1列目を起点とする。

native provider ABI は `std-text-portable-v1` とする。浮動小数点の変換は公開 MIR、LLVM JIT、LLVM・QBE・Cranelift のネイティブ AOT の対象とする。初期 Wasm は浮動小数点の文字列変換を未対応とし、使用箇所をコンパイル時に診断する。

当初の型と失敗情報は実行台帳F65・F292に記録されている。浮動小数点の文字列往復と判定の変更はN46 の実装記録を参照する。

## 6. 検索・置換・ビルダー

```reml
enum TextPattern = Literal(string) | GraphemeSeq(GraphemeSeq)

fn find(str: string, pat: TextPattern) -> Option<int>
fn find_grapheme(str: string, pat: TextPattern) -> Option<GraphemeIndex>
fn replace(str: string, pat: TextPattern, replacement: string) -> Result<string, UnicodeError> // effect {mem, unicode}
fn finish_with_effects(builder: TextBuilder) -> Result<(string, EffectSet), UnicodeError>
```

本節は、patternの種類、検索位置の単位、置換と構築終了の契約を扱う。`find` はバイト位置を `int` で返す。`find_grapheme` と `finish_with_effects` は設計上の補助操作を示す表記であり、公開入口との対応は以下の照合注記を参照する。

| pattern・操作 | 契約 |
| --- | --- |
| `TextPattern.Literal` | 引数文字列をowned payloadへ複製し、借用寿命から独立させる |
| `TextPattern.GraphemeSeq` | immutable owned `GraphemeSeq`を保持し、constructor引数の借用寿命から独立する |
| literal / grapheme列の置換 | 左から右へ非重複で全置換する。空patternでは暗黙挿入せず、`InvalidRange`の`Err`を返す |
| `finish_with_effects` | 監査・回帰テスト向けの補助API。通常利用では`finish`を優先する |

current source surfaceの`TextPattern`は、上記の2正準constructorだけを持つ。bare形とdot区切り形は次期majorまでの互換aliasである。regex置換variantはplannedであり、regex検索の契約は本章後半の`std.text.regex`を参照する。

### リテラル検索と正準等価検索

`std.text.contains`、`std.text.ends_with`、`TextPattern.Literal` を受け取る `std.text.find` は、元のUTF-8バイト列をそのまま照合する。リテラルの `find` は最初の一致の開始バイト位置を返す。空のリテラルはバイト位置 `0` に一致する。

```reml
fn std.text.unicode.find_canonical(text: string, needle: string) -> Option<(int, int)> !{mem, unicode}
```

元の `text` の拡張書記素境界で始まり、拡張書記素境界で終わる部分文字列を候補とする。候補と `needle` の正準分解形（NFD）が一致したとき、最も早い開始位置の一致を返す。`Some((start, end))` の2値は `text` の先頭からのUTF-8バイト位置で、範囲は `start` を含み `end` を含まない。不一致は `Option.None`、空の `needle` は `Some((0, 0))` を返す。大文字・小文字の差と互換文字の差は保持する。

たとえば `std.text.unicode.find_canonical("e\u{0301}x", "\u{00E9}")` は `Some((0, 3))` を返す。返った位置から `Utf8ByteRange` を作り、`{ start_byte: 0, end_byte: 3 }` を `std.text.slice_by_byte` に渡すと、元の分解形 `"e\u{0301}"` を取り出せる。同じ入力を `std.text.contains` で探すと `false` になる。

`find_canonical` はMIRとネイティブLLVM実行で利用できる。Wasmのゲストランタイムには対応する実装がなく、コンパイラは呼び出しをエラーとする。

**公開型・入口と旧呼称の照合（F293）:** `ByteIndex` / `GraphemeIndex`の検索単位、Rust補助型と公開`Int`、`find_grapheme` / `finish_with_effects`の公開pathは実行台帳F293で対応を追補する。未解決の型名から新しい公開aliasを作らない。

旧注記は、`append`を旧呼称として公開仕様を`push_str` / `push_bytes`へ統一するとしていた。一方、§2.1の正準`append(left, right)`は2文字列の連結操作である。旧呼称の注記が指す移行対象との対応はF293で照合し、この注記だけで連結入口の廃止や署名変更を決めない。

### 6.1 所有権とaggregate cleanup

構築器・検索・分割では、入力の借用やmoveと、結果を解放する時点を操作ごとに確認する。

| 対象・操作 | 所有権と終了の契約 |
| --- | --- |
| `TextBuilder.new` | unique-owned mutable handleを返す。暗黙copyを許さず、moveで所有権を移す。scope退出または明示dropで内部bufferを一度だけ解放する |
| `TextBuilder.finish` | builderの論理状態を消費し、内部bufferとは独立したowned `string`を返す。終了後のhandle利用は安定したuse-after-finish違反とし、二重解放や未定義動作にはしない |
| `find` | `string`と`TextPattern`を借用する。一致時は開始バイト位置を `Some(int)` で返し、不一致または不正なパターンでは `None` を返す |
| `split_whitespace` | `string`を借用し、各token文字列を保持する独立owned `List<string>`を返す。非空Listの最後のdropで全tokenを再帰的に解放する |

`find`の`None`と、tokenがない場合の正準の空Listは、物理ABIではどちらもnullで表される。それぞれの返値型を含めて読み分け、同じ言語上の値とはみなさない。

**公開名・結果型と解放経路の照合（F294）:** 表の`TextBuilder.new` / `TextBuilder.finish`は型に着目した操作表記であり、公開署名は[§2.1のbuilder契約](#21-基礎文字列builderbytes変換の正準署名)と対応付ける。`ByteIndex`と公開`int`の対応はF293に引き継いでいる。論理的な終了、scope/dropでの解放、結果の独立性、物理ABIのnullやstale handleの動作は実行台帳F294で別々に確認し、型受理や既存nativeテストの定義だけで全経路のcleanupを保証しない。

### 6.2 文字列補間と `format`

`std.text`は、言語構文としての文字列補間と、書式指定APIとしての`format`を分けて扱う。[A.4のデータリテラル](../../../spec/source/source-text.md#a4-データリテラル)と合わせて、どの文脈で波括弧を読むかを確認する。

| 表記・文脈 | 意味 |
| --- | --- |
| `"hello {name}"` | 言語の文字列補間。単純な文字列化と連結で文字列を生成する |
| `format("hello {}", name)` | 書式指定API。第1引数をformat stringとして読み、幅・精度・進数などを指定して整形する |
| `printf("hello {}\n", name)` | 同じ書式で整形し、結果を標準出力に書き込む |

```reml
fn format(fmt: string, args: ...) -> string
```

第1引数`fmt`は、compile-timeに既知の文字列リテラルであることを推奨する。current mainlineでは、その形を正本とする。通常文字列と同じquotingを使うが、中身の`{}` / `{:spec}`は言語補間ではなくformat placeholderとして扱う。

| 読み方・検査 | 契約 |
| --- | --- |
| 波括弧そのもの | `{{` / `}}`でliteralの波括弧を表す |
| 値を挿入する位置 | 第2引数以降を、placeholder順に左から右へ対応付ける |
| 個数が合わない | placeholder数と引数数が一致しなければコンパイルエラー |
| 型に必要な能力がない | placeholderが要求する書式能力を引数型が満たさなければコンパイルエラー |

**文脈・名前解決の照合（F16）:** format stringの文脈と通常の補間は、呼び出すAPIの役割に従って区別する。選定frontendのparser・型検査では、呼び出し名とaliasによる扱いの差がある。波括弧のescape、正準名・alias・関数値を経た呼び出しと診断は実行台帳F16で照合し、現在の名前依存の判定を言語規則として採用しない。

#### 6.1.1 placeholder 規則

| placeholder | 表示の意味 |
| --- | --- |
| `{}` | 既定表示。`Display`相当の文字列表現を使う |
| `{:?}` | debug表示 |
| `{:x}` / `{:X}` | 16進表示 |
| `{:b}` | 2進表示 |
| `{:o}` | 8進表示 |
| `{:0N}` | 幅`N`で`0`埋め |
| `{:0Nb}` / `{:0No}` / `{:0Nx}` / `{:0NX}` | 2進・8進・16進表示を、最小幅 `N` まで左側から `0` で埋める |
| `{:<N}` / `{:>N}` / `{:^N}` | 左寄せ / 右寄せ / 中央寄せ |
| `{:.N}` | 浮動小数などの精度指定 |

固定幅整数の十進表示は、文字列補間、`format`、`printf` のいずれでも、入力の符号と値を保つ。たとえば `u8` の255は `255`、`u32` の65は `65`、`u64` の最大値は `18446744073709551615`、`i64` の -1 は `-1` と表示する。幅指定のある十進表示にも同じ規則を適用する。

幅と進数を組み合わせると、たとえば `format("{:016b}", 5)` は `0000000000000101` を返す。幅を超える桁もすべて表示する。負の整数の2進・8進・16進表示には、符号を拡張した64ビットの二の補数を使う。`format` と `printf` は同じ規則に従う。

`N`は幅や精度の数値を記す位置を示す。MVPの正本は上記セットとし、名前付き引数やlocale-aware formattingは将来拡張とする。

**実行の対照。** ASCIIと `界` の `string` に左・右・中央寄せを適用し、MIRとmacOS arm64のLLVM AOTで同じ文字列になった。`string` への精度指定は選定した両経路の型検査で拒否された。 C57の修正と確認

**書式能力と単位の照合（F295）:** 既定表示・debug・進数・幅・精度の各能力、数値の許容範囲、幅や精度の単位、mainlineのliteral制約と上の推奨の適用範囲は実行台帳F295で照合する。ここでは新しい上限・trait実装・文字単位を選ばず、frontend・各engine・native providerの検査と描画を対応付ける。

#### 6.1.2 補間との整合

同じ波括弧でも、通常の文字列とformatの第1引数では意味が異なる。[言語構文A.4](../../../spec/source/source-text.md#a4-データリテラル)と合わせて、次の文脈を区別する。ここでの`format`は、§6.2の`std.text.format`を指す。

| 文脈 | 波括弧の意味 |
| --- | --- |
| 通常の文字列リテラル中の`{expr}` | 言語補間。式`expr`を参照して文字列化する |
| `format`の第1引数中の`{}` / `{:spec}` | format placeholder。第2引数以降の値を挿入する位置や書式を示す。この引数内では言語補間を行わない |

したがって、`"{value}"`と`format("{}", value)`はともに合法だが、前者は言語補間、後者はformat APIである。formatの第1引数に`"{value}"`と書いても、変数`value`を参照する補間式にはならない。

`printf("value={}\n", value)` は `std.io.print(std.text.format("value={}\n", value))` と同じ出力を行う。`printf` の第1引数は文字列リテラルで、書式、引数の個数と型を `format` と同じ規則で検査する。`%d` のような C の書式指定は文字として出力する。文字列だけを得る場合は `format` を使う。 [出力の戻り値と効果](../io/reference.md#10-stdioprint-ヘルプとエラー整形)

## 7. IO / Diagnostics との接続

文字列をストリームと受け渡す操作は`std.io`、文字列から幅や統計を得る操作は`std.text`が担う。公開入口と返値を次の表にまとめる。`Reader` / `Writer`は`std.io`の型を指し、text streamの詳細は[std.io §6](../io/reference.md#6-バッファtext-streamwatcher)と[§6.4](../io/reference.md#64-text-stream-codecの現行物理abi)を正本とする。

| 公開API | シグネチャ | 効果 | 返値と責務 |
| --- | --- | --- | --- |
| `std.io.decode_stream` | `fn decode_stream(reader: &write Reader, options: TextDecodeOptions) -> Result<string, Diagnostic>` | `!{io, io.blocking, write}` | ストリームから文字列を読む。公開失敗は`Diagnostic`。Unicode由来の失敗も診断へ変換する |
| `std.io.encode_stream` | `fn encode_stream(writer: &write Writer, text: string, options: TextEncodeOptions) -> Result<int, Diagnostic>` | `!{io, io.blocking, write}` | 文字列を書き出し、書き出したbyte数を返す |
| `std.text.log_grapheme_stats` | `fn log_grapheme_stats(text: string) -> Result<GraphemeStats, UnicodeError>` | `effect {unicode}` | 幅・統計を集計する。結果は監査メタデータの入力源にもなりうる |

`TextDecodeOptions` / `TextEncodeOptions`は[std.io §6の公開input recordと既定値](../io/reference.md#62-text-options-defaultの現行物理abi)を参照する。Unicode由来の失敗種別は、本章後半の[`UnicodeErrorKind`契約](#4-unicode-型と基本契約)に従う。`std.text`は`UnicodeError`を一次境界とし、公開codecの`Diagnostic`とは層を分ける。診断のモデルと変換は[`std.errors.diagnostic`](../errors/reference.md)、提示・transport・observabilityは[`std.system.diagnostics`](../system/reference.md#2-stdsystemdiagnostics-diagnostic-ハイライト統合)と協調する。

監査との接続では、次の名前を区別する。

| 名前 | 意味と扱い |
| --- | --- |
| `audit_id` / `change_set` | `log_grapheme_stats`の結果を監査へ結び付ける際に整合させる情報 |
| `text.grapheme_stats` / `text.utf8.range` | runtimeが統計やdecode結果を診断へ射影するときに付与してよい構造化メタデータの安定キー。CLI / LSP / auditで共有する |

`text.*`キーは`std.text`の公開canonical API名ではない。API名とは切り分けて維持する。また、統計を得ることと、診断や監査sinkへ送出することを同じ処理とはみなさない。

**公開境界の追補（F296・F297）:** streamの公開パス・効果は[`std.io`](../io/reference.md)とcatalogへ同期した。Rustの低位`UnicodeResult`と公開`Diagnostic`、失敗情報の射影・所有権、統計の効果記録と各consumerへの送出は実行台帳で追跡する。旧表の`effect {io, unicode}`を公開codecの要求へ残したり、内部のUnicode処理・監査markerから公開効果を追加したりしない。新しい効果・metadata必須化や未実証経路の適合は、この整理で決定しない。

## 8. `std.text.unicode`

`std.text.unicode`は、RemlのUnicode基盤として、正規化・書記素分割・ケース変換・幅計算の契約を定める。基礎文字列を扱う`std.text`と連携し、Unicode操作の条件や返値は本節の各APIで確認する。

前提となるスカラ値・拡張書記素クラスタ・正規化・表示幅の区別は[Unicode文字モデル](../../../spec/values/text-and-unicode.md)を参照する。byte数、スカラ値数、書記素数、表示幅を同じ尺度として読まず、各操作が指定する単位を使う。

### 0. 仕様メタデータ

| 項目 | 内容 |
| --- | --- |
| ステータス | 正式仕様 |
| 効果タグ | `@pure`, `effect {unicode}` |
| 契約参照モジュール | `std.errors`, `std.text`, `std.errors.diagnostic`, `std.system.diagnostics` |
| 相互参照 | [標準ライブラリ overview](../stdlib-overview.md), [`std.text`](reference.md), [Unicode 文字モデル](../../../spec/values/text-and-unicode.md) |

「正式仕様」は本節の契約の位置付けを示し、各engine・targetでの実装や検証の完了を示さない。効果タグは本節の分類であり、すべての操作がpureであることや、すべての操作に同じ効果を要求することを意味しない。`mem`を含む個別操作の要求は、後述する署名・効果注記で確認する。

契約参照モジュールは、型や失敗の定義、診断への変換、表示との連携を読むための参照先である。[標準ライブラリの概要 §0](../stdlib-overview.md#0-仕様メタデータ)に従い、実装のimport / link依存とは区別する。

### 1. 位置付け

`std.text.unicode`は補助層ではなく、Remlの中核となるUnicode基盤である。基礎文字列を扱う`std.text`と連携しつつ、正規化、境界分割、ケース変換、幅調整などの契約を担う。

読む順序は、次のように分ける。

| 確認したいこと | 参照先 |
| --- | --- |
| byte、スカラ値、拡張書記素クラスタ、表示幅の違い | [Unicode文字モデル](../../../spec/values/text-and-unicode.md) |
| `bytes` / `string` / `TextBuilder`による基礎文字列の扱い | [本章前半の§5](#5-文字列型の層構造) |
| Unicodeの型・操作、診断への接続 | 本節の§4〜§6 |
| 操作ごとに採用するUnicodeデータの版と更新 | [本節のcomponent別Unicode data](#52-component別unicode-data) |

文字列が有効なUTF-8であること、正規化されていること、書記素に分割されていることは、それぞれ別の条件である。必要な変換や検査は、各APIの契約に従って選ぶ。

### 2. 初期 API 範囲

初期の対象を、型と操作の目的ごとにまとめる。引数・返値・効果・所有権・失敗は、§4以降の個別契約を参照する。

| 目的 | 対象 |
| --- | --- |
| 書記素とその列、ロケールを表す | `Grapheme`, `GraphemeSeq`, `LocaleId` |
| 書記素・単語・文の境界で分割する | `segment_graphemes`, `segment_words`, `segment_sentences` |
| 正規化の変換・判定、識別子の準備を行う | `normalize`, `is_normalized`, `prepare_identifier` |
| 大文字・小文字・casefoldへ変換する | `to_upper`, `to_lower`, `to_casefold` |
| 幅を調整する | `width_map` |

この一覧の短い名前は、対象となる型や機能を示す。Remlから使う正準callable pathや互換aliasは、§4・§5の記述と対応付けて確認する。Rustの同名補助APIが存在することと、Remlの公開登録や各engine・targetでの提供は別である。正式APIの区分、公開名、実装側の対応は実行台帳F105で照合し、この一覧だけから新しいaliasや一括した実装済み扱いを導かない。

### 3. 互換注記

旧`2-3-core-text-unicode.md`のUnicode中心部は、本章へ統合した。これは章構成の移行履歴であり、現在の入口は本節である。低レベルUnicodeの契約は、前半の基礎文字列の扱いと責務を分けて読む。

章の統合と、公開API名やconstructorの互換性は別である。後者の正準形・期限は、次の§4と個別APIの契約を参照する。

### 4. Unicode 型と基本契約

まず、書記素やロケールを表す型と、正規化形式・失敗を表す型を区別する。

```reml
pub type Grapheme
pub type GraphemeSeq
pub type LocaleId

enum NormalizationForm = Nfc | Nfd | Nfkc | Nfkd

type UnicodeError = {
  kind: UnicodeErrorKind,
  message: string,
  offset: Option<int>,
  phase: string
}

type UnicodeErrorKind =
  InvalidUtf8
  | UnsupportedScalar
  | UnsupportedLocale
  | InvalidIdentifier
  | InvalidRange
  | DecodeFailure
  | EncodeFailure
```

| 型 | 表すものと所有権 |
| --- | --- |
| `Grapheme` | 表示単位となる書記素。cluster文字列を所有する |
| `GraphemeSeq` | 書記素の列とindex cache。cluster文字列とcacheを所有する |
| `LocaleId` | BCP-47準拠のロケール識別子。正規化済みの識別子を所有するimmutable nominal値。未対応ロケールは`UnsupportedLocale`を返す |

これら3型は入力`string`を借用し続けない、不変のowned値である。入力を先にdropしても利用できる。`LocaleId.parse`の結果は入力文字列から独立し、`canonical`の公開返値も呼出側が保持できる独立した文字列へ射影する。

3型のcopyは同じtyped ARC ownerをretainする。最後のdropだけが、内部文字列・cluster列・cacheを一度解放する。公開の明示`close`は持たない。

`NormalizationForm`は`Nfc`を標準とし、`Nfkc`は明示指定時のみ使う。ソースでは `NormalizationForm.Nfc` / `NormalizationForm.Nfd` / `NormalizationForm.Nfkc` / `NormalizationForm.Nfkd` と書く。

`UnicodeError`は操作が生成するreadonly recordである。利用者がrecord literalから偽造することは認めない。

| 公開field | 型 | 意味 |
| --- | --- | --- |
| `kind` | `UnicodeErrorKind` | 失敗種別 |
| `message` | `string` | 失敗の説明 |
| `offset` | `Option<int>` | 入力内のbyte offset |
| `phase` | `string` | 失敗した段階 |

source causeは、診断変換の内部情報として保持できるが、公開fieldにはしない。`Span`は呼出側が診断変換時に与える。構築式とパターンでは `UnicodeErrorKind.InvalidUtf8` のように書く。内部タグは上の宣言順に0〜6とする。

**互換名の契約:** `NFC` / `NFD` / `NFKC` / `NFKD`は次期majorまでの互換aliasであり、新規教材では使わない。現在の正準callable pathは`std.text.unicode.grapheme.graphemes`と`std.text.unicode.grapheme.display_width`である。対応する`Grapheme.*`はM0互換aliasとしてM4 major reviewまで同じschemeへforwardする。型名`Grapheme`自体は変更しない。

**実装との照合（F105・F298）:** 上の互換契約と現在のcatalog・型登録・既存テストの差は実行台帳F105で追跡する。所有権・独立した公開返値・readonly生成制限・エラー情報の射影は同台帳F298で照合する。型受理やRustの借用返値だけでこれらの契約を緩めず、互換名の廃止や全経路の実装済み扱いもここでは決定しない。

#### 4.1 API ステータス区分

正式APIと計画APIを次のように区別する。この区分は契約上の位置付けであり、各呼出し名の登録や全engine・targetの提供完了を示すものではない。

**正式API**

- `Grapheme::{as_str, display_width, is_emoji, byte_len, script, direction}`
- `GraphemeSeq::{len, iter, get, byte_offsets, byte_offset_at, grapheme_index_for_byte, grapheme_at_byte_offset, total_display_width, stats}`
- `segment_graphemes`, `segment_words`, `segment_sentences`
- `normalize`, `is_normalized`, `prepare_identifier`
- `to_upper`, `to_lower`, `to_casefold`, `width_map`, `width_map_with_stats`
- `Scalar::{from_u32, as_u32, as_char, to_string}`
- `LocaleId::{parse, canonical, und}`

**計画API**

- `Collator`

正準path・互換名・引数や返値の読み分けは§4・§5を参照する。Rust補助APIとの対応や公開登録の差はF105、各型の所有・生成制限はF298へ引き継ぎ、正式区分の引下げや計画APIの昇格をこの一覧の整理で行わない。

#### 4.2 `GraphemeSeq` の index cache / stats 契約

`GraphemeSeq`は、書記素を表示単位として扱うAPIに加え、位置の対応を安定して提供するcacheを保持する。本節で述べる対応は、コードポイント位置から書記素クラスタの先頭byte位置への写像である。

キャッシュの内部状態は次の情報を保持する。

| 保持する情報 | 意味 |
| --- | --- |
| `offsets` | 各 Unicode スカラ値の先頭バイト位置を並べた内部配列 |
| `version` | cacheを構築したときのUnicodeデータ版 |
| `generation` | 元の`bytes` / `string`の世代識別子 |

位置の単位は[Unicode文字モデル](../../../spec/values/text-and-unicode.md)と読み合わせる。cacheが命中しても、文字列本体のcopyやクラスタ列の再構築がすべて無くなることを意味しない。

**索引と実装の照合（F111）:** この対応の索引単位・要素幅、次節の入力世代と無効化を、現在のRust境界表や公開APIへどう結び付けるかは実行台帳F111で追跡する。実装が書記素の先頭byte列を使うことだけを理由に、上の対応や型・共有条件を別の契約へ置き換えない。

##### 4.2.1 再構築条件

位置の対応を再利用できるかは、入力の世代とUnicodeデータ版で確認する。

| 条件 | text側とcacheの扱い |
| --- | --- |
| `TextBuilder.finish`、`Str.into_bytes`、`Bytes.into_string`などで所有権や内部bufferが移る | text側は`generation += 1`したものとして扱う |
| `GraphemeSeq`が生成時に記録した`generation`と一致しない | `IndexCache`を破棄して再構築する |
| `UnicodeVersion`が変わる | 既存cacheを無効化し、`version_mismatch_evictions`を加算してから再計算する |

入力世代の更新と、cacheを保存・再利用する実装の世代番号を同一視しない。現在の接続、共有範囲、世代や版が一致しない場合の確認はF111へ引き継ぐ。

##### 4.2.2 `stats` の観測面

`GraphemeStats`は、`GraphemeSeq::stats`と`log_grapheme_stats`が生成するnominal readonly recordである。利用者によるraw record literal構築は認めない。

```reml
pub readonly record GraphemeStats {
  grapheme_count: uint,
  total_bytes: uint,
  total_display_width: uint,
  avg_width: float,
  emoji_ratio: float,
  primary_script: string,
  primary_ratio: float,
  script_mix_ratio: float,
  rtl_ratio: float,
  cache_hits: uint,
  cache_miss: uint,
  cache_generation: uint,
  cache_version: uint,
  unicode_version: string,
  version_mismatch_evictions: uint,
}
```

15fieldは、次の単位と役割で読む。

| 観測する情報 | fieldと読み方 |
| --- | --- |
| 個数・byte数・表示幅 | `grapheme_count` / `total_bytes` / `total_display_width`。それぞれの単位を区別する |
| 平均表示幅 | `avg_width`。比率を表すfieldとは区別する |
| 比率 | `emoji_ratio` / `primary_ratio` / `script_mix_ratio` / `rtl_ratio` |
| 主スクリプト | `primary_script`。runtime内部enumを安定した小文字labelへ射影する |
| cacheの観測値 | `cache_hits` / `cache_miss` / `cache_generation` / `cache_version` / `version_mismatch_evictions` |
| Unicodeデータ版 | `unicode_version` |

比率は有限な`0.0〜1.0`とし、空入力では`0.0`にする。count、byte、width、cacheの整数値は非負であり、公開`uint`へ情報を失わず射影する。

これらの観測値は本章前半の`log_grapheme_stats`と整合し、`text.grapheme_stats`や`collector.effect.text_cache_hits`へ転写できる。統計の保持・metadataへの転写と、診断や監査sinkへの送出は分けて確認する。

**公開射影の照合（F297）:** readonly生成制限、比率や整数の値域、全15fieldの公開carrier・metadataへの情報保存は実行台帳F297で追跡する。型受理や内部metadataの記録を、これらの制限や各consumerへの伝播が実証されたことにはしない。

##### 4.2.3 安全性

キャッシュは索引の配列を所有する。元の文字列を借りて位置だけを計算するため、キャッシュの索引配列を構築する処理は `unsafe` を要求しない。

文字列本体との寿命・所有権の整合はtext層が担う。本節はcacheの意味と無効化規則を定め、文字列本体・owner・境界ABIの安全性は、それぞれの契約で確認する。現在のRust実装の要素幅や共有との対応は、前節の実行台帳F111で照合する。

### 5. 正規化・ケース変換・幅調整

比較、書記素分割、正規化、識別子の準備、ケース変換、幅調整は、それぞれ異なる目的の操作である。まず署名で入力と返値を確認し、その後に各操作の条件を読む。

```reml
fn eq_bytes(left: string, right: string) -> bool
fn eq_codepoint(left: string, right: string) -> bool
fn eq_canonical(left: string, right: string) -> bool !{mem, unicode}
fn grapheme.display_width(text: string) -> int
fn grapheme.graphemes(text: string) -> GraphemeSeq // effect {mem, unicode}
fn normalize(string: string, form: NormalizationForm) -> Result<string, UnicodeError> // effect {mem, unicode}
fn is_normalized(str: string, form: NormalizationForm) -> bool
fn prepare_identifier(str: string) -> Result<string, UnicodeError> // effect {mem, unicode}
fn to_upper(string: string, locale: LocaleId) -> Result<string, UnicodeError>
fn to_lower(string: string, locale: LocaleId) -> Result<string, UnicodeError>
fn to_casefold(string: string) -> Result<string, UnicodeError> // effect {mem, unicode}
fn width_map(str: string, mode: WidthMode) -> Result<string, UnicodeError>
```

**比較と書記素。**

| 操作 | 単位・契約 |
| --- | --- |
| `eq_bytes` | UTF-8 byte列を順に比較する |
| `eq_codepoint` | Unicode scalar value列を順に比較する |
| `eq_canonical` | 両方をNFCに揃えたときのスカラ値の列が一致するかを調べる |
| `grapheme.graphemes` | Unicode 16.0.0・UAX #29のextended grapheme clusterで分割し、owned `GraphemeSeq`を返す。入力`string`はborrowし、返却ownerは入力を参照しない |
| `grapheme.display_width` | `unicode-width 0.1.14`・Unicode 15.1.0、non-CJK ambiguous width=1を使い、幅の合計を非負`int`で返す |

`string` は有効なUTF-8を保証するため、`eq_bytes` と `eq_codepoint` は [既定の等値](../../../spec/values/text-and-unicode.md#文字列の等価性とハッシュ) と同じ真偽を返す。たとえば `"é"` と `"e\u{0301}"` を同じ表記として照合したい場合は `eq_canonical` を使う。

**正規化と識別子の準備。**

| 操作 | 入力条件・結果・失敗 |
| --- | --- |
| `normalize` | `NormalizationForm`の4正準tagだけを受理し、NFC / NFD / NFKC / NFKDを`unicode-normalization 0.1.25`で適用する。不正tagは`Err(InvalidRange)`へfail-closeする |
| `is_normalized` | 指定した正規化形式で正規化済みかを判定し、`bool`を返す |
| `prepare_identifier` | ソースの字句解析と同じ識別子の文字・NFC規則を検証する。絵文字、bidi制御文字、文脈に合わない結合文字、空の入力を `Err(InvalidIdentifier)` で拒否する。成功値は入力から独立したowned `string` |

**ケース変換と幅調整。** `to_upper` / `to_lower`は`LocaleId`を引数に取る。`to_casefold`の現在のprofileと保証範囲は次の§5.1を参照する。これらの呼出し名・引数・返値は、上の署名と対応付けて読む。

幅変換は、CLI出力や差分表示でロケール非依存の見え方を揃えるために使う。`width_map_with_stats`は変換結果に加えて統計を返し、監査や回帰検証で利用する。表示幅を測る`grapheme.display_width`と、文字列を変換する`width_map`を区別する。

**提供経路の照合（F105・F107）:** 正準登録、Rust補助API、各engine・targetの提供や値の差は実行台帳で追跡する。公開返値・失敗・所有の契約を保持し、型受理や一部の代表実行を全操作・全環境への適合へ広げない。

#### 5.1 current casefold profile

`to_casefold` はロケールに依存しない、Unicode標準の完全な Default Case Folding を適用する。採用版の `CaseFolding.txt` の `C` と `F` を使い、写像のないスカラ値はそのまま返す。NFC や NFKC が必要な場合は `normalize` を明示的に呼ぶ。 [Unicode標準 §3.13.3](https://www.unicode.org/versions/Unicode17.0.0/core-spec/chapter-3/) [変換表](../../../tests/data/unicode/UCD/CaseFolding-17.0.0.txt)

たとえば `Straße` は `strasse`、`Σς` は `σσ`、全角の `Ａ` は全角の `ａ`、`İ` は `i` と結合点 `U+0307` になる。ロケール付きの大小文字変換には `to_upper` / `to_lower` を使う。 旧方式からの変更点

#### 5.2 component別Unicode data

Remlは、すべての処理に共通する単一の「Unicode版」を宣言しない。採用するUnicodeデータの版は、処理を担当するcomponentごとに管理する。次の表では、`implementation`にライブラリやRust処理系の版、`Unicode data`に使用するデータの版、`policy`に適用規則を示す。この3つを区別して読む。

| component | implementation | Unicode data | policy |
| --- | --- | --- | --- |
| grapheme segmentation | `unicode-segmentation 1.12.0` | 16.0.0 | UAX #29 extended grapheme |
| normalization | `unicode-normalization 0.1.25` | 17.0.0 | NFC/NFD/NFKC/NFKD |
| case mapping | RemlのUCD変換表 | 17.0.0 | Unicode大小文字変換 |
| case folding | RemlのUCD変換表 | 17.0.0 | 完全な Default Case Folding（C / F） |
| terminal display width | `unicode-width 0.1.14` | 15.1.0 | non-CJK ambiguous width=1 |
| regex classes | `regex-syntax 0.8.8` | 16.0.0 | 標準ライブラリの正規表現文字クラス |

`reml version --unicode` で処理ごとのデータ版、提供元、適用規則を確認できる。既定の対象はネイティブMIRで、`--engine aot`、`--engine llvm_jit`、または `--target wasm32-wasip2` / `wasm32-unknown-unknown` で切り替える。`--output json` では `unicode.engine`、`unicode.target`、`unicode.components` を取得できる。同梱データは `bundled`、実行対象に提供されない処理は `unsupported` と表示する。

`match` の正規表現パターンは `match_regex` として表示する。MIRでは同梱の正規表現テーブルを使う。ネイティブAOTの既定構成では通常のリンク設定で照会用プログラムを作り、既定のLLVM JIT（ORC）では同梱の実行器に問い合わせる。外部PCRE2の場合は `external` とし、ライブラリ版を `implementation_version`、Unicode版を `data_version` に表示する。PCRE2がUnicodeサポートなしで構築されているときは `external_no_unicode` と表示する。実行器やライブラリを照会できない場合は `inspection_error` に原因を表示する。 [正規表現パターンの実行方式](../../../spec/values/patterns.md#各パターンの仕様とエラー条件) [PCRE2の版照会API](https://www.pcre2.org/doc/pcre2_config/)

プロジェクトが `reml-official-locale` を固定しているときは `official_locale` も表示する。プロジェクトは作業ディレクトリから探すか、`--project PATH` で指定する。ネイティブAOTを選ぶとロック済みパッケージ版と、その実行時 provider から取得したデータ識別値を確認できる。 [公式ロケールのデータと決定性](../../plugins/locale/reference.md#4-locale-dataと決定性)

いずれかを更新した場合は、次を一緒に実施する。

- 該当するcacheを無効化する。
- conformance／goldenとV07境界fixtureを再検証する。
- [プログラミング書V07](../../../docs/books/programming/volumes/V07-unicode-text.md)と[コンパイラ書V14](../../../docs/books/compiler/volumes/V14-runtime-stdlib-text-unicode-format-regex-documentation.md)の採用版を再検証する。

更新の手順と検査資産の扱いは[バージョン管理と更新手順](../language-api-context.md#バージョン管理と更新手順)を参照する。依存版やデータ版の記述、テスト定義の存在、各engine・targetでの実行証拠は、それぞれ分けて確認する。未検証の対応は実行台帳F110で追跡する。

### 6. 診断・Parse との接続

Unicode操作の失敗を、Parse層や共通診断へ渡すための接続面を示す。まず3つの署名で、変換元・返値・引数順を確認する。

```reml
fn unicode_error_to_parse_error(span: Span, err: UnicodeError, phase: string) -> ParseError
fn unicode_error_to_diagnostic(span: Span, err: UnicodeError, phase: string) -> GuardDiagnostic
fn unicode_result_to_diagnostic<T>(span: Span, phase: string, result: Result<T, UnicodeError>) -> Result<T, GuardDiagnostic>
```

| 接続面 | 役割・返値 |
| --- | --- |
| `unicode_error_to_parse_error` | `ParseError`を返す軽量なhelper。[`std.parse`](../parse/reference.md)側で期待値や`span`を保ち、失敗を伝える |
| `unicode_error_to_diagnostic` | `GuardDiagnostic`を返す正規変換面。[`std.system`](../system/reference.md)を通じて`std.errors.diagnostic` / `std.system.diagnostics`へ接続する |
| `unicode_result_to_diagnostic<T>` | `Result<T, UnicodeError>`から`Result<T, GuardDiagnostic>`への橋渡し。成功側の型`T`と、診断へ変換する失敗側を区別する |

引数の`phase`は、`lex`、`normalize`、`render`など、呼出し側の責務名を表し、診断キーの一部として使う。エラー値自身の`UnicodeError.phase`や、呼出し側が渡す`span`と読み分ける。

診断値の生成と、その送出・表示・transportは別の処理である。診断の共通契約は`std.errors.diagnostic`、reportやtransportは`std.system.diagnostics`を参照する。

**公開経路と情報保存の照合（F105・F296）:** 本節の署名と、Rust helperの借用入力・feature別返値・Result helperの引数順、Remlの公開path・型・各engineの提供は実行台帳で対応付ける。期待値・span・phase・offset・内部原因の保存も、生成元から変換先・consumerまで確認する。Rust helperが存在することだけで、公開呼出しや診断送出まで検証済みとは扱わない。

### 7. セキュリティと運用

Unicodeセキュリティ補助APIは、本章の一部として扱う。署名では、方針を渡す処理、検出結果の取得、長さを制限する切詰めを次のように分ける。

```reml
fn sanitize_input(text: string, policy: SanitizePolicy) -> Result<string, UnicodeError>
fn detect_suspicious_patterns(text: string) -> List<SuspiciousPattern>
fn safe_truncate(text: string, max_bytes: int) -> string
```

| API | 署名で示す役割 |
| --- | --- |
| `sanitize_input` | `SanitizePolicy`を受け取り、処理結果または`UnicodeError`を返す |
| `detect_suspicious_patterns` | 検出結果を`List<SuspiciousPattern>`で返す |
| `safe_truncate` | `max_bytes: int`を受け取り、切詰め結果を`string`で返す |

混在script、制御文字、危険な正規化差異の検出は、Unicode層の責務とする。文字列本体の保持や構築との責務を分ける。Regex engineやtemplate埋め込みに関する高度機能は、本章後半の`std.text.regex` / `std.text.template`節で扱う。

**未確定の個別契約（F299）:** `SanitizePolicy`と`SuspiciousPattern`の公開形、検出・処理の規則、`safe_truncate`の切断境界や負数・0・上限超過時の扱いは、本節だけでは確定していない。入力と返値の所有・効果、公開経路・実行方式との対応も実行台帳F299で扱う。ここでは特定の方針・番兵・既定動作を補わず、宣言とUnicode層の責務を保持する。

### 8. エンコーディング境界 API

UTF-16 と Latin-1 の変換を追加する場合の署名案を示す。UTF-16 はコード単位の列、Latin-1 はバイト列として受け渡す。これらの変換は公開カタログへの登録と実行方式ごとの検証を要する。

```reml
fn to_utf16(text: string) -> List<u16>
fn from_utf16(code_units: List<u16>) -> Result<string, UnicodeError>
fn to_latin1(text: string) -> Result<bytes, UnicodeError>
fn from_latin1(data: bytes) -> string
```

| 操作 | 変換先・返値・失敗 |
| --- | --- |
| `to_utf16` | 妥当な UTF-8 から、各スカラ値を表す UTF-16 コード単位を生成する |
| `from_utf16` | UTF-16 コード単位を復号し、対にならないサロゲートを診断する |
| `to_latin1` | 各スカラ値を対応する1バイトに変換し、表現不能な値を診断する |
| `from_latin1` | 各バイトを同じ数値の Unicode スカラ値に変換する |

`to_utf16` / `from_utf16`は、他言語ランタイム、LSP、OS APIなど、UTF-16境界との相互運用入口である。型・借用の表記は[基本型と合成型](../../../spec/README.ja.md#値式型)と対応付けて読む。型の受理、変換の値、境界での所有・寿命は、それぞれ分けて確認する。

**診断への任意転写。** runtime実装は、診断・Parse接続の§6で示した`unicode_error_to_parse_error` / `unicode_error_to_diagnostic`を通じて、`unicode.phase`、`unicode.kind`、`unicode.span`、`unicode.offset`などを`Diagnostic.extensions`へ付与してよい。これは任意の転写であり、全呼出しでの自動付与を定めるものではない。

これらの`unicode.*`キーは構造化診断の安定語彙であり、`std.text` / `std.parse` / diagnostics間で共有する。呼び出せるAPIの正準名`std.text.unicode.*`とは用途を区別する。変換先・情報保存・送出の対応は、診断・Parse接続の§6と実行台帳F296で照合する。

バイト順を持つ UTF-16LE・UTF-16BE のバイト列は、この署名案の `List<u16>` と別の境界を持つ。公開時には、不正列と表現不能な値の位置、空入力、上限、変換結果の独立性を各実行方式で照合する。 実行台帳 F300

`to_base64` / `from_base64`のような、文字エンコーディング以外の表現変換は、本章には含めず別責務として扱う。

#### 8.1 位置単位と範囲変換

`std.text.unicode` の位置変換は、渡された元の文字列を基準にする。範囲の両端は0始まりで終了位置は排他的とする。型は `std.text` から参照できる。フィールド名には単位が含まれるため、同じ数値でも異なる単位のレコードを誤って渡すと型エラーになる。

```reml
type Utf16Range = { start_utf16: uint, end_utf16: uint }
type Utf8ByteRange = { start_byte: uint, end_byte: uint }
type GraphemeRange = { start_grapheme: uint, end_grapheme: uint }
type TextPositionErrorKind = Reversed | OutOfBounds | InsideScalar | InsideGrapheme
type TextPositionError = { kind: TextPositionErrorKind, offset: uint }
type DisplayColumnBias = Before | After

fn utf16_range_to_utf8_bytes(text: string, range: Utf16Range) -> Result<Utf8ByteRange, TextPositionError>
fn utf8_bytes_to_utf16_range(text: string, range: Utf8ByteRange) -> Result<Utf16Range, TextPositionError>
fn utf8_bytes_to_grapheme_range(text: string, range: Utf8ByteRange) -> Result<GraphemeRange, TextPositionError>
fn grapheme_range_to_utf8_bytes(text: string, range: GraphemeRange) -> Result<Utf8ByteRange, TextPositionError>
fn expand_utf8_byte_range_to_grapheme_boundaries(text: string, range: Utf8ByteRange) -> Result<Utf8ByteRange, TextPositionError>
fn display_column_to_utf8_byte(text: string, column: uint, bias: DisplayColumnBias) -> Result<uint, TextPositionError>
```

厳密な範囲変換では、開始が終了より大きい場合は `Reversed` を返す。順序が正しければ開始、終了の順に検査する。`offset` は入力の単位で、`Reversed` なら開始位置、それ以外なら問題の位置を示す。終端は空範囲の境界として使える。UTF-8の多バイト文字の途中とUTF-16のサロゲートペアの途中は `InsideScalar`、単位の終端を超える位置は `OutOfBounds` となる。UTF-8・UTF-16間の変換はスカラ境界を使うので、結合マークだけを指す範囲も保持する。書記素単位へ変換するには拡張書記素クラスタの境界が必要で、スカラ境界がクラスタ内にある場合は `InsideGrapheme` となる。

たとえば `"界e\u{0301}🙂"` のUTF-16範囲 `[3, 5)` はUTF-8範囲 `[6, 10)` へ変換できる。UTF-16範囲 `[4, 5)` は開始がペアの途中にあるため `InsideScalar` になる。UTF-8範囲 `[4, 6)` は結合マークだけを指し、`expand_utf8_byte_range_to_grapheme_boundaries` を使うと `é` 全体の `[3, 6)` になる。拡張は各端を外側の書記素境界まで動かし、境界上の端はその位置を使う。入力の端点には有効なUTF-8境界を求める。

```reml
use std.text.Utf16Range
use std.text.unicode as Unicode

let emoji: Utf16Range = { start_utf16: 3 as uint, end_utf16: 5 as uint }
let bytes = Unicode.utf16_range_to_utf8_bytes("界e\u{0301}🙂", emoji)
```

`display_column_to_utf8_byte` は渡された一行の拡張書記素クラスタを順番に測り、0始まりの表示列に対応するUTF-8バイト位置を返す。各クラスタの幅には§5の非CJK規則を適用し、幅0も保持する。改行やタブのレイアウトは呼び出し元で済ませる。幅の広いクラスタの途中を指す列では、`Before` はクラスタの開始、`After` は終了を返す。幅0のクラスタをまたいで複数の境界が同じ列になる場合は、`Before` が最初の境界、`After` が最後の境界を返す。入力した列が合計幅を超えると `OutOfBounds` を返す。

公開実行の検証対象はMIR、ネイティブLLVM AOT、ORC。初期Wasm CoreとWASI Preview 2では専用providerが必要で、使用時は `target.wasm.runtime_symbol_unavailable` を報告する。

## 9. `std.text.*` 高度節の見取り図

本章後半は、旧高度text系列を`std.text`の一冊へ吸収した統合節である。目的に応じて、次の担当節へ進む。

| 担当節 | 扱う契約 |
| --- | --- |
| [`std.text.regex`](#10-stdtextregex) | pattern実行、Unicode profile、regex capability |
| [`std.text.template`](#11-stdtexttemplate) | template segment、filter registry、render policy |
| [`std.text.pretty`](#12-stdtextpretty) | `Doc` layout API、CST printer |
| [`std.text.doc`](#13-stdtextdoc) | document model、comment extract、doc emission、doctest policy |

これらの節と、共通契約の正本を読み分ける。

| 共通の関心 | 参照する正本 |
| --- | --- |
| diagnosticsの意味論 | `std.errors.diagnostic`（[`std.errors`](../errors/reference.md)） |
| report / transport | `std.system.diagnostics`（[`std.system`](../system/reference.md)） |
| 監査の命名 | `std.system.audit`（[`std.system`](../system/reference.md)） |

parser metadataやCSTの構造定義自体は[`std.parse.*`](../parse/reference.md)に残す。本章後半は、それらのtext化・整形・表示を扱う。節の統合は文書構成の整理であり、個別APIの公開path・実装owner・各engineの提供は、それぞれの契約と実行台帳F105で照合する。

## 10. `std.text.regex`

この節では、regexのcurrent APIと型、Unicode profileの運用、plannedなparse連携とcapability・監査連携の順に説明する。最初にメタデータと位置付けを確認し、現行契約と将来案を読み分ける。

### 10.1 仕様メタデータ

| 項目 | 内容 |
| --- | --- |
| ステータス | 正式仕様 |
| 正準名 | `std.text.regex` |
| 効果タグ | `effect {regex}`, `effect {unicode}`, `effect {audit}` |
| 契約参照モジュール | `std.text`, `std.text.unicode`, `std.system.runtime`, `std.errors.diagnostic`, `std.system.audit` |
| 相互参照 | [`std.text`](reference.md), [`std.parse`](../parse/reference.md), [`std.system`](../system/reference.md) |

「正式仕様」は文書の区分を示す。個々のAPIがどのengine・targetで提供され、検証されたかは別に確認する。効果タグは本節で扱う分類であり、個別操作の効果要件は、それぞれの契約と対応付けて読む。契約参照モジュールと、利用者が必要とするimportやpackage artifactも区別する。

### 10.2 位置付け

`std.text.regex`は、regex API、Unicode profileの運用、pattern実行契約の正本である。parseと接続する場合も、本節はtext側のpattern契約を扱う。関連する責務は次の正本へ委譲する。

| 責務 | 正本・委譲先 |
| --- | --- |
| parserの意味論 | `std.parse.*` |
| diagnosticsの意味論 | `std.errors.diagnostic` |
| report / transport | `std.system.diagnostics` |
| compile / timeout / cache / capability境界の監査event命名 | `std.system.audit` |

以下のcurrent APIと、後続のplannedなparse連携・capability/監査連携を読み分ける。関連機能の名前があることだけで、current実装での提供や監査送出まで保証したとは扱わない。

### 10.3 current API と型

最初に、最小の3操作とOptions/Errorの宣言を示す。型の宣言、公開pathの登録、各実行方式で扱える値の表現を分けて確認する。

```reml
fn options.default() -> RegexOptions
fn compile(pat: string, options: RegexOptions) -> Result<RegexHandle, RegexError>
fn is_match(rx: RegexHandle, text: string) -> bool

type RegexOptions = {
  literal: bool = false,
  max_ast_nodes: int = 4096,
}

type RegexError = {
  kind: RegexErrorKind,
  span: Option<Span>,
  message: string,
  suggested_profile: Option<UnicodeClassProfile>,
}

enum RegexErrorKind =
  | Syntax
  | InvalidRange
  | UnsupportedUnicodeClass
  | UnsupportedFlag
  | TooManyNodes
  | Timeout
  | CapabilityRequired

```

**公開登録と実行の範囲。** 最小のsource／MIR面は、上の`options.default`、`compile`、`is_match`である。現在のcatalogとfrontendには、`run_mode.default`、`run`、`to_diagnostic`の登録もある。従来の「`run`と`to_diagnostic`はsource面へ未昇格」という説明を、この登録状況へ更新する。登録されていることと、MIR・nativeの提供や返値の表現まで一致することは別である。

packageへの移行・compatibility placementとAPI IDの扱いは、後続の§11.8 / §11.9で定める。そこでの`official.text`契約を、最小面の`RegexHandle`や`is_match -> bool`へそのまま置き換えない。

| Option | 条件・意味 |
| --- | --- |
| `literal` | 既定値は`false`。`true`ではmeta文字を無効化し、安全なstring-search経路として扱う |
| `max_ast_nodes` | 既定値は`4096`。patternのbyte長ではなく、`regex-syntax`が正規化したHIR／構文木のnode数を数える |

`RegexError`は、宣言に示した4fieldと7kindを参照する。この宣言と、Rust helperの内部エラー、MIRの失敗値、診断変換で保存される情報との対応は、下のF301で照合する。型や一部のfieldが受理されることだけで、全fieldの取得や情報保存を検証済みとはしない。

**runtime `run`の範囲。** `start_at` / `end_at`はUTF-8 byte offsetである。範囲の逆転、範囲外、char boundary違反は、sliceする前に検査し、`regex.range.invalid`へ分類する。これらの入力でpanicしてはならない。

**将来案。** flags、GraphemeMode、timeout、audit sink、JIT capability、custom Unicode setはricher planned surfaceであり、current保証ではない。

**公開型・値表現・情報保存の照合（F105・F301）:** 宣言と登録、最小MIR面と追加登録、Rust/nativeのowner・失敗表現は実行台帳で追跡する。Optionsのrecordと内部constructor、Errorの4field/7kind、資源上限・範囲・診断の対応を生成元からconsumerまで確認する。内部表現に合わせた公開型の変更、未記載の負数・上限規則、全engine提供や診断送出の保証は、ここで補わない。

### 10.4 Unicode profile 運用

現在使うデータと、将来選べるようにする機能を分ける。

| 現行の範囲 | 内容 |
| --- | --- |
| regex class data | `regex-syntax 0.8.8`のUnicode 16.0.0 tableを使う |
| sourceからの版選択 | 別versionを選択するprofile APIは、まだない |

custom set、`\\p{dsl:Name}`、version selector、過去version互換tableはplannedである。現在のデータ版は、前半の[component別Unicode data](#52-component別unicode-data)と対応付けて読む。

crate更新時は、class／case-insensitiveの差分とHIR node countを再検証し、current data versionを更新する。ライブラリやデータの版記述と、更新後の差分検証は別々に確認する。

### 10.5 planned parse 連携

この節は、計画するparse連携の条件と責務を示す。ここで挙げるprofileの参照点や設定名を、current APIへ実装済みのfieldや版選択機能として読み替えない。

| 関心 | planned連携での処理・条件 |
| --- | --- |
| 結果の変換 | `std.parse`側の派生combinatorが、`run`の結果をparserの`Reply`へ変換する |
| Unicode版の整合 | `RegexHandle.unicode_profile.version`と`RunConfig.extensions["regex"].unicode_profile`が一致しない場合、`regex.unicode.mismatch`を生成する |
| 位置の整合 | `regex_token`由来のspan計算を、byte単位だけでなくgrapheme幅とも整合させる。位置の単位と表示幅の対応を確認する |
| メモ化の昇格 | `find_all = true`や`GraphemeMode`が内部memo policyの昇格を要求する場合は、その事実をdiagnosticsとauditに残す |

parse側が保持するのは、`RegexHandle`を受け取る派生parser面と、`Reply` / `Span` / diagnosticsへの正規化責務だけである。接続側の定義は[`std.parse`](../parse/reference.md)の§10を参照する。

**条件と位置の照合（F302）:** 本節の版不一致時の診断生成と、[`std.parse`](../parse/reference.md) §10.4の「診断化して実行を止めてよい」の対応、profileの公開形、byte位置とgrapheme幅、メモ化昇格の条件・観測を実行台帳F302で確認する。両章の義務を一律に強めたり弱めたりせず、未記載の既定値・失敗段階・停止規則はここで補わない。

### 10.6 planned capability・監査との整合

計画する機能では、実行の権限、監査eventの送出、実行統計の収集を分けて扱う。

| 条件・対象 | planned連携での要件 |
| --- | --- |
| `PatternFlag::Jit`を指定する | [`std.system`](../system/reference.md)の`std.system.runtime`にあるregex JIT capabilityを必要とする |
| `audit`を指定する | `regex.match`、`regex.timeout`、`regex.memo.promoted`などのeventを監査へ送る |
| 実行統計を収集する | opt-inとし、常時コストを発生させない |

current runtimeはRust `regex 1.12.2`を使う。JIT／PCRE2相当engineをcurrentの前提にはせず、導入時には別capability contractを必要とする。

**認可・観測・送出の照合（F302）:** 具体的なcapability登録とStage、`audit`の指定と共通event分類、統計のopt-in、sinkへの情報保存・送出失敗の対応は、[`std.system`](../system/reference.md)の正本と実行台帳F302で照合する。統計の収集条件を、共通監査ポリシー全体の抑止条件と同一視しない。新しいflag・capability ID・既定の収集動作は、ここでは選択しない。

## 11. `std.text.template`

この節では、template segmentと式・制御の構造、filterの登録、compile / render、失敗と診断、`official.text`のproduct境界の順に説明する。メタデータと位置付けを確認してから、具体的な構造とAPIへ進む。

### 11.1 仕様メタデータ

| 項目 | 内容 |
| --- | --- |
| ステータス | 正式仕様 |
| 正準名 | `std.text.template` |
| 効果タグ | `@pure`, `effect {mem}`, `effect {audit}` |
| 契約参照モジュール | `std.text`, `std.system.runtime`, `std.errors.diagnostic`, `std.system.audit` |
| 相互参照 | [`std.text`](reference.md), [`std.parse`](../parse/reference.md), [`std.tools`](../tools/reference.md), [`std.system`](../system/reference.md) |

「正式仕様」は文書の区分を示す。個々のAPI・filterについて、公開pathや型、効果、capability・Stage、engine・targetでの提供を別々に確認する。`@pure` / `effect {mem}` / `effect {audit}`のタグは、各操作やfilterの条件と対応付けて読む。契約参照モジュールの列挙と、利用者のimportやpackage artifactも区別する。

### 11.2 位置付け

`std.text.template`は、template segment構造、filter registry、compile / render APIの正本である。[文字列補間と`format`](#62-文字列補間と-format)などの基本整形APIは`std.text`前半に残し、本節は高度な埋め込み展開とrender policyを扱う。

構造を確認する場合は[§11.3](#113-セグメント構造と抽象構文)、コンパイル後の実行や出力を確認する場合は[§11.5](#115-コンパイルとレンダリング-api)へ進む。filterの登録・権限条件は、その間の§11.4で読む。

| 関心 | 正本・参照先 |
| --- | --- |
| filterのcapability・Stage条件 | `std.system.runtime`（[`std.system`](../system/reference.md)） |
| error code・severity | `std.errors.diagnostic`（[`std.errors`](../errors/reference.md)） |
| 監査eventの命名 | `std.system.audit`（[`std.system`](../system/reference.md)） |

**提供範囲と効果の照合（F105・F267）:** 本節が示す契約と、Rust helper・公開登録・各engineの実行、後続§11.8 / §11.9の`official.text`契約を実行台帳で対応付ける。分類タグ、操作やfilterの効果、capability検証、診断値の生成、実際の監査送出は、それぞれ確認する。内部実装や一部の検証結果に合わせて、公開契約の範囲・効果・失敗を変更しない。

### 11.3 セグメント構造と抽象構文

テンプレート全体のsegment、埋め込む式、制御ブロックを分けて定義する。次の宣言では、それぞれのvariantと保持する値を確認する。

```reml
pub type TemplateSegmentId = u32

pub type TemplateSegment =
  | Literal(str: string)
  | Interpolate(expr: TemplateExpr, filters: List<TemplateFilterId>)
  | Control(block: TemplateBlock, body: List<TemplateSegment>)
  | Comment(str: string)

pub type TemplateExpr =
  | Path(IdentPath)
  | Literal(TemplateLiteral)
  | Call(IdentPath, args: List<TemplateExpr>)

pub type TemplateBlock =
  | If(condition: TemplateExpr, else_body: Option<List<TemplateSegment>>)
  | For(bind: Ident, iter: TemplateExpr)
  | Scoped(scope: Ident, params: List<TemplateExpr>)

pub type TemplateLiteral = string | bool | int | float | Json
```

| 構造 | variant・役割 |
| --- | --- |
| `TemplateSegment` | `Literal`、`Interpolate`、`Control`、`Comment`で構成する。埋込み式のfilter列と、制御ブロックのsegment列は宣言の型に従う |
| `TemplateExpr` | `Path`、`Literal`、`Call`で、参照・値・呼出しを表す |
| `TemplateBlock` | `If`、`For`、`Scoped`で、制御ブロックを表す |

`TemplateSegment`は`List`ベースで保持し、`TemplateProgram`生成時に共有構造を採用する。`Scoped`は`TemplateBlock`のvariantで、`Control` segmentへ渡す制御ブロックの1つである。template固有namespaceを表し、拡張余地を残す。旧説明では、この組合せを`Control::Scoped`と表記していた。

値モデルは、config / dataの再編先と整合させる。`TemplateLiteral`の列挙、filterに渡す`Value`、後続の`official.text.TemplateValue`との対応は、型名の類似だけで同一とせず、下のF303で照合する。

### 11.4 フィルター登録と capability 連携

```reml
pub type TemplateFilter = fn(Value, List<Value>, &TemplateRenderCtx) -> Result<Value, TemplateError>

pub type TemplateFilterRegistry
pub type TemplateFilterId = u32

fn register_secure(registry: &write TemplateFilterRegistry, name: string, filter: TemplateFilter, requires: CapabilityId) -> Result<(), TemplateFilterError>
fn register_pure(registry: &write TemplateFilterRegistry, name: string, filter: TemplateFilter) -> Result<(), TemplateFilterError>
fn lookup(registry: &TemplateFilterRegistry, id: TemplateFilterId) -> Option<(TemplateFilter, CapabilityId)>
```

| 操作 | 条件・結果 |
| --- | --- |
| `register_secure` | capability検証フローを通し、未付与時は`TemplateError::CapabilityMissing`を返す |
| `register_pure` | capabilityを要求しない純粋filter向けの登録入口 |
| `lookup` | IDからfilterとcapabilityの対応を`Option<(TemplateFilter, CapabilityId)>`で調べる |

`TemplateFilterId`は解析段階で解決し、render時の名前検索コストを避ける。宣言の固定幅型名は、[基本型](../../../spec/README.ja.md#値式型)に合わせて`u32`とする。

宣言の返値`TemplateFilterError`と、上の未付与時の`TemplateError::CapabilityMissing`との接続は、下のF303で照合する。`register_pure`の対象となるfilterの純粋性と、registry更新の効果も分けて確認し、ここでは新しいエラー型やcapabilityの番兵を補わない。

**公式パッケージのフィルター。** §11.9の `TemplateFilters` が関数値を保持する。例えば `{{ name | replace(other) | wrap }}` では、`replace` に `name` の値と引数 `other` の値を渡し、その結果を `wrap` に渡す。フィルターを左から順に適用してから描画形式に応じてエスケープする。権限付きフィルターは登録時と各呼び出しの直前に、実行開始時に保存した付与、提供元の現在の状態、要求Stageを照合する。 実装・検証記録

### 11.5 コンパイルとレンダリング API

解析して再利用するprogramを生成する段階と、contextを使って出力する段階を分ける。program・context・sink・escape policyの型を、各操作の署名と対応付けて読む。

```reml
pub type TemplateProgram
pub type TemplateContext = Map<string, Value>
pub type TemplateRenderCtx
pub type TemplateSink = fn(Chunk) -> Result<(), TemplateError>
pub enum EscapePolicy = HtmlStrict | Text | Custom(fn(string) -> Result<string, TemplateError>)

fn compile(template: string, registry: &TemplateFilterRegistry) -> Result<TemplateProgram, TemplateError>
fn render(program: &TemplateProgram, context: TemplateContext, sink: TemplateSink) -> Result<(), TemplateError>
fn render_to_string(program: &TemplateProgram, context: TemplateContext) -> Result<string, TemplateError>
fn with_escape_policy(program: &TemplateProgram, policy: EscapePolicy) -> TemplateProgram
```

| 操作 | 役割・結果 |
| --- | --- |
| `compile` | テンプレート構文を解析し、再利用可能な`TemplateProgram`を生成する |
| `render` | `TemplateSink`へ逐次chunkを渡すstreaming経路 |
| `render_to_string` | 単純な利用向けに、所有文字列を返す経路 |
| `with_escape_policy` | `HtmlStrict`を既定とし、明示的な切替だけを許す |

署名では、`compile`はregistryを、`render` / `render_to_string` / `with_escape_policy`はprogramを借用する。返値の所有・共有、contextやcallbackの保持、失敗時の後始末は、それぞれの契約との対応を確認する。

**公開接続と個別契約の照合（F105・F267・F303）:** ASTと値モデル、filterのID解決・登録失敗、programの共有/所有・sinkとescapeの条件を実行台帳F303で追跡する。Rust最小helper、公開登録、各engine、後続の`official.text`契約を区別し、内部表現に合わせて宣言を縮めない。型受理だけを共有構造・capability検証・streaming・HTML escapeや全失敗情報の実証とは扱わない。

### 11.6 エラーモデル

次は、テンプレート処理の失敗値と診断変換のAPI宣言断片である。失敗値が保持する情報と、公開診断へ変換・提示する処理を分けて読む。

```reml
pub enum TemplateError =
  | ParseError(Diagnostic)
  | FilterMissing{name: string, available: List<string>}
  | CapabilityMissing{id: CapabilityId, filter: string}
  | RenderPanic{reason: string, backtrace: Option<TraceId>}
  | SinkFailed{diagnostic: Diagnostic}

fn to_diagnostic(err: TemplateError, span: Option<Span>) -> Diagnostic
fn from_parse_error(parse: ParseError) -> TemplateError
```

| 失敗値 | 保持する情報・責務 |
| --- | --- |
| `ParseError` | 宣言の`Diagnostic`を保持する |
| `FilterMissing` | filter名と修正候補の一覧を保持し、diagnosticsでの候補提示と整合させる |
| `CapabilityMissing` | capability IDとfilter名を保持し、filter registryとruntime capability境界の失敗を表す |
| `RenderPanic` | 理由と任意のbacktraceを、宣言の`string` / `Option<TraceId>`で保持する |
| `SinkFailed` | IO / network出力失敗の`Diagnostic`を保持し、render処理と出力経路の責務を分ける |

`from_parse_error`は`ParseError`を`TemplateError`へ、`to_diagnostic`は`TemplateError`と任意の`Span`を`Diagnostic`へ変換する宣言である。公開診断へ引き渡す条件は次節を参照する。

**失敗値と診断変換の照合（F296・F303・F304）:** 5つのvariantとpayload、filter登録の失敗型、診断変換の引数・保存情報を実行台帳で対応付ける。Rust最小helperの2種類の失敗や、後続`official.text`のopaque errorを、この宣言の全variantへ対応済みとは扱わない。未記載のpanic捕捉範囲や、既存診断と引数`span`が競合した場合の優先順は、ここでは補わない。

### 11.7 diagnostics・audit との接続

template固有失敗の既定domainは`DiagnosticDomain::Template`とする。診断値のモデルは[`std.errors`](../errors/reference.md)の`std.errors.diagnostic`、公開診断の提示・transportと監査への正規化は[`std.system`](../system/reference.md)を参照する。

本節の正準コードは、`template.render.failure`、`template.filter.unknown`、`template.capability.missing`、`template.escape.bypassed`である。失敗値のvariantと診断コードは、それぞれの契約として対応を確認する。

| 対象 | 条件・要件 |
| --- | --- |
| `Diagnostic.extensions["template"]` | `template_id`、`segment`、`filter`、`capability`、`escape_policy`、`context_snapshot`を保持してよい |
| 個人情報を含む`context_snapshot` | CLI / LSP / auditへ渡す前にマスクする |

追加情報の保持は任意であり、保持した`context_snapshot`に対する上記のマスク条件とは分けて読む。診断値を生成することと、CLI / LSPで提示したり監査sinkへ送出したりすることも別の処理である。情報の保存・正規化とマスクの適用順序はF296・F304、監査送出と効果はF267で照合し、未記載のfield型や全失敗への一律付与は補わない。

### 11.8 `official.text` product境界

この節は、`std.text`の互換入口と公式packageへの移行関係を定める。API IDの関係、物理的な配置の互換性、実行経路の提供状況を分けて確認する。

| 移行対象 | API IDと互換性 |
| --- | --- |
| regexの`compile` / `is_match`、templateの`compile` / `render_to_string` | 別API IDを持つ`official.text.regex.compile` / `is_match`、`official.text.template.compile` / `render`へのcompatibility forwarderとして扱う。`render_to_string`から`render`への対応は、package移動と同時に生じる名称移行である |
| regexの`options.default` / `run_mode.default` / `to_diagnostic`、templateの`to_diagnostic` | API IDを維持したまま`official.text`へpackage relocationする。現行`std.text`物理面はplacement compatibilityとして残る |

移行先は、`reml-official-text` packageを明示的にimportする公開面である。preludeへ再exportしない。配布artifactとtarget frontend projectionがない段階では、core compilerへ`official.text`をbuiltin注入しない。package-nativeの型・署名・制限とartifactの条件は、次の§11.9で読む。

**実装・移行記録。** 現在のv3 catalogでは、上の8つの`std.text`物理面は明示的`unsupported`である。`official.text`のcatalogは、解決済みartifactを前提に19のpackage valueとversioned direct-native routeを持つ。この2つの経路を、互換関係やAPI IDだけから同じ提供状態とはみなさない。

従来の「provider接続はP50 function driftで別途閉じる」という記述は、接続前の計画である。2026-09-17のofficial.text第1 sliceとtest-only sliceは、package側の7 APIと4 APIをそれぞれ閉じた記録として読む。Rustのregex / template extension moduleと過去の実行証拠だけを根拠に、旧`std.text`経路の接続済み化や、未監査engine・targetへの対応拡大を行わない。現在の提供範囲と再開条件は、[P80最終handoff](../maintenance.md)と各catalogを照合する。

`std.text` sourceの削除は未承認である。移行先の先行提供、利用観測、deprecation、exact fix-it、移行期間、明示的なremoval authorizationが揃うまで保持する。上のslice完了だけで、削除条件を満たしたとは扱わない。

### 11.9 `reml-official-text` v0.1 contract

`official.text`は、`reml-official-text` artifactが解決されたときだけ有効にする。Reml coreへのbuiltin登録やpreludeへの再exportは行わない。現行`std.text.regex` / `std.text.template`の公開identityは保持する。

パッケージの17 valueは、パッケージ固有の13 valueと、API IDを維持して移転する4 valueからなる。互換入口・名称移行・placement compatibilityの関係は、前の[§11.8](#118-officialtext-product境界)を参照する。

次の宣言断片で、compiled owner、検索・置換の結果と指定、templateの値と制限、各APIの完全署名を確認する。宣言後の説明は、既定値、所有権、置換、上限、templateの対応範囲、targetの順に読む。

```reml
pub opaque type Regex

pub type Match = {
  start: USize,
  end: USize,
  text: string,
}

pub type Captures = {
  groups: List<Option<Match>>,
}

pub type RegexRunMode = {
  start_at: Option<USize>,
  end_at: Option<USize>,
  find_all: bool,
}

pub enum Replacement =
  | Literal(string)
  | Expand(string)

pub opaque type Template
pub opaque type SecureTemplate
pub opaque type TemplateFilters

pub type TemplateLimits = {
  max_source_bytes: USize,
  max_nodes: USize,
  max_depth: USize,
}

pub enum TemplateValue =
  | Null
  | Bool(bool)
  | Int(int)
  | UInt(uint)
  | Float(float)
  | Str(string)
  | List(List<TemplateValue>)
  | Object(Map<string, TemplateValue>)

pub type RenderOptions = {
  escape_html: bool,
  max_output_bytes: USize,
}

fn official.text.regex.compile(pattern: string, options: RegexOptions) -> Result<Regex, RegexError>
fn official.text.regex.is_match(regex: Regex, text: string) -> Result<bool, RegexError>
fn official.text.regex.find(regex: Regex, text: string) -> Result<Option<Match>, RegexError>
fn official.text.regex.captures(regex: Regex, text: string) -> Result<Option<Captures>, RegexError>
fn official.text.regex.replace(regex: Regex, text: string, replacement: Replacement, limit: USize) -> Result<string, RegexError>
fn official.text.regex.options.default() -> RegexOptions
fn official.text.regex.run_mode.default() -> RegexRunMode
fn official.text.regex.to_diagnostic(error: RegexError) -> Diagnostic

fn official.text.template.compile(source: string, limits: TemplateLimits) -> Result<Template, TemplateError>
fn official.text.template.compile_with_filters(source: string, limits: TemplateLimits, filters: TemplateFilters) -> Result<Template, TemplateError>
fn official.text.template.compile_with_capabilities(source: string, limits: TemplateLimits, filters: TemplateFilters) -> Result<SecureTemplate, TemplateError>
fn official.text.template.filters.empty() -> TemplateFilters
fn official.text.template.filters.register_pure(registry: TemplateFilters, name: string, filter: (TemplateValue, List<TemplateValue>) -> Result<TemplateValue, TemplateError>) -> Result<TemplateFilters, TemplateError>
fn official.text.template.filters.register_secure(registry: TemplateFilters, name: string, filter: (TemplateValue, List<TemplateValue>) -> Result<TemplateValue, TemplateError>, capability: CapabilityId, required_stage: StageId) -> Result<TemplateFilters, TemplateError> !{runtime}
fn official.text.template.render(template: Template, values: Map<string, TemplateValue>, options: RenderOptions) -> Result<string, TemplateError>
fn official.text.template.render_to_sink(template: Template, values: Map<string, TemplateValue>, options: RenderOptions, sink: (string) -> Result<(), TemplateError>) -> Result<(), TemplateError>
fn official.text.template.render_to_sink_with_capabilities(template: SecureTemplate, values: Map<string, TemplateValue>, options: RenderOptions, sink: (string) -> Result<(), TemplateError>) -> Result<(), TemplateError>
fn official.text.template.render_with_capabilities(template: SecureTemplate, values: Map<string, TemplateValue>, options: RenderOptions) -> Result<string, TemplateError>
fn official.text.template.to_diagnostic(error: TemplateError) -> Diagnostic
```

**公開署名と既定値。** `Text` / `usize`という仕様内別名に依存せず、公開署名では`string` / `USize`に正規化する。上の位置・上限・件数の型は、package catalogと既存の完全署名の決定に合わせて`USize`とする。

`RegexOptions.bounded()`、`TemplateLimits.safe()`、`RenderOptions.escaped()`のdefault引数はfrontendが暗黙合成しない。呼出しでは、完全署名に従って引数を明示する。

| API | 既定値 |
| --- | --- |
| `options.default()` | `literal = false`、`max_ast_nodes = 4096` |
| `run_mode.default()` | `start_at = None`、`end_at = None`、`find_all = false` |

**値と所有権。** `Regex`と`Template`は、変更不能なコンパイル済み構造を所有する値（immutable compiled owner）である。copy時は外側ownerをretainし、最後のdropでcompile graphを1回だけ解放する。実行APIはownerをconsumeせず、call中だけborrowする。

| 値・操作 | 保持する情報・所有権 |
| --- | --- |
| `Match` | `start` / `end`は入力`string`のUTF-8 byte offset。`0 <= start <= end <= byte_len(text)`かつchar boundaryである |
| `Match.text` | 一致領域の独立したowned copy。入力bufferをborrowし続けない |
| `Captures.groups` | `groups[0]`は全体一致、後続はcapture group順 |
| `to_diagnostic` | typed errorをborrowし、`std.errors.diagnostic.Diagnostic`の23-field owned表現を返す |

**置換。** replacementの種類によって、`$`の扱いを分ける。

| 指定 | 展開規則 |
| --- | --- |
| `Replacement::Literal` | `$`を含む全byteをliteralとして扱う |
| `Replacement::Expand` | `$0`と`$name`を展開する |

`limit = 0`は置換なし、`limit > 0`は左から最大`limit`件とする。未定groupとoutput上限超過は、typed `RegexError`で失敗する。

**上限の検査。** compile時の入力・構造の検査と、render時の出力の検査を分ける。

| 処理 | 検査・維持する上限 |
| --- | --- |
| regex compile | 実行前に`RegexOptions.max_ast_nodes`を検査する |
| template compile | 実行前に`TemplateLimits`の3上限を検査する |
| template render | compile済みprogramのnode / depth上限を維持し、`max_output_bytes`を超えるchunkを追加する前に失敗する |

**templateの対応範囲。** `{{ name }}` は名前に対応する値を読み、scalarを表示し、list / objectは有限再帰で表示する。`escape_html = false` は平文モードで、置換する値をそのまま出力する。`escape_html = true` はHTMLモードで、本文のテキスト位置に埋め込む値の `& < > " '` をエスケープする。テンプレートに直接書かれた文字はそのまま出力する。

| テンプレートの構文 | 評価と出力 |
| --- | --- |
| `{% if visible %}…{% else %}…{% endif %}` | `visible` の `TemplateValue.Bool` に従い、一方のブロックだけを評価する。`else` は省略できる |
| `{% for item in rows %}…{% endfor %}` | `rows` の `TemplateValue.List` を入力順に評価し、各要素をブロック内の `item` として扱う。空のリストは何も出力しない |

制御ブロックの引数は名前で指定する。ループ中は内側の束縛を優先し、抜けると外側の束縛や `Map` の値が再び見える。参照した値がなければ `template.value.missing`、条件や反復対象の型が合わなければ `template.control.type` を返し、位置はブロックの開始タグを指す。`max_nodes` は全体で1、埋め込みと `if` / `for` は各1を数える。`max_depth` はコンパイル時に制御ブロックの入れ子を、描画時に値を表示する再帰の深さを制限する。

HTMLモードは、タグ・属性・コメントの途中や、`script`・`style` など本文以外の規則を持つ要素内での埋め込みと制御タグを拒否する。例えば、分岐やループの開始タグと終了タグは、どちらもHTML本文のテキスト位置に置く。解釈が実行環境によって変わる要素や、対応するマークアップを判定できない箇所の後に埋め込みや制御タグがある場合も、描画前に `template.html.unsupported_context` を返す。実行時に選ばれない分岐も検査する。位置はテンプレート内のUTF-8バイト範囲として、`to_diagnostic` の `extensions["template.source_span"]` に保持する。 [HTMLの字句解析](https://html.spec.whatwg.org/multipage/parsing.html#tokenization)

純粋フィルターは `filters.empty()` で登録表を作り、`filters.register_pure` が返す新しい登録表を `compile_with_filters` に渡す。元の登録表は再利用できる。フィルター関数の効果を登録時に検査するため、`register_pure` は直接呼び出す。関数の効果が空であることをコンパイラが確認できる場合に登録できる。通常の `compile` は空の登録表を使う。

`filters.register_secure` は権限IDと要求Stageを確認して関数値を保持し、新しい登録表を返す。フィルター本体は描画時に実行する。`compile_with_capabilities` は同じ登録表から `SecureTemplate` を作り、`render_with_capabilities` が描画する。純粋フィルターと権限付きフィルターは同じテンプレート内で使える。通常の `compile_with_filters` で権限付きフィルターを参照すると、フィルター名の位置で `template.filter.requires_secure_template` を返す。

`render_with_capabilities` は `runtime` と登録された関数に由来する開いた効果行を持つ。実行時に選ばれる関数の効果を静的に確定できないため、閉じた効果上限に含まれることの証明が必要な箇所では診断する。描画時の権限またはStageが不足した場合は、フィルターを呼ぶ前に `template.capability.missing` を返す。

フィルター引数には埋め込み内から参照できる値の名前を並べる。フィルターの適用と引数は `max_nodes` にそれぞれ1個として数える。未対応の制御ブロックや未知のフィルターは、コンパイル時に位置付きの `TemplateError` を返す。`template.filter.unknown` の位置はフィルター名を指す。埋め込みの外に書いた `|` は通常の文字として扱う。描画時に、エスケープされた値とテンプレートの文字を合わせたUTF-8バイト数が `max_output_bytes` を超える場合は失敗する。

**分割出力。** `render_to_sink` と `render_to_sink_with_capabilities` は、描画順に空でない `string` を出力先の関数へ渡す。成功時に各断片を連結した文字列は、対応する文字列を返す入口の描画結果と同じになる。UTF-8の文字の途中で断片を切らず、断片の境目は実装に任せる。バイト上限とHTML文脈の検査は両方の描画入口で共通である。

出力先が `Err` を返すと `template.sink.failure`、panicを起こすと `template.sink.panic` を返し、残りの描画と出力を停止する。すでに出力先に書き込まれた部分は残り得る。出力先の関数は描画中に同期的に呼ばれる。分割出力の効果には出力先の効果が含まれ、権限付きの入口ではさらに `runtime` と登録済みフィルターの効果が加わる。

**targetの条件。** target別の提供と検証は、次の条件に従う。

| target | 対応条件 |
| --- | --- |
| `macos-arm64` | native conformance providerと独立artifact consumerがPASSした場合のみsupported |
| Wasm / WASI | 専用providerとfixtureが追加されるまで、`official.text.unsupported_target`でfail closed |
| その他 | nativeの証拠を外挿しない |

**CLI検証記録。** 2026-12-02 JSTに試験用の解決済みartifactとlockを公開 `reml run` に渡し、macOS arm64のLLVM AOTでregexのコンパイル・検索・capture・置換と、templateのコンパイル・描画を確認した。旧 `std.text` の未提供入口はLLVMのbackend段階で `backend.lowering.unsupported_std_text_api` を返す。同じ公式artifactを渡したWASIでは、名前解決後のbackend段階で表の未対応診断を返した。MIR interpreterでの公式入口はprelinkで `execution.mir.operation_unsupported` になった。 公開CLIの検証記録

**型・値・制限の照合（F105・F301・F303〜F305）:** packageにおける`RegexOptions` / `RegexError` / `TemplateError`の定義、前節までの同名型とのidentity、値の所有・返値・失敗情報、replacementとnode / depth / output上限の検査は、実行台帳F305で対応付ける。今回の型表記の同期は既存のpackage契約に基づく。未記載の負数・0・範囲外の扱いや、list / objectの表示順・区切り、panic・確保失敗・途中出力の新しい保証は、ここでは選択しない。catalogの登録、過去のfixture、今回読んだsourceを、全境界条件や全engine・targetの新しい実行証拠とは扱わない。

## 12. `std.text.pretty`

この節では、`Doc`を組み立てて幅に応じたレイアウトを選ぶ処理と、CSTを`Doc`へ変換する処理を扱う。型と操作は[§12.3](#123-型と-api)、レイアウトの規則は[§12.4](#124-レイアウト規則)、CSTからの変換は[§12.5](#125-cst-printer)で確認する。使い方の例は§12.6に置く。

### 12.1 仕様メタデータ

| 項目 | 内容 |
| --- | --- |
| ステータス | 正式仕様 |
| 正準名 | `std.text.pretty` |
| 効果タグ | `@pure`, `effect {mem}` |
| 契約参照モジュール | `std.text`, `std.text.unicode`, `std.parse.cst` |
| 相互参照 | [`std.text`](reference.md), [幅に応じて描画する例](../../../tests/examples/practical/std_text/pretty/layout_width_basic.reml) |

「正式仕様」は文書の区分である。個々の操作の公開名・型・効果と、engine・targetでの提供は別々に確認する。`@pure` / `effect {mem}`のタグは、各操作の条件と対応付けて読む。契約参照モジュールの列挙を、利用者のimport指定や全操作の実装完了とは同一視しない。

### 12.2 位置付け

`std.text.pretty`は、Wadler-Leijen系の`Doc` layout APIの正本である。formatter、code generation、CSTに基づくlossless整形の共通基盤として使う。`Doc`の構成とレイアウトを本節で定め、関連する型・入力構造・診断表示は次の正本へ委ねる。

| 関心 | 正本・担当 |
| --- | --- |
| 基本文字列型 | `std.text`。本章前半の[文字列型の層構造](#5-文字列型の層構造)を参照する |
| 幅計算の語彙・grapheme規約 | `std.text.unicode`。本節のレイアウト規則から、本章前半の幅計算へ辿る |
| CSTのnode・trivia・lossless parse | [`std.parse`](../parse/reference.md)の`std.parse.cst`。CSTを`Doc`へ変換する側は本節の§12.5が担当する |
| diagnostics reportのcanonical render pipeline | [`std.system`](../system/reference.md)の`std.system.diagnostics` |

**責務・公開接続・効果の照合（F105・F111・F267）:** 本節の定義とcatalog、Rust helper、公開ABI、各engine・targetの対応を実行台帳で追跡する。型の存在や内部の文字幅計算・確保だけから、全操作の提供、所有権・幅規約への適合、効果の一律追加や緩和を導かない。具体的な操作・レイアウト・CST変換の条件は、続く§12.3〜12.5で確認する。

### 12.3 型と API

次は、`Doc`の生成・組合せ・描画と、CSTからの変換を行うAPIの宣言断片である。`CstNode`の定義と取得方法は、[`std.parse`](../parse/reference.md)の`std.parse.cst`を参照する。

```reml
pub type Doc

fn text(value: string) -> Doc
fn line() -> Doc
fn softline() -> Doc
fn group(doc: Doc) -> Doc
fn nest(indent: int, doc: Doc) -> Doc
fn concat(left: Doc, right: Doc) -> Doc

fn render(doc: Doc, width: int) -> string

type CstPrinter
type CstNode
fn cst_printer() -> CstPrinter
fn cst_doc(printer: CstPrinter, node: CstNode) -> Doc
```

| 操作 | 役割 |
| --- | --- |
| `text` / `line` / `softline` | `Doc`を生成する |
| `group` / `nest` / `concat` | `Doc`のレイアウト候補や組合せを構成する |
| `render` | `Doc`と幅を受け取り、`string`へ描画する |
| `cst_printer` | CST変換に使う`CstPrinter`を生成する |
| `cst_doc` | `CstPrinter`を使い、`CstNode`を`Doc`へ変換する |

`Doc`は、再帰的な変更不能の所有構造（recursive immutable owner graph）である。`Text` nodeの文字列と、`Concat` / `Nest` / `Group`の子nodeを所有する。copy時は外側ownerをretainし、最後のdropでgraph全体を一度だけ解放する。`render`は`Doc`を消費せず、call中だけ借用し、独立した`string`を返す。

`CstPrinter`は、利用者がraw値を偽造できない、状態を持たない名目型のtoken（stateless nominal token）である。`cst_printer`だけが生成する。copy時はretainし、最後のdropでtoken ownerを解放する。型の存在だけを理由に、未接続のpretty callableや未監査targetをavailableへ昇格しない。

公開APIが入力を借用することと、Rust内部の関数が複製した値を受け取って処理することは、別の境界の説明である。生成・借用・複製・解放と公開型の対応は、下のF306で照合する。

### 12.4 レイアウト規則

レイアウト候補の選択条件と、選択に使う文字幅の規約を分ける。

| 対象・条件 | 規則 |
| --- | --- |
| `group` | 可能なら改行を潰し、`softline`を空白へ置換する |
| `width`を超える場合 | `softline`を改行へ変換する |
| 文字幅 | 本章前半の`std.text.unicode`にある`display_width`とgrapheme規約を正本とする |

表示幅は、バイト長やスカラ値数とは区別する。[Unicode節の幅計算](#5-正規化ケース変換幅調整)と本節の判断を対応付ける。固定改行と`softline`、入れ子のgroup、幅0・負数・境界値の扱いを、規則の説明だけから新しく補わず、F111・F306で実装と照合する。

### 12.5 CST printer

`CstPrinter`は、`std.parse.cst`が返すCSTを`Doc`へ変換する標準printerである。`cst_doc`は、`trivia_leading`、`children`、`trivia_trailing`の順に、各部分を入力順で連結する。

| 入力 | 出力の扱い |
| --- | --- |
| trivia | `TriviaKind`の種別に関わらず、`Trivia.text`をそのまま出力し、既定ではlossless経路を維持する |
| `CstChild.Token` | `Token.text`をそのまま出力する。追加整形は明示的な別段で行う |

**型・所有・幅・CSTの照合（F105・F111・F267・F306）:** 公開の9署名と型・owner、レイアウトの条件と表示幅、CSTの保持内容とsource token・回復時のsynthetic token、triviaと出力順の対応は、実行台帳F306で追跡する。型検査、MIR、native、CSTの各経路を分け、空CSTの変換や一部の受理を、全入力のlossless再現・共有/解放・全targetの適合へ広げない。未記載の上限・失敗型や、正本の幅規約に対する例外を、ここでは選択しない。

### 12.6 例

最初の例は、文字列と`softline`を組み合わせた`Doc`を、`group`でまとめて描画する。仕様上の返値は`"let x = 1"`である。この9文字の表示幅は指定幅`10`に収まり、`softline`は空白になる。

```reml
use builtin.std.text.pretty as Pretty

fn main() -> string {
  let doc = Pretty.group(
    Pretty.concat(
      Pretty.text("let"),
      Pretty.concat(Pretty.softline(), Pretty.text("x = 1"))
    )
  )
  Pretty.render(doc, 10)
}
```

次は、呼出し側からparserを受け取るhelperの断片であり、単独起動する`main`は含まない。`Parser<T>`を再定義せず、標準のparser型を使う。CST用の入口`std.parse.cst.run_with_cst`へparser・入力・設定の3引数を渡し、設定はopaqueな`RunConfig`の値を生成する`std.parse.run_config.default`から得る。

```reml
use builtin.std.parse.cst as Cst
use builtin.std.parse.run_config as Config
use builtin.std.text.pretty as Pretty

fn format_with_cst<T>(parser: Parser<T>, input: string) -> string {
  let result = Cst.run_with_cst(parser, input, Config.default())
  match result.value with
  | Some(output) -> {
      let printer = Pretty.cst_printer()
      let doc = Pretty.cst_doc(printer, output.cst)
      Pretty.render(doc, 80)
    }
  | Option.None -> ""
}
```


`Some(output)`では、`output.cst`を`Doc`へ変換して描画する。元のtriviaとtokenの文字列を順に出力する経路であり、追加整形はこの例では行わない。`None`では空文字列を返し、解析診断をこのhelperの返値に含めない。

例の期待結果と、型検査・各engineで確認した範囲は実行台帳F306へ記録する。CSTの取得と保持、失敗時の診断の扱いは[`std.parse`](../parse/reference.md)の正本と対応付ける。

## 13. `std.text.doc`

この節では、文書モデル、コメントからの抽出、Markdown / HTMLへの描画、doctestの方針を扱う。役割の分担は§13.2、型と操作は[§13.3](#133-型と-api)、doctestの条件は[§13.4](#134-doctest-policy)、使い方は[§13.5](#135-例)で確認する。

### 13.1 仕様メタデータ

| 項目 | 内容 |
| --- | --- |
| ステータス | 正式仕様 |
| 正準名 | `std.text.doc` |
| 効果タグ | `@pure`, `effect {mem}`, `effect {io}`, `effect {audit}` |
| 契約参照モジュール | `std.text`, `std.tools.test`, `std.errors.diagnostic`, `std.system.audit` |
| 相互参照 | [`std.text`](reference.md), [`std.system`](../system/reference.md), [抽出と描画の例](../../../tests/examples/practical/std_text_doc/basic_generate_ok.reml) |

「正式仕様」は文書の区分であり、個々の操作の提供や全targetでの検証完了を示さない。`@pure` / `effect {mem}` / `effect {io}` / `effect {audit}`のタグは、抽出・描画・doctestそれぞれの操作条件と対応付ける。契約参照モジュールの列挙と、利用者のimport、実行helperの担当、診断や監査の送出も分けて読む。

### 13.2 位置付け

`std.text.doc`は、文書モデル、コメントからの抽出、文書の出力、doctestの方針を扱う正本である。`std.text`の基本型を利用し、文書モデルと検証ポリシーは本節で定める。

| 関心 | 正本・担当 |
| --- | --- |
| 文書モデル・抽出・描画・doctestの方針 | 本節。型と操作は§13.3、doctestの結果モデルは§13.4を参照する |
| doctest実行helper・実行ランナー | `std.tools.test`（[`std.tools`](../tools/reference.md)） |
| 失敗の診断モデルと提示 | `std.errors.diagnostic`（[`std.errors`](../errors/reference.md)）と、表示・transportの`std.system.diagnostics`（[`std.system`](../system/reference.md)） |
| 失敗や実行ログの監査 | `std.system.audit`（[`std.system`](../system/reference.md)） |

文書を抽出・描画する処理、抽出したcode片を実行する処理、結果を診断や監査へ渡す処理は、それぞれの担当に従う。内部helperの存在だけで、実行ランナーとの接続や外部への送出まで確認済みとは扱わない。

### 13.3 型と API

次は、文書の項目・ページ・失敗の形と、抽出・描画・doctestのAPI宣言断片である。

```reml
pub type DocItem = {
  name: string,
  summary: string,
  body: string,
  examples: List<string>,
}

pub type DocPage = { items: List<DocItem> }

pub type DocError = { kind: DocErrorKind, message: string }

pub enum DocErrorKind =
  | ParseFailed
  | RenderFailed
  | DoctestFailed

fn extract(source: string) -> Result<DocPage, DocError>
fn render_markdown(page: DocPage) -> string
fn render_html(page: DocPage) -> string
fn run_doctest(page: DocPage) -> Result<(), DocError>
```

| 型 | 保持する情報 |
| --- | --- |
| `DocItem` | `name`、`summary`、`body`と、`examples: List<string>` |
| `DocPage` | `items: List<DocItem>`で構成するページ |
| `DocError` | `kind`と`message` |
| `DocErrorKind` | `ParseFailed`、`RenderFailed`、`DoctestFailed`の3分類 |

| 操作 | 結果 |
| --- | --- |
| `extract` | sourceから文書を抽出し、`Result<DocPage, DocError>`を返す |
| `render_markdown` | ページをMarkdownの`string`へ描画する |
| `render_html` | ページをHTMLの`string`へ描画する |
| `run_doctest` | ページのdoctestについて、`Result<(), DocError>`を返す |

`DocPage`は、項目のlistと各文字列を持つ公開recordの構造である。描画APIはページを借用し、独立したowned文字列を返す。公開recordと借用・独立した返値の説明は、前半の[文書描画の契約](#識別子文字文字位置文書描画)とも対応付ける。

描画の2関数は、署名上は`Result`ではなく`string`を直接返す。`DocErrorKind`に`RenderFailed`があることだけから、これらの署名や失敗の返し方を変更しない。抽出・描画・検証の失敗がどの経路で観測されるかは、下のF307で照合する。

### 13.4 Doctest policy

失敗値、診断、監査ログ、実行ランナーの責務を分けて定める。

| 対象 | 方針 |
| --- | --- |
| doctestの失敗値 | 返す`DocError`の`kind`を`DocErrorKind::DoctestFailed`とする |
| diagnostic code | `doc.doctest.failed`を用いる |
| doctest実行ログ | `AuditEvent::DocTest`として監査へ記録する |
| 結果の区別 | 抽出したcode片の実行結果を、render失敗・parse失敗とは別種別で保持する |
| 実行ランナー | `std.tools.test`側に置く。本節は方針と結果モデルの正本とする |

**文書の所有・失敗・実行と送出の照合（F105・F267・F290・F296・F307）:** 公開recordと失敗の3分類、4署名の引数・返値、実行ランナーとの接続、診断情報と実際の監査記録は、実行台帳F307で追跡する。Rust最小helperのマーカー検査や内部バッファへの記録を、一般のcode片の実行・外部sinkへの送出と同一視しない。型検査、一部の実行証拠、nativeの所有・解放も経路ごとに確認し、未記載の実行条件・上限・失敗型や監査の抑止条件を、ここでは選択しない。

**提供状況（2026-12-02）。** 公開LLVM AOTの `run_doctest` は、抽出したコード片の `doctest:fail` マーカーを検査する。有効な例と構文誤りのある例を渡すと、どちらもコード片を実行せず成功を返した。実行ログはruntimeの内部バッファに入り、公開CLIの結果には現れなかった。 公開入口での確認

### 13.5 例

この例は、文書化するソースを文字列として渡し、`/// add`の説明を抽出してMarkdownへ描画する。入力中の関数本体と波括弧を文字列の内容として保持するため、raw文字列を使う。改行はraw文字列の中にそのまま記述する。

```reml
use builtin.std.text.doc as Doc

fn main() -> string {
  let source = r"/// add
fn add(a: int, b: int) -> int { a + b }"
  match Doc.extract(source) with
  | Ok(page) -> Doc.render_markdown(page)
  | Err(_) -> "doc:error"
}
```

`Ok(page)`では描画した文書の`string`を返し、`Err(_)`では`"doc:error"`を返す。ここで示すのは文書の抽出と描画であり、入力中の`add`関数やdoctestの実行は別の操作である。

Markdownの詳細な書式・末尾改行と、各engineで確認した範囲は実行台帳F307へ記録する。Rust helperの出力や過去のstdoutを、そのまま全engineの実行結果とは扱わない。

<a name="3-互換注記"></a>

## 互換と移行

旧`2-3-core-text-unicode.md`の`Text`中心の説明は、本章の基礎面へ再編した履歴として読む。

文字列の型名は `string`。旧名 `Str` は組み込み型を指さない。`String` と `Text` は利用者宣言で定義された場合に解決する。解決規則は[A.1](../../../spec/values/values-and-types.md#a1-プリミティブ基本型)を参照する。

型名の`String` / `Text`と、例で`use std.text as Text`のように付けるmodule aliasは別の文脈である。module aliasの綴りが同じでも、廃止した組込み文字列型名を提供する宣言にはならない。

`regex` / `template` / `pretty` / `doc`は旧高度text系列の名前ではなく、本章後半の`std.text.*`節として案内する。旧`Core.*`のnamespace互換経路は5.0.0の旧API終了に従って履歴として扱い、旧型名の受理や現在の再exportを復活させる説明にはしない。

diagnosticsやauditへ渡すためのtext helperはtextに残す。基本モデル、report / transport、監査命名の制度は`std.errors.diagnostic` / `std.system.diagnostics` / `std.system.audit`へ委ねる。CST / parser metadataの正本は`std.parse.cst`とし、本章はそのテキスト化・整形を担う。責務の読み分けは§1も参照する。
