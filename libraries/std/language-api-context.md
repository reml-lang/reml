# 言語機能から参照する標準 API と実行契約

文字・パーサー・DSL・ポインタの補足を収録します。各 API の正準署名と最新の提供条件は対応する標準ライブラリの章に従います。

| 調べたいこと | 参照先 |
| --- | --- |
| バイト、スカラ値、書記素の位置と切り出し | [文字列と位置の扱い](#文字列と位置の扱い) |
| 入力、字句解析、診断表示の位置単位 | [パーサーと診断の接続](#パーサーと診断の接続) |
| Unicode データの更新や旧設計との対応 | [文字処理の実装と照合記録](#文字処理の実装と照合記録) |
| DSL の構築、安全条件、公開情報 | [DSL の構築と公開](#dsl-の構築と公開) |
| OS の直アクセス、ポインタ、所有権 | [OS API の効果と原始ポインタ](#os-api-の効果と原始ポインタ) |

## 文字列と位置の扱い

### インデクシングと反復処理

長さと位置の単位に加え、返値の型と範囲外の扱いを確認します。

公開契約には、次の入口があります。

モジュール名を含めて読むことで、同じ「文字数」や「位置」に異なる単位を当てはめることを避けます。

| 単位 | 長さ・走査の入口 | 読み方 |
| --- | --- | --- |
| UTF-8 バイト | `std.text::byte_len`、`std.text::as_bytes` | 前者はバイト数、後者は `bytes` を返します。`bytes` への変換を文字のイテレータと同一視しません |
| Unicode スカラ値 | `std.text.string::char_len`、`char_at`、`std.text.unicode::chars` | 順にスカラ値数、指定位置の `char`、`Iter<char>` です。位置は0始まりです |
| 拡張書記素クラスタ | `std.text.unicode::graphemes`、`std.text.unicode.grapheme::graphemes` | 前者は各クラスタを `string` として返す `Iter<string>`、後者は `GraphemeSeq` です。絵文字列や結合文字列を境界規則に従ってまとめます |

`char_at` の範囲外は、[std.textの scalar index 契約](text/reference.md#52-stdtextstring-の-scalar-index-契約)に従う実行失敗です。

値を走査して位置へ到達する処理や、境界のインデックスを作る処理にはコストがかかります。

本章の `get_char_at` の設計は先頭からの走査と任意のインデックスキャッシュを想定しており、数値位置を使うことだけで O(1) のアクセスを保証するものではありません。

`bytes`、`codepoints`、`get_byte`、`get_char_at`、`get_grapheme_at` といった本章の略記は、操作の意図を示すものとして読み、公開 callable の名前・返値は [`std.text`](text/reference.md) で確認してください。

書記素を扱う API でも、返値がすべて名目的な `Grapheme` 型になるわけではありません。

[標準 API シグネチャ リファレンス](#7-標準-api-シグネチャ-リファレンス-standard-api-reference)の一覧と公開入口の対応は F105 で照合します。

### スライス操作

[std.textのスカラ値の範囲契約](text/reference.md#52-stdtextstring-の-scalar-index-契約)をもとに、切り出す値と位置の単位から操作を選びます。

切出しでは、範囲の単位、保持する境界、戻り値を確認します。

スカラ値の境界を守ることと、書記素クラスタの境界を守ることは異なります。たとえば `e` と `U+0301` の間はスカラ値の境界ですが、1つのクラスタの内部です。

切り出し関数は0始まりの位置を使います。終点を指定する範囲は半開です。

| 公開操作 | 位置単位と戻り値 | 無効な位置の扱い |
| --- | --- | --- |
| `std.text.slice_by_byte` / `slice_from_byte` | UTF-8 のバイト位置。範囲は `Utf8ByteRange`、開始位置は `uint`。返値は `Result<string, TextPositionError>` | スカラ値の途中、始点と終点の逆転、範囲外は `Err` で区別する |
| `std.text.string.slice_by_scalar` / `slice_from_scalar` | スカラ値位置から `string` | 範囲外では実行失敗 |
| `std.text.unicode.grapheme.slice_by_grapheme` | 拡張書記素クラスタ位置から `Result<string, UnicodeError>` | 範囲外では `InvalidRange` |
| `std.text.bytes.slice_by_byte` | 任意のバイト位置から `Result<bytes, UnicodeError>` | 範囲外では `InvalidRange` |

`string` をバイト位置で切り出す場合は、有効なUTF-8の境界で切ります。UTF-8の途中を含む元のバイト列が必要な場合は `std.text.utf8.encode` と `std.text.bytes.slice_by_byte` を使います。戻り値は入力の寿命から独立します。バッファ共有の設計は実行台帳 F106で追跡します。 [境界・失敗・移行の仕様](text/reference.md#52-stdtextstring-の-scalar-index-契約)

## パーサーと診断の接続

### `std.parse` との連携規約

次の3項目は、入力位置の更新、幅の計算、ハイライトの描画という責務を順に示します。

DSLのパーサーや診断描画でも、次の責務を共有します。

1. **位置とキャッシュの整合。** 入力を進める処理は、バイト位置、行・列、保持している境界インデックスを整合させて更新しなければなりません。

   [`std.parse` の `Input`](parse/reference.md#6-入力モデルとスパン)は、パーサーが生成する入力ビューです。フィールドは非公開で、コードポイントや書記素のインデックスのキャッシュは任意です。`GraphemeIndex` や `advance_grapheme()` は、この更新処理を説明する設計上の呼称です。

   既存のキャッシュを再利用し、更新のたびに先頭から書記素を取得し直す実装は避けます。生成元ごとの列の単位と、分割して入力を進めた場合の整合はF11で確認します。
2. **表示幅計算の標準化。** `Span` の範囲を描画するときは、書記素境界で切り出した `string` に、`std.text` の `display_width` 契約を適用します。

   行頭からの空白と下線の長さは、必要な部分の累積幅から求めます。独自の幅計算アルゴリズムを複製してはいけません。

   タブの展開も同じ設定を使い、幅の規則を更新する際は本文と下線の両方へ反映します。
3. **`Diagnostic.pretty` の要件。** ハイライトは、上の共通の幅計算から再描画します。

   位置を転送するためのUTF-16やバイト列を、そのまま画面の幅として扱いません。`Diagnostic.pretty` はここでの診断描画の呼称であり、公開 callable の名前や提供状態とは分けて確認します。

**描画の照合（F107）:** 2026-10-31に確認したCLI JSONには、バイト列番号とは別に、書記素数から作ったハイライト情報があります。同日に選定したhuman出力は位置のラベルを表示しましたが、ソースの抜粋と下線は表示しませんでした。

共通幅の利用、タブ、幅2の文字やZWJ列、公開される描画入口との対応はF107へ引き継ぎます。

この照合は、全ての診断描画が既に同じ位置に揃うという検証ではありません。

<a name="g-パーサー拡張型の設計想定"></a>

### パーサー拡張型の設計想定

成功値と公開型は[std.parse §5](parse/reference.md#5-主要型)、callbackによる変換は[§8.1.7](parse/reference.md#817-lookahead反復map文字除外-api)、枝を選ぶ条件は[§8.2](parse/reference.md#82-消費コミットの意味論)で確認する。型の宣言と失敗時の制御を読み分ける。

パーサーコンビネータの型では、解析に成功した値の型を`Parser<T>`の`T`として表す。

型から「どの入力を消費するか」「いつ別の枝を試すか」まで一度に判断するのではなく、成功値の型と、入力・失敗・回復の契約を分けて読む。

現行の公開型・APIの正本は[`std.parse`](parse/reference.md)である。

次は、[`std.parse`](parse/reference.md) §8.1に記載された型の関係を示す**宣言署名の抜粋**である。

本体を省略しており、このまま実行するプログラムではない。

```reml
type Parser<T>

fn map<A, B>(p: Parser<A>, f: fn(A) -> B) -> Parser<B>
fn or<A>(p: Parser<A>, q: Parser<A>) -> Parser<A>
```

| 対象 | 型から分かることと、別に確認する条件 |
| --- | --- |
| `Parser<T>` | 成功値の型がTである。公開型は抽象型として扱い、内部状態を受け取る関数型との同一性を要求しない。 |
| `map` | Aの成功値をcallbackでBへ変換し、`Parser<B>`を返す。失敗を通常のB値へ変える操作ではなく、callbackや所有権の詳細は[`std.parse`](parse/reference.md) §8.1.7に従う。 |
| `or` | 二つの枝は同じ成功値型Aを持つ。左が`consumed=false`かつ`committed=false`の空失敗のときだけ右を試す。左が失敗すれば常に右を実行するという意味ではない。 |

以前の`type Parser<T> = fn(&write State) -> Reply<T>`は、状態を渡す実装の考え方を示すモデルだった。

現在の公開Parserのalias定義としては使わない。

Rust内部には`ParseState`を受け取るcallableを保持する実装があるが、公開型・native carrier・入力の借用条件をそのRust表現と同一視しない。

この節の`or`は、[`std.parse`](parse/reference.md) §8.3.1と[portable parseの確定済み判断](parse/decisions/p50-parse-portable-std-multi-layer-gap-001-architecture-decision.md)にある正準operation `std.parse.or`を指す。

旧説明の`or_else`をこの名前へ同期した。

旧名の互換alias・移行と公開経路の照合は実行台帳F82へ残し、ここで新しいaliasや廃止を決めない。

`parser.*`互換面は[`std.parse`](parse/reference.md) §8.3.1を参照する。

`Reply<T>`の成功・失敗、`Input`、消費・commit・cutは[std.parse §5〜§8](parse/reference.md#5-主要型)、streamingの入力供給・継続・feederは同章[§12 `std.parse.stream`](parse/reference.md#12-stdparsestream)で扱う。

この節の型の説明から、すべての失敗が自動で回復することや、ユーザー拡張がcompilerの任意の内部状態へ触れられることを導かない。

---

### パーサー向け `Lex` ヘルパ

公開入口を探すときは、[`std.parse`](parse/reference.md)と、下表に示す個別契約を読み合わせます。

本章の旧 `Lex.*` 表記は、Unicodeを利用する字句処理の説明として読み、公開入口は `std.parse` の契約で確認します。

分類には静的なUnicodeデータを使う設計を維持しますが、任意のプロパティ名や全engineの提供を保証するものではありません。

| 旧表記・処理の目的 | 現行の公開入口と返値 | 条件・境界 |
| --- | --- | --- |
| `Lex.grapheme()` | `std.parse::grapheme() -> Parser<string>` | 先頭の拡張書記素クラスタを1件消費し、独立所有の `string` を返す。`Parser<Grapheme>` ではない |
| `Lex.char_where(pred)` | `std.parse::char_where(pred)` / `satisfy(pred)`、`Parser<char>` | 述語を満たすスカラ値1個を消費して返す。`satisfy` の述語・失敗契約は[`std.parse`](parse/reference.md) §8.1.9 |
| `Lex.unicode_category(cat)` / `unicode_script(name)` / `unicode_property(name)` | 同じ関数名を持つ `std.parse` の入口、`Parser<char>` | 受理する名前と範囲データは[`std.parse`](parse/reference.md) §8.1.11を参照。未知名や不一致を任意のASCII近似へ置き換えない |
| `Lex.identifier(profile)` | `std.parse::identifier() -> Parser<string>` | プロファイルは `RunConfig` の `IdentifierProfile` で指定する。関数の引数へ渡さない |
| `Lex.whitespace()` | `std.parse::whitespace() -> Parser<()>` | 既定ではUnicode White_Spaceを1文字以上消費。`ascii-compat`、0文字を許す別API、streamingの条件は[`std.parse`](parse/reference.md) §8.1.12を参照 |
| `Lex.linebreak()` | [文字列の操作とAPI](../../spec/values/text-and-unicode.md#4-文字列の操作とapi-str-operations--apis)とF108で公開契約を照合中 | UAX #14の改行候補を、LF/CRLFを消費する `std.parse::line_ending()` と同一視しない |

**公開境界の照合（F105・F108）:** `Lex` という名前のモジュールがそのまま公開されると仮定せず、署名、Unicodeデータ、所有権、失敗とengineの対応をAPI別に確認します。

2026-10-31の補助MIR実行では、書記素・分類・述語の選定例を実行できましたが、観測用planへ変換できず停止した入口もありました。

`std.text` と連携する分類データの版や、[標準 API シグネチャ リファレンス](#7-標準-api-シグネチャ-リファレンス-standard-api-reference)の旧署名との同期もF105へ引き継ぎます。

---

## 文字処理の実装と照合記録

<a name="6-パフォーマンスと実装ガイドライン-performance--implementation"></a>

### パフォーマンスと実装ガイドライン (Performance & Implementation)

最適化の設計と、最適化後も保つ契約を分けて確認します。

この節は、`runtime` の実装で性能と正確性を両立させるための指針です。

最適化の設計、公開APIの意味、現在確認できる実装を分けて読みます。

最適化を採用しても、[内部表現と等価性・順序](../../spec/values/text-and-unicode.md#3-内部表現と等価性順序-representation-equality--ordering)〜[パーサーコンビネーター・エラー処理との連携](../../spec/source/source-text.md#5-パーサーコンビネーターエラー処理との連携-parser-integration--error-reporting)の比較・境界・所有権・位置・幅の契約は保ちます。

#### メモリとパフォーマンス最適化

UTF-8と共有の設計前提、表の4項目、キャッシュ契約、実装注記の順に読みます。

本章の設計は、UTF-8、参照カウントによる共有（RC）、必要になった時点でコピーする方式（COW）を前提とします。

内部のRustヘルパー、公開値の所有者、各実行方式のABIが、すべて同じメモリ配置やコピー経路を使うという意味ではありません。

| 項目 | 設計・推奨事項 | 公開契約との境界 |
| --- | --- | --- |
| UTF-8 / COW / RC | 有効なUTF-8と所有権を保ちながら、共有と必要時のコピーを使う | `string` / `bytes`、借用と独立所有、所有者の解放後の有効性は各APIに従う |
| 小文字列最適化（SSO） | 24〜31バイト程度の短い文字列をインラインに保持し、ヒープ確保を避ける実装を推奨する | 数値はUTF-8のバイト数。全環境での閾値、固定レイアウト、実装済みという保証ではない |
| 境界インデックス | 初回に境界表を遅延構築し、ビュー間で参照共有して再走査を減らす設計とする | スカラ値・書記素のどちらを索引にするか、公開されるcacheと所有権を区別する |
| 境界API | `slice_by_scalar` / `slice_by_grapheme` は各境界を保ち、`std.text.bytes.slice_by_byte` は任意のバイト範囲を保持する | [文字列の操作とAPI](../../spec/values/text-and-unicode.md#4-文字列の操作とapi-str-operations--apis)の戻り値と各APIの境界条件に従う |

キャッシュの意味と再構築条件は [std.text §4.2](text/reference.md#42-graphemeseq-の-index-cache--stats-契約)に従います。

入力の世代や分割データ・cache policyの版が変わった場合は、古い境界を再利用せず、該当キャッシュを無効化して再計算します。

キャッシュの命中は、文字列本体のコピーやクラスタ列の再構築がすべて無くなることを意味しません。

**最適化の照合（F106・F111）:** 2026-10-31に選定したRust実装では、`string` ヘルパーは `Cow<str>`、所有文字列ヘルパーはRustの `String` を保持します。

`GraphemeSeq` はオフセット列を `Arc` で共有しますが、クラスタ文字列は独立所有へ再構築します。

本章のSSO・遅延構築・共有方針、[`std.text`](text/reference.md)の索引単位と世代、公開値の所有権との対応は実行台帳 F111で追跡します。

割当て数・コピー量・処理時間の測定を実施済みとはしていません。

#### 仕様準拠とテスト

採用版の記録、検査の種類、既存資産がカバーする範囲の順に確認します。

採用するUnicodeデータの版は、処理ごとに管理します。

`Unicode 15.1 / ICU 74（またはその後継）` という本章の旧基準だけで、現在のすべての処理を説明することはできません。

現行の固定値は [std.textのcomponent別Unicode data](text/reference.md#52-component別unicode-data)が定めます。たとえば、書記素分割は16.0.0、正規化は17.0.0、表示幅は15.1.0を使います。これらの版が異なること自体をエラーとはしません。

更新記録には、少なくとも次を分けて残します。

| 処理 | 記録する情報 |
| --- | --- |
| 書記素分割 | 分割データ、`unicode-segmentation`、境界キャッシュの版 |
| 正規化 | `unicode-normalization` と正規化データの版 |
| 大小文字変換・Case Folding | UCDの版、大小文字変換とCase Foldingに使う規則 |
| 表示幅 | East Asian Width等のデータ、`unicode-width`、補正表の版と曖昧幅の方針 |
| 正規表現の文字クラス | `regex` / `regex-syntax` とUnicodeクラスデータの版 |

パーサーや識別子の分類に使うデータ・プロファイルは、[パーサーコンビネーター・エラー処理との連携](../../spec/source/source-text.md#5-パーサーコンビネーターエラー処理との連携-parser-integration--error-reporting)、[`std.parse`](parse/reference.md)の各契約とも照合します。

依存ライブラリの版番号、Unicodeデータの版、ICU / ICU4Xの提供物は、それぞれ別に確認します。

テストでは、次の3種類を区別します。

| 検査 | 確認する内容 | 結果の読み方 |
| --- | --- | --- |
| 規格への適合検査 | 採用した版・規則のテストベクタと結果が一致すること | [UAX #15](https://www.unicode.org/reports/tr15/tr15-54.html#Conformance)の正規化適合検査や、[UAX #29](https://www.unicode.org/reports/tr29/tr29-43.html#Testing)の分割テストを使う。分割テストは全入力を網羅するものではない |
| 他実装との照合 | 同じ版・プロファイル・対象の操作で結果を比較すること | `ugrapheme` やICU4X segmenterは分割の比較先候補。分割結果の一致だけで `display_width` まで検証したとはしない |
| confusable警告の評価 | 正当な入力を誤って警告する割合 | CIで誤検知率2%未満を維持する目標。対象入力・期待分類・分母・設定はF110で確定する |

旧説明は、APIの照合テストにも「誤検知率2%未満」という値を挙げていました。この照合側の指標・分母とconfusable警告との適用関係は、実行台帳 F110で確認します。

その数値を、規格と異なる結果を2%近く許容する基準として流用しません。

定期的な照合とCIでの確認は、対象データ、実行件数、除外、結果を伴う記録として残します。

**検査資産の照合（F110）:** 現在の公開テストデータは [tests/data/unicode](../../tests/data/unicode/README.md)、更新履歴は Unicodeデータ更新ログにあります。

書記素分割は16.0.0の `GraphemeBreakTest`、正規化は17.0.0の `NormalizationTest`、完全なCase Foldingは17.0.0の `CaseFolding` で適合を検査します。

Rustの分割・正規化適合テストは `unicode_full` が無い場合には無視されます。

幅データの生成由来とCIへの接続はF110で追跡します。

テスト定義や比較先の名前があるだけで、定期実行や全実行方式の適合が確認済みとは扱いません。

#### バージョン管理と更新手順

更新作業では、採用する版だけでなく、検証と利用者向け説明の更新も記録します。

Unicodeデータや依存ライブラリを更新するときは、次の順序で変更範囲と検証記録を揃えます。

新しい版の採用と、既存の固定版を説明し直す編集を分けます。

1. **更新対象を決める。** componentごとに旧版・新版・プロファイルを特定し、Unicode Consortiumの公表資料と、使用するICU等のリリースノートをレビューします。版が変わることによる結果の差を確認します。
2. **性能とサイズを比較する。** 入力条件、比較する実装・実行方式、キャッシュの初回と再利用を明示し、性能とバイナリサイズの測定を記録します。

   更新時は採用版、出典と検査結果を記録し、[試験データの一覧](../../tests/data/unicode/README.md)と照合します。未実施の測定結果を埋めません。
3. **検査データを揃える。** 採用版のconformanceデータとプロジェクト固有の回帰データを維持します。

   現在の公開データは `tests/data/unicode/` にあり、出典・版・ハッシュ・生成由来を記録します。旧保存先案の `docs/guides/tests/unicode/` との役割分担はF110で確認します。
4. **キャッシュと期待結果を更新する。** 分割・cache policyの変更では境界キャッシュを無効化します。

   他のcomponentの変更も、該当するgolden、V07境界fixture、関連書籍の版記述へ反映し、再検証します。結果を変えたまま版や対応関係を記録しない変更は認めません。
5. **警告の指標を確認する。** confusable検査はF110で確定する対象と分母に基づき、CIで誤検知率2%未満を維持します。

   必要に応じて禁止リストを更新し、規格への適合検査の結果とは別に記録します。
6. **利用者向けの説明を同期する。** 本章、[`std.text`](text/reference.md)、[`std.parse`](parse/reference.md)、[`std.system`](system/reference.md)など、影響する契約の版番号・更新日を変更し、リリースノートへ互換性の注意点を記載します。

   API、データ、実行方式のどこが変わったかが分かるようにします。

2026-10-31の改稿ではUnicodeデータや依存版を更新していません。

実装・検査の未確認範囲をF110/F111へ引き継ぎ、更新済みの記録や測定結果を新たに作ったものではありません。

---

<a name="7-標準-api-シグネチャ-リファレンス-standard-api-reference"></a>

<a name="標準-api-シグネチャ-リファレンス-standard-api-reference"></a>

### 文字列 API の旧表記と参照先

文字列の操作は、扱う単位に応じて次の公開契約を参照します。完全な署名、効果、失敗、実行可能な範囲は、それぞれの契約に従います。

| 操作 | 参照先 |
| --- | --- |
| 文字列とバイト列の変換、バイト位置での切り出し | [基礎文字列とバイト列](text/reference.md#21-基礎文字列builderbytes変換の正準署名)、[UTF-8 と範囲変換](text/reference.md#8-エンコーディング境界-api) |
| スカラ値の位置での切り出し、スカラ値や書記素の反復 | [スカラ値の位置](text/reference.md#52-stdtextstring-の-scalar-index-契約)、[反復・分割の公開契約](text/reference.md#53-ordinary-text-の反復分割変換契約)、[書記素列の型](text/reference.md#4-unicode-型と基本契約) |
| 正規化、ケース変換、比較、識別子の準備 | [正規化・ケース変換・幅調整](text/reference.md#5-正規化ケース変換幅調整) |
| リテラル検索、正準等価検索、置換 | [検索と置換](text/reference.md#6-検索置換ビルダー) |

`LocaleId`、`UnicodeError`、`GraphemeSeq` の生成・投影・所有権は[Unicode の型契約](text/reference.md#4-unicode-型と基本契約)に従います。Rust 内部の借用表現とソース上の署名を照合する場合は実行台帳F293を参照してください。

以前の `UnicodeApi` / `UnicodeApiPlanned` は、機能を一つのrecordへまとめた設計表記でした。その型名やfield名が、そのまま公開されることを示す宣言ではありません。

旧項目との対応は次のとおりです。

公開入口を確定できない項目も削除せず、F105/F106へ引き継ぎます。

| 旧項目 | 現行契約との対応・照合先 |
| --- | --- |
| `string(bytes, bool)` | UTF-8の検証・生成は `std.text.bytes::decode_utf8` 等の `Result<string, UnicodeError>` を参照。旧 `validate_utf8 = true` の既定や検証省略フラグ、`Utf8Error` との対応はF105。無効なUTF-8を `string` として返す規則にはしない |
| `to_string(Iterator<char>)` | 収集・構築は[`std.text`](text/reference.md)のcollector / builder契約を確認。旧 `Iterator` / 裸の `string` という署名だけから、現行入口・失敗・効果を推定しない（F105） |
| `byte_len` / `char_len` / `grapheme_len` | バイト数は基礎の `byte_len`、スカラ値数は `string::char_len`。書記素数は `GraphemeSeq` の `len` 等の契約と照合し、旧 `grapheme_len` の公開名はF105で確認する |
| `bytes` / `codepoints` / `graphemes` | `as_bytes` は `bytes`、`unicode::chars` は `Iter<char>`。書記素の反復と列の取得は[反復・分割の公開契約](text/reference.md#53-ordinary-text-の反復分割変換契約)を参照。すべてを `Iterator<Grapheme>` や同一の列型へ揃えない |
| `slice_bytes` / `slice_codepoints` / `slice_graphemes` | [文字列の操作とAPI](../../spec/values/text-and-unicode.md#4-文字列の操作とapi-str-operations--apis)の `std.text.bytes.slice_by_byte`、`std.text.string.slice_by_scalar`、`std.text.unicode.grapheme.slice_by_grapheme` を使う |
| `segment_graphemes` | 公開sourceの正準入口は `unicode.grapheme::graphemes -> GraphemeSeq`。Rustの `segment_graphemes` が使う `Result` を、名前だけで同じ公開署名へ転写しない |
| `segment_words` / `segment_sentences` | [`std.text`](text/reference.md)では正式APIとして扱う。Rustの実装と、sourceの公開名・`Iter<string>`・分割要素の意味・engine対応はF105で照合中 |
| `scalar_from_u32` / `scalar_to_string` | [`std.text`](text/reference.md)の `Scalar` の操作を参照。Rustの `Scalar::from_u32` / `to_string` と、公開sourceの型・生成入口は同じ保証ではない（F105） |
| `normalize_nfc` / `normalize_nfd` / `normalize_nfkc` / `normalize_nfkd` | 正準入口は [`normalize`](text/reference.md#5-正規化ケース変換幅調整)。形式は `NormalizationForm::Nfc` / `Nfd` / `Nfkc` / `Nfkd`。旧名が自動的な公開aliasとして残るとは扱わない |
| `to_lower` / `to_upper` / `to_casefold` | locale付き大小変換の署名は[`std.text`](text/reference.md)にあり、提供境界はF105。localeなし `string::to_lowercase` / `to_uppercase` と区別する。`to_casefold` はlocale引数を取らず、完全な Default Case Folding と `Result` の契約に従う |
| `prepare_identifier` / `prepare_identifier_with_locale` | 前者の公開署名は[識別子の準備](text/reference.md#5-正規化ケース変換幅調整)を参照。locale付きRustヘルパーの `Option<&LocaleId>` と、旧recordのlocale必須引数を同じ公開契約へまとめない（F105） |
| `width_map` / `width_map_with_stats` | [`std.text`](text/reference.md)の幅変換の意味・型と、Rustの結果/統計を参照し、公開sourceの入口・`WidthMode` / `WidthMapStats`・engine対応はF105で確認する。表示幅を数える操作とは別 |
| `find` / `find_grapheme` / `replace` | `find` / `replace` は[基礎の検索と置換](text/reference.md#6-検索置換ビルダー)を参照。`find_grapheme` の書記素位置や `TextPattern` の範囲は[`std.text`](text/reference.md)へ照合する。すべてをUnicodeサブモジュールのcallableと仮定しない（F105） |
| `unicode_error_to_parse_error` / `unicode_error_to_diagnostic` | 本章の[パフォーマンスと実装ガイドライン](#6-パフォーマンスと実装ガイドライン-performance--implementation)の署名と診断接続を参照。後者の参照返値は `GuardDiagnostic` であり、旧 `Diagnostic` 表記・Rust内部の借用・公開source/engineとの対応をF105で照合する |

旧 `UnicodeApiPlanned` の `eq_bytes` / `eq_codepoint` は、[元の列を比較する公開操作](text/reference.md#5-正規化ケース変換幅調整)に対応します。

core `Collator` の旧 `create(locale)` / `compare(self, a, b)` は計画上の操作を示します。

公式packageの照合は [`official.locale`](../plugins/locale/reference.md)が所有する別契約で、解決・検証済みartifactがある場合だけ利用できます。

coreの計画型を、package条件なしの組込みAPIへ置き換えません。

#### API の実装ステータス概要

表の「今回の照合範囲」は、2026-10-31の署名・名前解決の照合記録を指します。現行の公開契約と、その記録が実証した範囲を分けて読みます。

契約上の区分、sourceでの公開、特定engineでの実行は別々に確認します。

「正式API」と書いてあることだけで、全engineが実装済みという意味にはしません。

| 対象 | 契約上の区分 | 今回の照合範囲・残る確認 |
| --- | --- | --- |
| 当時の署名の照合 | 2026-10-31 の検証記録 | 選定した21件の型付き呼出しを当時の処理系が受理した。現在の署名や提供条件は各契約で確認する |
| `normalize` / `to_casefold` / `replace` / UTF-8 decode | current、`Result` を保持 | 選定した補助MIRで値/`Err`を確認。すべての入力・失敗種別を網羅したものではない |
| `eq_bytes` / `eq_codepoint` / `eq_canonical` | 現行 | [内部表現と等価性・順序](../../spec/values/text-and-unicode.md#3-内部表現と等価性順序-representation-equality--ordering)の元の列の比較と正準等価性に従う |
| `find` / `prepare_identifier` / slice / display width | 公開契約あり | 静的受理とengine対応に差がある。F105/F106/F107の選定実行・未対応を参照する |
| word/sentence、locale付き大小変換、Scalar、幅変換、診断変換等 | [`std.text`](text/reference.md)の正式API区分と照合中 | Rustの存在と公開sourceを分ける。署名・名前・型・owner・失敗・実行方式の未確定部分はF105 |
| 旧案の境界 slice と core `Collator` | 計画上の操作・型 | 現在のスカラ値・書記素の切り出しや、公式パッケージの照合とは個別の契約を参照する |
| `official.locale` の照合 | official package | package artifactと対応targetの条件に従う。coreへ無条件のaliasを作らない |

**名前解決の照合（F112）:** 2026-10-31に使用した処理系では、修飾名を値として置くだけなら、未登録名も静的受理される例がありました。

名前を置けたことをAPIの公開確認へ代用せず、型付き呼出し・正準IDと照合します。

未登録の修飾値参照と、補助MIRでのfield access停止の扱いは実行台帳 F112へ引き継ぎます。

---

## DSL の構築と公開

<a name="21-opbuilder-dsl"></a>

### OpBuilder DSL

リテラルを並べる文法、builderの公開契約、実装との照合を順に読みます。

ここでは、旧token-table方式の `OpBuilder` に、優先度・結合規則・演算子の綴りをリテラルで登録する形を示します。呼出しの書式と、公開APIの型・検査・提供状態を分けて読みます。この一つの生成規則が、一般のmethod call全体を制限するものではありません。

```ebnf
OpBuilderLevelCall ::= Ident "." "level" "(" IntLiteral "," FixitySymbol "," SymbolList ")"
SymbolList         ::= "[" SymbolToken { "," SymbolToken } [","] "]"
SymbolToken        ::= StringLiteral

FixitySymbol       ::= ":prefix"
                     | ":postfix"
                     | ":infix_left"
                     | ":infix_right"
                     | ":infix_nonassoc"
                     | ":ternary"
```

`FixitySymbol` は本節の文法名です。同名の公開型を宣言する記号ではありません。6種類のリテラルは、前置、後置、左結合・右結合・非結合の二項演算子、三項演算子を表します。`SymbolList` はこの略記では1個以上の文字列リテラルです。

三項のtoken数、空の列、同じsnapshot内での優先度とfixityの衝突はAPIの検査対象です。現行の検査は三項を2個のtokenとして扱います。

通常のリテラル構文への接続はF66でも照合します。

constructorの正準入口は `std.parse.op.op_builder.new()` です。 [公開契約](parse/reference.md)

`OpBuilder` は不変のsnapshotであり、`level`は元のbuilderを変更せず新しいsnapshotを返します。結果を受け取らずに呼んでも、元のbuilderへ登録したことにはなりません。

`build`、入力parser、返却値と所有者の条件も[`std.parse`](parse/reference.md)に従います。

値を返す正準経路の `PrecedenceBuilder` は別のAPIです。現行のtyped callbackの安定範囲は `infixl` / `infixr` であり、上の6リテラルがあることだけでprefix/postfix/非結合/三項のtyped callbackも提供済みとはしません。

優先度の指定方法や計算した引数の扱いは、使うbuilderの契約で確認してください。

**契約と実装の照合（F115）。** 2026-10-31に選定したfrontendでは、同じ元builderから独立に分岐する2回の `level` が競合と診断され、派生snapshot内の競合は受理されました。

token列を変数で渡す場合の診断、`Fixity`型名の解決、fixity値の型付け・MIR表現にも差があります。

実行台帳 F115でsourceの型・宣言検査・provider/engineを対応付けます。

静的受理やRust内部のmutable helperを根拠に、公開snapshotの契約を変更しません。

---

<a name="b8-型付き実行グラフ"></a>

### 型付き実行グラフ

公開entryの条件は[DSL エントリーポイントの宣言](../../spec/boundaries/dsl.md#dsl-entry-declaration)、効果と公開情報の照合は[副作用（Effect）システムへの接続](../../spec/control/effects.md#c6-副作用effectシステムへの接続)と[DSL機能の公開と互換性検証](../../spec/boundaries/dsl.md#f-dsl機能の公開と互換性検証)を参照してください。

複数の処理を実行順付きで合成するときは、`std.concurrency.plan` の通常関数を使います。

グラフを構築する段階と、処理を実行する段階は分離します。

埋め込みDSLの設定や公開entryも、このグラフとは独立した値・契約として扱います。

| 値・契約 | 役割 |
| --- | --- |
| `ExecutionGraph<I, O>` | 入出力型、処理node、型付きport、data/order edge、潜在効果、Capability要求を保持する |
| `ExecutionPlan` | strategy・error・backpressure・schedulingなどの実行設定。グラフ本体には含めない |
| `PlanRunOptions` | `ExecutionPlan`と資源制約を実行時に渡すための設定 |
| `embedded_dsl` / embedding map | 親文書と埋め込み範囲、parser/LSP、位置変換を結び付ける |
| `pub` + `@dsl_export` | DSL entryの公開名・型・効果・Capabilityなどの公開契約を定める |

次の宣言は、値40を作るnodeと2を加えるnodeを接続します。

`Plan`は正準のmoduleパスへ付けたローカル名です。

```reml
use std.concurrency.plan as Plan

fn source() -> int = 40
fn sink(value: int) -> int = value + 2

@dsl_export(name: "pipeline")
pub fn pipeline() -> ExecutionGraph<(), int> =
  Plan.then_step(
    Plan.flow(source),
    sink,
  )
```

`pipeline()`は `ExecutionGraph<(), int>` を返す構築関数です。これを呼んだだけでsource/sinkを実行する意味ではありません。

実行は `Plan.run(graph, input, options)` へ入力と設定を渡して要求します。

実行設定の型は[std.concurrency §11](concurrency/reference.md#11-stdconcurrencytask-executionplan--dsl-orchestration)、型と効果の扱いは[1.2](../../spec/README.ja.md#値式型)を参照してください。

動的builderではnode/port handleを使って接続し、`validate`または`finish`で検証してから実行へ渡します。

data edgeは値の受渡し、order edgeは実行順の制約です。

未知port、型・方向の不一致、循環、別graphまたは古い世代のhandle、不正capacityは構造化診断で拒否します。

専用の未検証builderをexecutorへそのまま渡すことはできません。

[execution_graph.reml](../../tests/conformance/documents/spec/1-1-syntax/execution_graph.reml)は、この宣言に明示的な設定とmainを加えた確認用の例です。正常な逐次実行では40の出力をsinkへ渡し、42を返します。

設定record内の式と、設定値を先に束縛する形ではMIR実行に差があり、同じ設定値を記述した両入力を実装課題F38で追跡します。

先行束縛を言語上の必須条件にはしません。

旧 `conductor` 宣言、専用tail、`channels` / `execution` / `monitoring` section、`~>` は現行構文ではありません。

conductor宣言への主診断は全profile共通の `language.conductor.retired` であり、formatterは自動変換しません。

単独の `~>` などをlexerで拒否する場合との診断の違いはF15で扱います。

位置付き移行診断と手動移行規則は[移行ガイド](../../docs/guides/dsl/conductor-pattern.md)を参照してください。

<a name="b83-テンプレート-dsl-に向けた安全設計"></a>

### テンプレート DSL に向けた安全設計

テンプレートAPIの構造と返値は[std.text §11.3〜§11.7](text/reference.md#113-セグメント構造と抽象構文)、互換入口とpackageの境界は[§11.8](text/reference.md#118-officialtext-product境界)を参照してください。

- **テンプレートの構造と出力方針。** テンプレート構文を提供する際は、対応する実行経路を確認したうえで[std.text.template](text/reference.md#11-stdtexttemplate)の契約を活用することを推奨します。

  compile/render APIはsegment構造、filter registry、escape policyを扱います。

  大きな出力にはstreamingのrender経路があり、文字列へまとめる経路とは使い分けます。

  利用するだけで全入力・全targetの性能と安全性を保証するという意味にはしません。[^purpose-perf]
- **filterと権限。** Capabilityを要求するfilterは `register_secure`、純粋なfilterは `register_pure` の契約へ接続します。

  登録・renderの失敗は各APIの `Result` と `TemplateFilterError` / `TemplateError` で扱います。

  エスケープや文字列置換を、一律に副作用として分類しません。[^purpose-safe]
- **診断と監査。** 失敗を `to_diagnostic` で診断へ変換し、`std.system.audit`などへ渡す際は公開eventと秘匿規則に従います。

  LSP/CIで観測する情報はその診断・監査契約に基づきます。

  入力のcontext snapshotに個人情報が含まれる場合は、転送前にマスクします。

**実装注記。** templateのextension契約と、各実行経路の対応状態は区別します。

[`std.text`](text/reference.md) §11.8のproduct/compatibility境界、target packageとproviderを確認してください。

2026-10-30の補助MIR検証では `std.text.template.filter_registry.empty` が未対応でした。

検証した経路と結果は改稿台帳F08に記録しています。

[^purpose-perf]: [設計指針 §1.1「実用に耐える性能」](../../docs/reference/project/project-purpose.md#11-実用に耐える性能)は設計上の目標である。個別APIの計算量・上限・実行経路は、そのAPIの契約と検証範囲に従う。
[^purpose-safe]: [設計指針 §1.2「安全性の確保」](../../docs/reference/project/project-purpose.md#12-安全性の確保)は設計指針である。templateの具体的な失敗・権限・escape policyは[std.text §11](text/reference.md#11-stdtexttemplate)で確認する。

[^effects-syntax-poc-phase25]:
    旧「Phase 2-5」の位置付けは効果構文に関する注記に残る履歴である。現行の構文・静的意味・runtime契約の区分は[効果と Capability](../../spec/control/effects.md)、実装差の安定化作業はperform/handle/resume計画を参照する。

[^effects-sigma-poc-phase25]:
    `EFFECT-002 Step4`は効果構文に関する注記に残る作業識別子である。現在の `Σ_before` / `Σ_after` と `extensions.effects.sigma.*` / 監査記録の定義は[効果発生と潜在効果集合](../../spec/control/effects.md#effect_emission_and_latent_set)を参照する。旧識別子だけを独立した現行仕様の参照先にはしない。

### DSL の公開情報と成果物

公開型と効果の条件は[言語仕様書の DSL 公開契約](../../spec/boundaries/dsl.md)で確認します。マニフェストとの照合、不一致の診断、MIR・CLI・LSP に渡す公開情報は[`std.encode` の「DSL の公開情報と成果物」](encode/reference.md#dsl-の公開情報と成果物)にまとめています。

---

## OS API の効果と原始ポインタ

<a name="b4-stdplatform-直アクセス-api-の既定効果"></a>

### `std.platform` 直アクセス API の既定効果

先に既定の5タグ、推論・監査・Stageの条件を確認し、その後に型行モードと実装注記を読みます。モードの使用目的と正本の扱いは[コンパイラ内部での効果管理](../../spec/control/effects.md#f1-コンパイラ内部での効果管理)に従います。

OS直アクセス層の `std.platform` APIは、次の5タグを既定セットとして扱います。

これは一般のI/Oや高水準APIの効果を、すべてこの5タグへ置き換えるという規則ではありません。

* `native`
* `ffi`
* `syscall`
* `unsafe`
* `audit`

効果の推論、監査への出力、利用可否の判定を、次のように分けます。

| 対象 | 契約 |
| --- | --- |
| 呼出し側の潜在効果 | OS直アクセスAPIを経由する関数の効果推論へ、上の集合を加算します |
| 監査メタデータ | [std.platform §2.4](platform/reference.md#24-効果タグと監査キー)と同じ集合を出力し、高水準の `std.platform.system` facadeから呼ぶ場合も引き継ぎます |
| Stageの利用条件 | 初期Stageを `Experimental` とし、同じCapability IDについて `verify_capability_stage` で `StageRequirement::AtLeast(Experimental)` を検証します。満たさない場合は `effects.contract.stage_mismatch` を報告します |
| Stageの監査情報 | 少なくとも `effect.stage.required`、`effect.stage.actual`、`effect.capability` を記録します |

CapabilityのID・Stage・効果scopeの検証は [std.system](system/reference.md) §21〜§22に従います。

効果タグを付けることは、Capabilityの登録・grantやtargetの対応確認を代替しません。

API階層と旧facadeの型・可用性はF86、効果行・descriptor scope・監査への対応はF79/F87と分けて追跡します。

**型行モードの表記。** Phase 2-7の旧メモは `TArrow` への統合済みという段階説明と、`RunConfig.extensions["effects"].type_row_mode` のラベルを使っていました。

現在のRust frontendで確認した入力・観測値は次の通りです。

設定を選べることと、推論・制約・全consumerの統合完了は同じ証拠ではありません。

| `--type-row-mode` の値 | debug JSON | RunConfigの監査ラベル |
| --- | --- | --- |
| `integrated`（既定） | `Integrated` | `ty-integrated` |
| `metadata-only` | `MetadataOnly` | `ty-metadata-only` |
| `dual-write` | `DualWrite` | `ty-dual-write` |

`ty-integrated` は現在もCLI入力aliasとして受理されます。

一方、`ty-metadata-only` をCLI値にすると拒否されます。

監査ラベルをそのまま入力値へ流用しません。

統合・互換・移行検証という位置付けは[コンパイラ内部での効果管理](../../spec/control/effects.md#f1-コンパイラ内部での効果管理)、設定とファイル出力の違いは [`TypecheckConfig` と `typeck-debug` ログ](../../compiler/execution/reference/language-implementation.md#c9-typecheckconfig-と-typeck-debug-ログ)を参照してください。

> **実装注記（2026-10-30）。** 選定したCocoa bridgeの呼出しは、静的に `ffi` だけを保持し、上の5タグをすべて持つrowにはなりませんでした。
>
> platform情報・Capability照会のfacadeは `runtime` を保持しました。
>
> これらの受理を、5タグ加算・Stage検証・実行時の監査が全経路で成立する証拠にはしません。
>
> 規範は維持し、直アクセスとfacadeの範囲、潜在効果・監査・descriptorの投影をF79/F86/F87で照合します。
>
> 今回OS操作・公開engine・Stage不一致の実行・全監査を検証したものではありません。

**近い用語の区別。** `thread` はOSスレッド、`fiber` は協調スケジューラ上の軽量スレッドで、別効果です。

`fiber` は `runtime.fiber` Capabilityを前提とし、`thread` の許可を暗黙には要求しません。

Parserのバックトラックや `cut` はパーサー値の制御状態として扱います。

内部のtrace情報と、外部sinkへ送る観測・ログは区別してください。

[std.parse §8.1.11](parse/reference.md)の `trace` は、sinkや明示的な観測実行がない通常runへ副作用を加えない契約です。

[標準ライブラリによる補助タグ](../../spec/control/effects.md#b3-標準ライブラリによる補助タグ)の `trace` / `observe` を、名前が似ているだけでパーサーの制御操作と同じ効果にしません。

---

<a name="d41-原始ポインタ型の分類"></a>

### 原始ポインタ型の分類

型の分類を確認した後、非所有tokenの性質と利用時に残る安全条件を読みます。型表記・実装の照合事項は、末尾の注記に分けています。

原始ポインタは、参照先を指す値です。次の表では、参照先への書込み、NULLの許容、型情報を分けて示します。

| 型・表記 | 表すもの | その型だけでは保証しないこと |
| --- | --- | --- |
| `Ptr<T>` | 非所有・不変・NULL許容のデータポインタ | 参照先の生存、初期化、整列、領域の有効性 |
| `MutPtr<T>` | 非所有・可変のデータポインタ。書込み先を表す | 所有権の移譲、参照先の生存、排他的アクセス |
| `NonNullPtr<T>` | 非所有で、NULL不可を型で表したポインタ | 整列・境界・生存期間や、書込み権限の証明 |
| `Ptr<void>` | 参照先の型を消したポインタの表記 | 型付きの読書きやcastの安全性。[`std.interop`](interop/reference.md)の `VoidPtr = Ptr<Void>` との表記の照合は下記を参照 |
| `FnPtr<Args, Ret>` | C の規約で呼ぶ関数のアドレス。C の関数のほか、Reml のトップレベルの関数の名前からも作れる | 呼出先の実在、署名・呼出規約・所有権の適合 |

`Ptr<T>` / `MutPtr<T>` / `NonNullPtr<T>` はopaqueなraw pointer tokenです。bitwise copyで参照先のownerを増減せず、tokenのdropも参照先を解放しません。

NULLでないことと、有効なメモリを安全に操作できることは別の条件です。raw操作に必要な `unsafe` も、それらの条件を自動的に証明しません。

操作ごとの条件は[生成と取得](#d42-生成と取得)以降と [std.interop §9.3](interop/reference.md#93-raw-api)を参照してください。

`MutPtr<T>` と `FnPtr` はFFIで使う場面が多くありますが、ポインタ型を受け渡すだけの操作と、外部関数の呼出しによる `ffi` 効果は区別します。

`ConstPtr<T>`、`VoidPtr`、`Span<T>` 等の関連する公開型も[`std.interop`](interop/reference.md) §9.3が定めます。

> **表記と実装の照合（F13）。** 現行frontendでは `Ptr<int>`、`MutPtr<int>`、`NonNullPtr<int>` の受け渡しと、固定幅スカラーと C ポインタの署名の `FnPtr<Args, Ret>` を受理します。`FnPtr<(i32,), i32>` は、`i32` を一つ受け取り C の規約で呼ぶ関数を参照します。間接呼び出しは `unsafe { ... }` 内に置き、`ffi` 効果を伴います。NULL になりうる関数ポインタは `Option<FnPtr<Args, Ret>>` で表します。`Ptr<void>` と `Ptr<Void>` の注釈は未解決です。対象と ABI の条件は [FFI](../../spec/boundaries/native-interop.md#45-ffi) に従います。
>
> [`std.interop`](interop/reference.md)のVoid系・関数ポインタの公開表記、generic引数、FFIでのcarrierを実行台帳のF13で照合します。
>
> 受渡しの型検査をNULL・provenance・生存期間や実行ABIの検証とはしません。
>
> NULL昇格とraw read/writeの返値・検査済み失敗は[生成と取得](#d42-生成と取得)〜[読み書きと境界検査](#d43-読み書きと境界検査)へ同期していますが、型表記・Span/Sliceの型閉包と実装追補はF13で確認を続けます。

<a name="d42-生成と取得"></a>

### 生成と取得

アドレスの取得、NULL不可への昇格、逆方向の変換、castを区別します。返値の型と、参照先のowner・寿命に関する条件を分けて確認してください。

`addr_of` / `addr_of_mut` は、値への参照を借用し、それぞれ `Ptr<T>` / `MutPtr<T>` を取得する操作です。引数式は通常の評価順序に従って評価し、アドレス取得のために副作用を持つ式を再評価してはいけません。

取得したポインタは非所有であり、参照先のownerや生存期間を増やしません。`addr_of` の結果を入力参照より長く使うことは禁止します。

公開契約の詳細は [std.interop §9.3.1](interop/reference.md#931-p31-raw-guard境界)を参照してください。

**NULLの検査。** `require_non_null<T>(ptr)` の返値は `Result<NonNullPtr<T>, UnsafeError>` です。成功時は `Ok` 内にNULL不可の非所有ポインタを返し、NULLは `UnsafeErrorKind::NullPointer` を持つ `Err` にします。成功しても参照先のownerや生存期間は増えません。

公開native providerは、NULLに加えてhandleの登録・生存世代・allocation rangeを検証します。

`addr_of` や `require_non_null` など、登録や検査だけを行う操作は通常の呼び出しとして扱います。効果の `unsafe` は推論されます。メモリの読み書きには、その操作を囲む `unsafe` が必要です。 [操作ごとの契約](interop/reference.md#931-p31-raw-guard境界)

NULL不可という型だけを、読書きに必要な整列・領域・権限の証明とはしないでください。

`Option<NonNullPtr<T>>` はこの昇格操作の返値ではありません。[`std.interop`](interop/reference.md)の `from_option` は逆方向の変換で、`Some` を `Ptr<T>` へ、`None` をNULLへ写します。`NullPointer` は `UnsafeErrorKind` の値です。

公開エラー型とkindは [std.interop §9.4.1](interop/reference.md#941-unsafeerror)を参照してください。

`Ptr<void>` のcastは必ず `unsafe` 内で行います。castしても参照先の整列・サイズ・有効性を得られるわけではありません。

型表記の未解決範囲は[原始ポインタ型の分類](#d41-原始ポインタ型の分類)、アドレス計算とcastの条件は[アドレス計算とキャスト](#d44-アドレス計算とキャスト)で扱います。

> **借用表記と実装の照合（F93）。** 公開契約の `addr_of(value: &T)` と、v3契約の論理入力型 `T` / ownership `Borrowed` を区別します。現行frontendでは `value: T` から `Ptr<T>` を得る対照を受理しますが、`value: &T` から `Ptr<T>` を得る対照は型不一致で、`Ptr<&T>` なら受理されます。`addr_of_mut` の選定呼出しも未解決です。
>
> 実行台帳のF93でソース表記・借用の適用・公開経路を照合します。
>
> backendは `addr_of` の登録ownerを生成地点の最内スコープへ保持しますが、このsourceの読取りやfrontend受理だけを、ポインタのescape・寿命・一回評価の実行検証とはしません。

macOS arm64 のネイティブ AOT では、対応するスカラーの読み取り専用 C 呼び出しについて、登録スコープの `defer` が借用を利用できることと、スコープを出た借用が C 呼び出し前に拒否されることを実行で確認しています。 [FFI](../../spec/boundaries/native-interop.md#45-ffi)

<a name="d43-読み書きと境界検査"></a>

### 読み書きと境界検査

共通の安全条件、7 APIごとの結果と追加条件、書込み前の検査と失敗の扱い、viewとの関係を順に確認します。

raw memory操作は、`unsafe` の利用条件に加え、参照先の有効性・領域・権限・初期化・必要な整列を満たす必要があります。`unsafe` や `T: Copy` は、これらを自動的に証明するものではありません。

一方、[std.interop §9.3.2](interop/reference.md#932-p31-raw-memory境界)の公開providerは、登録済みprovenance・生存世代・範囲・権限等をメモリアクセス前に検査し、検査失敗を `UnsafeError` を持つ `Result::Err` として返す契約です。検査によって拒否した呼出しまで、未定義動作として扱ってはいけません。

次の7 APIはすべて `T: Copy` と `unsafe` を要求します。pointerは非所有で、成功値や返却する `Result` の所有権とは区別します。

| API | 成功時の結果 | 操作ごとの条件 |
| --- | --- | --- |
| `read` | 独立したCopy値を持つ `Result<T, UnsafeError>` | 読取範囲が有効・初期化済みで、自然alignmentを満たす |
| `read_unaligned` | 同上 | 自然alignmentの検査だけを省略する。他のread条件は残る |
| `write` | `Result<(), UnsafeError>` | 有効で書込み可能な範囲と自然alignmentを満たす。入力値もCopy |
| `write_unaligned` | 同上 | 自然alignmentの検査だけを省略する。他のwrite条件は残る |
| `copy_to` | `Result<(), UnsafeError>` | source/destinationの両rangeが有効。重なりを許す |
| `copy_nonoverlapping` | 同上 | 両rangeが有効で、重ならないことを要求する |
| `fill` | `Result<(), UnsafeError>` | destinationの全rangeが書込み可能。埋める値もCopy |

write 2種はすべての検証に成功した後だけ書込みをcommitし、初期化済み範囲を更新します。検証失敗時にも、呼出し側はCopyの入力値を失いません。

copy/fillも、要素数と型のサイズから計算したbyte range、overflow、権限等の検査をメモリアクセスより先に行います。

`copy_nonoverlapping` は `memcpy` 相当、`copy_to` は `memmove` 相当の重なり条件を使い分けます。

整列や領域サイズ等の前提を破った低レベルのメモリアクセスには、未定義動作の危険が残ります。公開providerの検査済み失敗と、検査の外にあるforeign操作・不正なメモリアクセスを区別してください。

自然alignment違反は `InvalidAlignment`、境界違反は `OutOfBounds` などの `UnsafeErrorKind` へ対応します。

すべてのforeign memoryの誤用を検出できる保証を追加するものではありません。

境界を持つviewを使える場合は、元の `Span<T>` / `Slice<T>` のようなviewを経由し、`Ptr<T>` へ降格する位置をレビューで明示します。viewの型名だけで、参照先のownerや生存期間が延長されるわけではありません。

interopの `Span<T>` と生成・分割APIは[`std.interop`](interop/reference.md) §9.3.1を参照し、具体的な型identityとproviderの利用可能性を確認してください。

> **実装と検証の範囲（2026-10-30）。** P50の後発判断は、write 2種のCopy制約と `require_non_null` 等のcustom LLVM経路を採用しています。`span_from_raw_parts` / `span_split_at` はinterop `Span<T>` の型identityを閉じるまでstable unsupportedです。
>
> 今回、7 APIのCopy/unsafeと型・返値をfrontendで対照し、backendの生成経路とruntimeの事前検証を読取りました。`usize` の選定注釈は未解決になるため、`uint` を使う別入力でCopy/unsafe等の拒否原因を分離しています（F27）。
>
> NULL・未整列・overlap・stale generation・実書込み・全targetは今回実行していません。
>
> Span/Slice表記と型閉包、未完了の実装追補は実行台帳のF13に残します。

<a name="d44-アドレス計算とキャスト"></a>

### アドレス計算とキャスト

演算の単位と適用範囲、計算後のアクセス条件、castと比較の規則を順に確認します。境界位置やoverflow、比較のidentityに関する照合事項は、末尾の注記にまとめています。

`add` / `offset` / `byte_offset` は同一アロケーション内のみ定義します。`add` と `offset` は型 `T` の要素単位、`byte_offset` はbyte単位でアドレスを計算します。

計算したアドレスを得ることと、その領域を読書きできることは別です。実際のaccessには[読み書きと境界検査](#d43-読み書きと境界検査)の生存期間・範囲・権限・初期化等の条件が残ります。

`to_int` / `from_int` / `cast` / `cast_mut` は、`unsafe` の明示とABIの整列要件の遵守を必須とします。型や整数表現を変えても、参照先のowner・生存期間・有効領域を新たに得るわけではありません。

raw操作の提供契約と署名は [std.interop §9.3](interop/reference.md#93-raw-api)を参照してください。

ポインタ比較は `==` / `!=` のみに限定し、順序比較は未規定です。整数化して順序を比較できたとしても、それをポインタの順序保証へ読み替えてはいけません。

> **境界と比較の照合（F94・F95）。** 「同一アロケーション内」に境界直後の位置を含めるか、0サイズ型や演算overflowをどう扱うかは実行台帳のF94で照合中です。
>
> Rust参照ownerの `add` はone-past-endを前提へ含め、飽和演算を使いますが、これだけをReml公開契約へ採用しません。
>
> また、現行frontendは選定した6比較を受理します。順序比較の許否と比較対象のidentityはF95で照合し、受理を新しい許可規則とはしません。
>
> 選定した算術・cast APIの呼出しは未解決で、raw値や計算結果は今回実行していません。

<a name="d46-適用シナリオ別ガイド"></a>

### 適用シナリオ別ガイド

シナリオごとの責務を表で確認し、続く説明でGPU・GCの提供条件と検証範囲を読み分けます。

次の表は、境界ごとに確認する責務を示します。名前を列挙しただけで、必要な型・provider・artifactがすべて利用可能になるわけではありません。

| 境界 | pointerを使う目的と責務 | 正本・確認先 |
| --- | --- | --- |
| FFI | `extern "C"` でデータポインタや関数ポインタを渡す。ABI・署名・所有権・寿命を合わせ、必要な監査拡張APIを使う | [FFI と unsafe ブロック](../../spec/boundaries/native-interop.md#d1-ffi-と-unsafe-ブロック)と[`std.interop`](interop/reference.md)。元の `Ptr<u8>` / `FnPtr` の型表記・generic引数は[原始ポインタ型の分類](#d41-原始ポインタ型の分類)/F13/F27で照合する |
| GPU / I/O | `Ptr<void>` をデバイスハンドルとして使う境界では `runtime` / `gpu` 系効果を明示し、`defer` で解放を予約する。opaque handleと実リソースの解放責任を合わせる | [GPU profile](../../runtime/profiles/gpu-gui/reference.md)とprovider契約。高水準 `profile.gpu` は独立artifactとunique resourceの契約を持つ |
| GCルート | `NonNullPtr<Object>` をrootとして保持し、世代間更新を保護する。root登録と解除、更新時のbarrierの責務を分ける | [std.interop §9.6](interop/reference.md#96-代表ユースケースと-gc-連携)の公開 `RootGuard` 契約と実行provider |

GPU profileの解決・conformance providerの成功は、任意のrawデバイスハンドルやreal GPU/OS providerの利用可能性を保証しません。

`profile.gpu` の型・effect・artifact条件を、coreの `Ptr<void>` だけで満たしたことにはしないでください。

GCルートについて元に記載した `runtime::register_root` / `write_barrier` は、提供先とソース表記をF13で照合中です。[`std.interop`](interop/reference.md)の公開 `RootGuard` と、Rust内部の `RootScope` / `Gc::pin` は同じ公開API名ではありません。

内部の最小GCモデルはroot情報と監査を扱いますが、その存在だけでRemlのroot/barrier呼出しや世代間メモリ管理の実装完了とはしません。

> **今回の検証範囲。** 算術/cast・比較・RC名・共有属性・GC名・未解決GPU profileをfrontendで対照しました。
>
> MIR保存や未解決名の診断は、外部関数・デバイス・GCの実行結果ではありません。raw pointer値、スレッド共有、RC解放、GPU/OS、root/barrierの実行と全targetは今回確認していません。

---
