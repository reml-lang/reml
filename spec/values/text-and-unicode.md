# テキストと Unicode

文字列とバイト列の単位、妥当性、比較、ハッシュ、文字境界を定めます。正規化や切出しの公開 API は[標準テキスト API](../../libraries/std/text/reference.md)にあります。

<a name="1-文字モデルの基本概念-core-concepts"></a>
<a name="文字モデルの基本概念-core-concepts"></a>

## テキストの型と単位

基本型が表す単位を確認してから、長さ・比較・切出しの規則を読んでください。「文字」という言葉だけで、バイト、スカラ値、書記素クラスタを同一視しないようにします。

### 基本型

各型が何を表すかと、所有権・借用の条件を確認してください。廃止した型名の扱いも、この表で区別します。

| 型 | 説明 | 特徴 |
| :--- | :--- | :--- |
| **`string`** | 所有権を持つ、不変の UTF-8 文字列 | 本章は管理方式としてコピーオンライト（COW）と参照カウント（RC）を前提とします。借用ビューは `&string` で表します。 |
| **`String` / `Text`** | 廃止した文字列型の互換表記 | 暗黙には受理せず、`string` へ正規化もしません。利用者が同名の型を宣言した場合はその宣言として解決します。型名の規則は[プリミティブ（基本型）](values-and-types.md#a1-プリミティブ基本型)を参照してください。 |
| **`bytes`** | テキストとしての前提を持たない、任意のバイト列 | UTF-8 として不正なバイト列も保持できます。 |
| **`char`** | 1つの Unicode **スカラ値** | `U+0000`〜`U+D7FF`、および `U+E000`〜`U+10FFFF` の値です。サロゲートコードポイント `U+D800`〜`U+DFFF` は含みません。 |
| **`Grapheme`** | 1つの**拡張書記素クラスタ** | 1つ以上の `char` から成ります。人間が1文字として扱う単位を近似するもので、境界は UAX #29 に従います。クラスタの数は表示幅を表しません。 |

### 重要用語

| 用語 | 意味と参照先 |
| --- | --- |
| **コードポイント (cp)** | Unicode の符号空間 `U+0000`〜`U+10FFFF` の値です。サロゲート範囲や、文字が割り当てられていない値も含むため、すべてが `char` に対応するわけではありません。 |
| **Unicode スカラ値** | コードポイントからサロゲート範囲を除いた値です。`char` が表す単位であり、UTF-8 の文字列はこの値の列として解釈できます。本章で文字列の「コードポイント列」と呼ぶ場合も、このスカラ値の列を指します。 |
| **コードユニット** | 符号化方式の処理単位です。UTF-8 では8ビットの1バイトであり、1つのスカラ値を1〜4バイトで表します。コードポイント・スカラ値・コードユニットの定義は [Unicode 用語集](https://www.unicode.org/glossary/)も参照してください。 |
| **クラスタ** | 本章では拡張書記素クラスタを指します。結合記号や絵文字の並びも含めて境界を決める規則は [UAX #29](https://www.unicode.org/reports/tr29/tr29-43.html)を参照してください。データの採用版と更新手順は[パフォーマンスと実装ガイドライン](../../libraries/std/language-api-context.md#6-パフォーマンスと実装ガイドライン-performance--implementation)、公開 API のコンポーネント別の版は[`std.text` の Unicode データ](../../libraries/std/text/reference.md#52-component別unicode-data)で確認してください。 |
| **正規化** | NFC、NFD、NFKC、NFKD のいずれかの形式に従って、文字の合成・分解や互換文字の置換を行う処理です。採用する形式と適用時点は、一般の文字列、比較、識別子などの規則ごとに確認してください。 |

次の表は、記載したスカラ値の列をそのまま UTF-8 で表した場合の例です。

正規化後の長さや、端末上で占める幅を示す表ではありません。

| テキスト | スカラ値の列 | UTF-8 バイト数 | `char` 数 | クラスタ数 |
| --- | --- | ---: | ---: | ---: |
| `A` | `U+0041` | 1 | 1 | 1 |
| `é` | `U+00E9` | 2 | 1 | 1 |
| `é` | `U+0065` + `U+0301`（結合アクセント） | 3 | 2 | 1 |
| `🇯🇵` | `U+1F1EF` + `U+1F1F5`（国旗絵文字） | 8 | 2 | 1 |

合成形の `é` と分解形の `é` はどちらも1クラスタです。元のスカラ値の列を比較する `==` は偽、NFC 後の列を比較する `eq_canonical` は真になります。ソース上の名前に NFC を求める条件は[識別子](../source/source-text.md#a3-識別子とキーワード)を参照してください。

比較は[内部表現と等価性・順序](#3-内部表現と等価性順序-representation-equality--ordering)、表示幅は[文字列の操作とAPI](#4-文字列の操作とapi-str-operations--apis)の契約を確認してください。

<a name="3-内部表現と等価性順序-representation-equality--ordering"></a>
<a name="内部表現と等価性順序-representation-equality--ordering"></a>

## 既定の等値・順序・ハッシュ

既定の比較には、文字列が保持する Unicode スカラ値の列をそのまま使います。表記差を揃える用途では、正準等価性、大小文字変換、互換正規化、ロケール依存の照合から必要な操作を明示します。

### 文字列の等価性（`==`）とハッシュ

文字列のコードポイント列は、[文字モデルの基本概念](#1-文字モデルの基本概念-core-concepts)で説明したスカラ値の列を指します。

| 比較 | 正規化 | 一致の条件 |
| --- | --- | --- |
| 既定の `==` | 行わない | 入力のスカラ値の列が完全に一致する |
| `std.text.unicode.eq_canonical(left, right)` | NFC | NFC 後のスカラ値の列が完全に一致する |
| `std.text.unicode.eq_codepoint(left, right)` | 行わない | 入力のスカラ値の列が完全に一致する |
| `std.text.unicode.eq_bytes(left, right)` | 行わない | 入力を表す UTF-8 バイト列が完全に一致する |

全角 `Ａ` と `A` を揃える NFKC や、大小文字差を扱う casefold は、別の明示操作として選びます。

通常の文字列検索は元の UTF-8 列を照合します。正準等価な表記を探すときは `std.text.unicode.find_canonical` を使います。一致の両端は元の文字列の拡張書記素境界に揃い、返る半開バイト範囲も元の文字列を指します。詳細は[検索の公開仕様](../../libraries/std/text/reference.md#リテラル検索と正準等価検索)を参照してください。

`string` は有効な UTF-8 を表すため、`eq_codepoint` と `eq_bytes` の真偽は一致します。API の役割は、何を比較するかという単位で区別します。

バイト列として不正な UTF-8 も保持する `bytes` の比較と混同しないでください。

**ハッシュ値**の計算には、既定の等価性と同じ、元のスカラ値の列を使います。同じ列は同じハッシュ値になります。`string` の有効な UTF-8 の列も同じ情報を表します。

### 順序比較

既定の順序と、ロケールに応じた照合を分けて確認します。

**既定の順序**は、元のスカラ値の列の辞書式順です。たとえば `"e\u{0301}" < "f"` で、`"f" < "é"` です。言語や地域の慣習に従う辞書順には、ロケール依存の照合（Collation）を使います。

<a name="正規化とケース変換"></a>

## 明示的な正規化・ケース変換・照合

生成時の規則、明示的な正規化、大小変換と casefold の順に読みます。

**既定の表現。** `string` は Unicode スカラ値の列を有効な UTF-8 で保持します。入出力などでバイト列から文字列を作るときは、UTF-8 の妥当性を確認します。正規化を行う操作は、その操作に指定された形式に従います。

`std.text.generate(count, init)` は、`init` が返す `char` を添字順に並べた `string` を作ります。件数は Unicode スカラ値で数え、出力容量は UTF-8 バイトで計算します。 [文字列生成の標準 API 契約](../../libraries/std/text/reference.md#53-ordinary-text-の反復分割変換契約)

**明示的な正規化。** 公開 API の正準入口は `std.text.unicode::normalize(text, form)` で、返値は `Result<string, UnicodeError>` です。`NormalizationForm` の正準名で、次の4形式を指定します。

形式の定義は [UAX #15](https://www.unicode.org/reports/tr15/tr15-54.html)、署名・効果・失敗は [std.textの正規化 API](../../libraries/std/text/reference.md#5-正規化ケース変換幅調整)を参照してください。

| 指定する形式 | 処理 |
| --- | --- |
| `NormalizationForm::Nfc` | 正準分解を行い、正準合成する（NFC） |
| `NormalizationForm::Nfd` | 正準分解する（NFD） |
| `NormalizationForm::Nfkc` | 互換分解を行い、正準合成する（NFKC） |
| `NormalizationForm::Nfkd` | 互換分解する（NFKD） |

明示的な NFD や `e` と結合アクセントの連結は、結果の分解形をそのまま保持します。

**大小変換と casefold。** `std.text.string::to_lowercase` / `to_uppercase` は、ロケール引数を持たない Unicode スカラ値の大小変換です。ロケールを受け取る `std.text.unicode.to_lower` / `to_upper` の署名とは区別します。

後者の公開入口と提供範囲は F105 で照合中です。

`std.text.unicode::to_casefold(text)` はロケール引数を取りません。

Unicode標準の完全な Default Case Folding に従い、採用版の変換表の `C` と `F` を適用します。正規化が必要なときは `normalize` を明示します。

[std.textの casefold profile](../../libraries/std/text/reference.md#51-current-casefold-profile)と、大小変換の入力条件を確認してください。

### ロケールに応じた照合

[UTS #10](https://www.unicode.org/reports/tr10/tr10-49.html)は、このような Unicode の照合を定める規格です。

本章にある `Collator(locale).compare(a, b)` は、UTS #10 に準拠する照合の設計表記です。core の `Collator` は、[std.textの API 区分](../../libraries/std/text/reference.md#41-api-ステータス区分)では計画 API に位置付けられます。

公式 package の照合は [`official.locale`](../../libraries/plugins/locale/reference.md)の別契約に従い、解決・検証済みの package artifact があるときに利用します。

同名の型や機能を、artifact の条件なしで core に組み込まれたものとして扱わないでください。

ロケール付き大小変換など、仕様に署名があっても実行台帳の検証で公開ソースから呼び出せなかったものもあります。

規則、計画 API、Rust 内部 API、公開 source と engine の提供範囲を実行台帳 F101・F105で分けて確認します。

[標準 API シグネチャ リファレンス](../../libraries/std/language-api-context.md#7-標準-api-シグネチャ-リファレンス-standard-api-reference)の署名一覧との同期も、その確認に含めます。

<a name="4-文字列の操作とapi-str-operations--apis"></a>
<a name="文字列の操作とapi-str-operations--apis"></a>

## 位置と境界のある操作

Reml は、`str[3]` のような**文字列への数値インデックスアクセスを禁止**します。

文字列の位置を数値で指定する場合は、スカラ値の位置を受け取る [`char_at`](../../libraries/std/text/reference.md#52-stdtextstring-の-scalar-index-契約) のように、単位を明示する API を使います。

UTF-8 は可変長であり、位置の単位とアクセスの計算量を、配列と同じだと誤解させないためです。

文字列の走査や切出しを行うときは、バイト、スカラ値、書記素クラスタのどれを扱うかを API で明示します。

この節の公開名と提供状態は [`std.text`](../../libraries/std/text/reference.md)と読み合わせてください。

設計上の操作、公開契約、特定 engine での対応状況を分けて確認します。

### セグメンテーション（境界規則）

ここでは、分割する境界、折返し候補、改行文字の消費を区別します。

書記素、単語、文の境界は [UAX #29](https://www.unicode.org/reports/tr29/tr29-43.html)に従います。書記素には拡張書記素クラスタの規則を使います。

本章の `segment_words` / `segment_sentences` は、単語・文の境界に基づく分割操作を指します。公開名と返す要素の契約は [`std.text` の分割操作](../../libraries/std/text/reference.md#53-ordinary-text-の反復分割変換契約)を参照してください。

行の折返しには [UAX #14](https://www.unicode.org/reports/tr14/tr14-51.html)による**改行候補**の判定を使います。候補から実際の折返し位置を選ぶ処理は、利用できる幅などを知る上位のレイアウト処理が担当します。

ソースの改行を読む場合は `std.parse.line_ending()` を使えます。これは LF または CRLF を一つの改行として消費します。一方、折返し候補の判定は、文字列のどの位置で折り返せるかを求めます。 [パーサーの契約](../../libraries/std/parse/reference.md) [標準テキスト API](../../libraries/std/text/reference.md)
