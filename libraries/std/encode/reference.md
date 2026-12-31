# `std.encode`

> 正準名: `std.encode`, `std.encode.base64`, `std.encode.binary`, `std.encode.csv`, `std.encode.hex`, `std.encode.json`
>
> 目的: JSON、TOML、CSV、バイナリなどの外部表現と、Reml の値を変換する API を定める。

## 0. 仕様メタデータ

| 項目 | 内容 |
| --- | --- |
| ステータス | 正式仕様 |
| 効果タグ | `@pure`, `effect {io}` |
| 正準名 | `std.encode`, `std.encode.base64`, `std.encode.binary`, `std.encode.csv`, `std.encode.hex`, `std.encode.json` |
| 契約参照モジュール | `std.errors.diagnostic`, `std.collections.table` |
| 相互参照 | [`std.parse`](../parse/reference.md), [`std.io`](../io/reference.md), [`std.errors`](../errors/reference.md) |

各 API に必要な効果は、個別の署名と説明で確認する。

「正式仕様」は文書の区分を表す。処理系・実行方式・target ごとの対応状況は、各 API の実装注記と検証範囲を別に確認する。

## 1. 位置付け

`std.encode` は、値と外部表現の変換だけを扱う。ファイルや通信からの読み書きには [`std.io`](../io/reference.md) を組み合わせる。

設定ファイルは [JSON](#場所を指定して-json-を読む) か [TOML](#toml-と変換する) で自分の型に読む。`reml.toml` の読み込みは処理系が行い、その条件は [`reml.toml` の読み込みと検証](../../../tools/reml/reference/manifest.md)に書く。

独立 package `reml-official-encode` の `official.encode.toml` は `Json` との変換だけを扱い、日時を読めない。契約は[公式 Encoding Packages](../../plugins/encoding/reference.md)で確認する。

### 1.1 本章の読み方

関心に応じて次の範囲から読む。値の構築、形式の変換、モデルの検証、運用上の処理を読み分ける。

| 知りたいこと | 読む範囲 | 主な内容 |
| --- | --- | --- |
| JSON の値を作り、文字列へ直列化する | [§1.2](#12-stdencodejson-の値構築契約) | `Json` の値構築と `stringify` |
| ポータブル codec とストリームの寿命を確認する | [ポータブル codec](#ポータブル-codec) | Base64、バイナリ、CSV、16進表記、型付き JSON とストリームの終了条件 |

### 1.2 `std.encode.json` の値構築契約

`Json` は JSON の null、文字列、真偽値、有限数、配列、object を所有する値である。内部表現を公開せず、構築後の値を変更しない。標準型 `Json` は `Immutable` を満たす。

値の構築と直列化の正準名前空間は `std.encode.json` である。浅い `std.encode.string` などへの再exportは提供しない。次の宣言は、6つの値構築 API と、構築した値を文字列にする `stringify` を示す。

```reml
fn null() -> Json                         // `@pure`
fn string(value: string) -> Json             // `@pure`
fn bool(value: bool) -> Json              // `@pure`
fn number<N>(value: N) -> Json            // `@pure`; N は有限な数値
fn array(values: List<Json>) -> Json       // `@pure`
fn object(values: Map<string, Json>) -> Json  // `@pure`
fn stringify(value: Option<Json>) -> string   // `@pure`
```

| API | 入力と結果の契約 |
| --- | --- |
| `string(value)` | 入力テキストの内容を複製し、新しい owned `Json` string 値を返す。結果は入力 `string` の借用寿命に依存しない |
| `stringify(value)` | `Json` を owned `string` へ直列化する。`string` による値構築とは別操作であり、統合しない |
| `number(value)` | 整数、符号なし整数、有限浮動小数点数だけを受理する |
| `array(values)` / `object(values)` | 子値を所有する新しい `Json` を構築する。object の key は `string` である |

`stringify(None)` は JSON `null` を表す文字列を返す。`Some(Json)` の場合は、入力の所有値を借用して使い、安定した key 順と JSON escape を保つ独立した文字列を返す。object の直列化にも同じ key 順と escape の規則を用いる。

`number` の非数値入力は frontend で拒否する。NaN / ±inf は canonical ABI で null pointer failure として fail closed にする。この失敗は JSON の `null` 値ではなく、有効な `Json` の所有値として扱わない。

Reml からの呼出しでは、MIR と LLVM AOT が非有限数を構築時に診断する。LLVM AOT は既存の `execution.program.panic` を使い、失敗箇所の `defer` を実行する。関数値として呼び出した場合も同じ入出力契約が適用される。 非有限数と明示した null の対照

#### リテラルで `Json` を作る

期待する型が `Json` の位置では、`string` や `object` を呼ばずに `{ name: "a", tags: ["x", "y"] }` と書ける。置ける値と文字列のキーは、[`Json` と `Map` のリテラル](../../../spec/values/values-and-types.md#json-と-map-のリテラル)で定める。

#### `Json` の中身を読む

次の関数は、`json.get("name")` のようにメソッドでも呼べる。種類の合わない値からは `None` を返す。

```reml
fn get(json: Json, key: string) -> Option<Json>
fn item(json: Json, index: int) -> Option<Json>
fn items(json: Json) -> Option<List<Json>>
fn fields(json: Json) -> Option<Map<string, Json>>
fn is_null(json: Json) -> bool
fn as_bool(json: Json) -> Option<bool>
fn as_int(json: Json) -> Option<int>
fn as_float(json: Json) -> Option<float>
fn as_string(json: Json) -> Option<string>
```

| API | `None` になる場合と、値の扱い |
| --- | --- |
| `get(json, key)` | object でないか、キーがない。値が JSON の `null` なら `Some` で返す |
| `item(json, index)` | 配列でないか、位置が負数または末尾以降 |
| `items(json)` / `fields(json)` | 配列でない／object でない。空なら空の `List`／`Map` を返す |
| `as_int(json)` | 数でないか、`int` で正確に表せない。`3.0` と `1e3` は `3` と `1000` になり、`2.5` は `None` になる |
| `as_float(json)` | 数でない。整数も最も近い `float` にする |
| `as_bool(json)` / `as_string(json)` | 真偽値でない／文字列でない。数や文字列へ変換しない |

`get`、`item`、`items`、`fields` が返す `Json` は、元の値と内容を共有する。大きな値から一部を取り出しても、中身は写さない。

深い値は、`Option` を返す関数の中で `try` を使って順にたどる。

```reml
use std.encode.json as Json

fn first_name(json: Json) -> Option<string> {
  let users = try json.get("users")
  let user = try users.item(0)
  let name = try user.get("name")
  name.as_string()
}
```

#### 場所を指定して `Json` を読む

`std.encode.data` を導入すると、`view`、`at`、`at_with` を `Json` のメソッドとして使える。

```reml
use std.encode.json as Json
use std.encode.data as Data

fn describe(json: Json) -> string = match json.view() with
  | .Object(fields) -> "object {fields.len()}"
  | .Array(items) -> "array {items.len()}"
  | .String(text) -> text
  | _ -> "other"

fn third_age(json: Json) -> Result<int, DecodeError> = json.at(["users", 2, "age"])
```

```reml
pub enum JsonView =
  | Null | Bool(bool) | Int(int) | Float(float) | String(string)
  | Array(List<Json>) | Object(Map<string, Json>)

fn view(self: Self) -> JsonView
fn at<T>(self: Self, path: Json) -> Result<T, DecodeError> where T: Decode
fn at_with<T>(self: Self, path: Json, read: fn(Data) -> Result<T, DecodeError>) -> Result<T, DecodeError>
```

| API | 規則 |
| --- | --- |
| `view` | 値を1段だけ開く。`int` で正確に表せる数は `Int`、ほかの数は `Float` になる |
| `at` | `path` に、キーの文字列と番号を並べた配列を渡す。文字列と整数のほかは `std.encode.data.path` で拒否する |
| 場所がないとき | キーや番号がない場合と、途中が `null` の場合は、`Option` として読めば `None`、ほかの型なら `$.users[5].age: value is missing` になる |
| 途中の種類が違うとき | `$.users: expected table, found list` のように、読めなかった場所と種類を示す |

あってもなくてもよい値を一つ読むだけなら `get` や `as_string` を、どこで失敗したかを知りたいときは `at` を、種類で処理を分けるときは `view` を使う。

#### 自作の型を変換する

`std.encode.data` は、自作の型と `Json` の間で値を変換する。レコードは、変換を書かなくてもそのまま渡せる。

```reml
use std.encode.json as Json
use std.encode.data.{Decode, Encode, from_json, to_json}

type User = { name: string, age: int, email: Option<string> }

fn read_users(text: string) -> Result<List<User>, DecodeError> =
  from_json(try Json.parse(text))

fn write_user(user: User) -> Result<Json, EncodeError> = to_json(user)
```

直和型と `struct` には、`@derive` を付ける。

```reml
use std.encode.data.{Decode, Encode}

@derive(Encode, Decode)
enum Role = | Admin | Guest

@derive(Encode, Decode)
type Shape =
  | Circle(float)
  | Rect { width: float, height: float }
  | Line(int, int)
  | Empty

@derive(Encode, Decode)
struct Point { x: float, y: float }
```

| 型 | 表し方 |
| --- | --- |
| レコード、`struct` | 欄の名前をキーにした表 |
| 引数のない変種だけの型 | 変種の名前の文字列。`"Admin"` |
| 引数が1つの変種 | `{"type": "Circle", "value": 1.5}` |
| 引数が2つ以上の変種 | `{"type": "Line", "values": [1, 2]}` |
| 欄に名前のある変種 | `{"type": "Rect", "width": 1.0, "height": 2.0}` |
| 引数のない変種 | `{"type": "Empty"}` |

レコードの変換は、欄の型がすべて変換できるときに使える。自分自身を含むレコードには `@derive` を付ける。

キーの名前や表し方を変えるときは、`Encode` と `Decode` を手で実装する。どちらも形式に依存しない `Data` との変換なので、形式ごとに実装を分けなくてよい。手で書いた実装は、自動の変換より優先する。同じ欄の名前を持つレコードは、欄の型が違っても、手で書いた実装の対象にならなければ変換できない。

```reml
use std.encode.data.{Data, Decode, Encode, field, record}

type Account = { name: string, email: Option<string> }

impl Decode for Account {
  fn decode(data: Data) -> Result<Self, DecodeError> = Ok({
    name: try field(data, "userName"),
    email: try field(data, "mail"),
  })
}

impl Encode for Account {
  fn encode(self: Self) -> Result<Data, EncodeError> = Ok(record([
    ("userName", try self.name.encode()),
    ("mail", try self.email.encode()),
  ]))
}
```

```reml
pub enum Data =
  | Null | Bool(bool) | Int(int) | Float(float) | Text(string) | Bytes(bytes)
  | Time(string) | Items(List<Data>) | Fields(Map<string, Data>)

pub trait Encode { fn encode(self: Self) -> Result<Data, EncodeError> }
pub trait Decode { fn decode(data: Data) -> Result<Self, DecodeError> }

pub fn from_json<T>(json: Json) -> Result<T, DecodeError> where T: Decode
pub fn to_json<T>(value: T) -> Result<Json, EncodeError> where T: Encode
pub fn from_json_strict<T>(json: Json) -> Result<T, DecodeError> where T: Encode, T: Decode
pub fn strict<T>(data: Data) -> Result<T, DecodeError> where T: Encode, T: Decode
pub fn field<T>(data: Data, name: string) -> Result<T, DecodeError> where T: Decode
pub fn field_or<T>(data: Data, name: string, fallback: T) -> Result<T, DecodeError> where T: Decode
pub fn from_json_with<T>(json: Json, read: fn(Data) -> Result<T, DecodeError>) -> Result<T, DecodeError>
pub fn field_with<T>(data: Data, name: string, read: fn(Data) -> Result<T, DecodeError>) -> Result<T, DecodeError>
pub fn items_with<T>(data: Data, read: fn(Data) -> Result<T, DecodeError>) -> Result<List<T>, DecodeError>
pub fn record(entries: List<(string, Data)>) -> Data
pub fn fields(data: Data) -> Result<Map<string, Data>, DecodeError>
pub fn items(data: Data) -> Result<List<Data>, DecodeError>
pub fn element<T>(data: Data, name: string, index: int, count: int) -> Result<T, DecodeError> where T: Decode
pub fn text(data: Data) -> Result<string, DecodeError>
pub fn mismatch(expected: string, data: Data) -> DecodeError
pub fn unknown_variant(place: string, found: string, expected: List<string>) -> DecodeError
pub fn kind(data: Data) -> string
```

`bool`、`int`、`float`、`string`、`bytes`、`Json`、`Data` と、中身を変換できる `Option<T>`、`List<T>`、`Map<string, T>` は、初めから両方を実装している。固定長配列は `List` にして渡す。

| 対象 | 規則 |
| --- | --- |
| `Option` | 読むときは、キーがない場合も `null` も `None` になる。`record` は `null` の値を省く |
| 省略できる値 | `field_or` は、キーがない場合も `null` も `fallback` を返す |
| 知らないキー | 無視する。`from_json_strict` は、読んだ値を書き戻して比べ、値が `null` でないキーが残れば `std.encode.data.unknown_field` で拒否する |
| 数 | `int` は、`int` で正確に表せる数だけを読む。`float` は整数も読む。`int` の範囲を超える整数は、`Data` では最も近い `float` になる |
| 表せない値 | `to_json` は、`Bytes`、`Time`、有限でない `Float` を `std.encode.data.unsupported` で拒否する。文字列などへ変えない |
| 種類の違う値 | `std.encode.data.mismatch` で拒否する |

失敗の `message` は、`$.users[2].name: expected string, found int` のように、場所から始まる。場所は `field`、`List`、`Map` の変換が付ける。

`Decode` を実装しない型は、読み方の関数を `from_json_with`、`field_with`、`items_with` へ渡す。失敗の場所は同じように付く。`field_with` は、キーがなければ `Data.Null` を渡す。

配布するパッケージのレコード型は、利用側でも自動で変換できる。レコード型の別名はほかのパッケージと同じ型になり得るので、手で書いた実装や `@derive` を付けて配布すると `typeclass.impl.orphan` になる。表し方を変えたいときは、`struct` にするか、読み方の関数を渡す。

選択肢のある型を手で書くときは、種類を表す欄を `field` で読んで分ける。当てはまる種類がなければ `unknown_variant` で失敗を作る。

#### TOML と変換する

`std.encode.toml` は、自作の型と TOML 1.0 の文書を変換する。`Encode` と `Decode` を使うので、JSON のために書いた型をそのまま渡せる。

```reml
use std.encode.data.{Decode, Encode}
use std.encode.toml as Toml

type Server = { host: string, port: int }
type Config = { title: string, server: Server, workers: List<Server> }

fn read(text: string) -> Result<Config, DecodeError> = Toml.from_toml(text)
fn write(config: Config) -> Result<string, EncodeError> = Toml.to_toml(config)
```

```reml
pub fn from_toml<T>(text: string) -> Result<T, DecodeError> where T: Decode
pub fn from_toml_strict<T>(text: string) -> Result<T, DecodeError> where T: Encode, T: Decode
pub fn to_toml<T>(value: T) -> Result<string, EncodeError> where T: Encode
pub fn parse(text: string) -> Result<Data, DecodeError>
pub fn stringify(data: Data) -> Result<string, EncodeError>
```

| 対象 | 規則 |
| --- | --- |
| 日時 | 日付、時刻、日時を `Data.Time` の文字列として読む。区切りは `T`、協定世界時は `Z` にそろえる。`Json` を通さないので、読んだ日時をそのまま書き戻せる |
| 整数 | `int` の範囲を超える整数は `std.encode.toml.syntax` で拒否する。近い `float` に変えない |
| `None` と `null` | レコードの欄なら省く。`List` の要素や文書の全体なら、`std.encode.toml.unsupported` で拒否する |
| 表せない値 | `Bytes`、日時として読めない `Time`、表でない文書を `std.encode.toml.unsupported` で拒否する |
| 書き方 | キーの順に並べ、表の並びは `[[名前]]` にする。コメントと元の書き方は残らない |
| 知らないキー | `from_toml` は無視し、`from_toml_strict` は拒否する |

構文の誤りの `message` は、``3:5: expected `=` `` のように、1から数えた行と桁で始まる。桁は文字で数える。同じキーを2回定義すると `std.encode.toml.duplicate_key`、値が深すぎると `std.encode.toml.depth` になる。

**実装注記:** 次の表は、値の公開契約と ABI・実行方式の対応を示す。

| 対象 | 実装上の扱い |
| --- | --- |
| `null` / `string` / `bool` / `number` / `array` / `object` | portable MIR に加え、macOS arm64 LLVM AOT と direct runtime の boxed `reml_value` ABI を持つ |
| `stringify` | nullable な `Option<Json>` pointer を借用し、解放可能な owned `reml_string_t` を返す versioned native ABI を持つ |
| `Json` と aggregate constructor | `Json` は generic ARC の opaque owner である。aggregate constructor は入力 container と子の所有値を借用して使い、独立した owned snapshot を返す |
| 対応範囲の境界 | Wasm は native FFI へ fallback せず unsupported とする。Linux / Windows / JIT / public MIR は実測まで not-audited とする |

<a name="83-portable-base64--binary--csv--hex--typed-json-codec"></a>

## ポータブル codec

本節の codec は portable std に属する。形式ごとの正本名前空間と役割は次のとおりである。

| 正本名前空間 | 役割 |
| --- | --- |
| `std.encode.base64`、`std.encode.hex` | テキストとバイト列の表現変換 |
| `std.encode.binary` | 型付き binary adapter |
| `std.encode.csv` | reader / writer による CSV codec |
| `std.encode.json` | 型付き JSON adapter |

```reml
pub type Base64Options = {
  alphabet: string,              // `standard` | `url_safe`
  padding: bool,
  ignore_whitespace: bool,
  max_decoded_bytes: int,
}

pub type DecodeError = { code: string, message: string }
pub type EncodeError = { code: string, message: string }

pub enum Endian = Big | Little

pub trait BinaryDecode {
  fn decode(bytes: bytes, endian: Endian) -> Result<Self, DecodeError>
}

pub trait BinaryEncode {
  fn encode(self: Self, endian: Endian) -> Result<bytes, EncodeError>
}

pub type CsvOptions = {
  delimiter: string,
  quote: string,
  allow_crlf: bool,
  max_record_bytes: int,
  max_field_bytes: int,
  max_fields: int,
}

type CsvReader

pub enum CsvReadMode = FailFast | RecoverRecord

pub type CsvReadError = {
  byte_offset: Option<uint>,
  can_continue: bool,
  code: string,
  message: string,
  record_number: Option<uint>,
}

pub enum LetterCase = Lower | Upper

pub type JsonDecodeOptions = {
  max_input_bytes: int,
  max_depth: int,
  reject_duplicate_keys: bool,
}

pub type JsonWriteOptions = {
  pretty: bool,
  sort_keys: bool,
  max_output_bytes: int,
}

type JsonDecoder<T>
type JsonEncoder<T>

pub type JsonLimits = {
  max_depth: int,
  max_input_bytes: int,
}

fn std.encode.base64.decode(text: string, options: Base64Options = Base64Options.standard()) -> Result<bytes, DecodeError>
fn std.encode.base64.encode(bytes: bytes, options: Base64Options = Base64Options.standard()) -> string
fn std.encode.binary.read<T: BinaryDecode, R: Reader>(reader: &write R, endian: Endian) -> Result<T, DecodeError> !{io}
fn std.encode.binary.write<T: BinaryEncode, W: Writer>(writer: &write W, value: T, endian: Endian) -> Result<(), EncodeError> !{io}
fn std.encode.csv.reader(reader: Reader, options: CsvOptions = CsvOptions.default()) -> CsvReader
fn std.encode.csv.reader_with_mode(reader: Reader, options: CsvOptions, mode: CsvReadMode) -> CsvReader
fn std.encode.csv.read_record(reader: &write CsvReader) -> Result<Option<List<string>>, CsvReadError> !{io, io.blocking, write}
fn std.encode.csv.write_record<W: Writer>(writer: &write W, fields: Iter<string>, options: CsvOptions = CsvOptions.default()) -> Result<(), EncodeError> !{io}
fn std.encode.hex.decode(text: string) -> Result<bytes, DecodeError>
fn std.encode.hex.encode(bytes: bytes, case: LetterCase = LetterCase.Lower) -> string
fn std.encode.json.decode(text: string, options: JsonDecodeOptions = JsonDecodeOptions.strict()) -> Result<Json, DecodeError>
fn std.encode.json.decoder(options: JsonDecodeOptions = JsonDecodeOptions.strict()) -> JsonDecoder<Json>
fn std.encode.json.encode(value: Json, options: JsonWriteOptions = JsonWriteOptions.compact()) -> Result<string, EncodeError>
fn std.encode.json.encoder(options: JsonWriteOptions = JsonWriteOptions.compact()) -> JsonEncoder<Json>
fn std.encode.json.parse(text: string, limits: JsonLimits = JsonLimits.safe()) -> Result<Json, DecodeError>
fn std.encode.json.read<R: Reader>(reader: &write R, options: JsonDecodeOptions = JsonDecodeOptions.strict()) -> Result<Json, DecodeError> !{io}
fn std.encode.json.write<W: Writer>(writer: &write W, value: Json, options: JsonWriteOptions = JsonWriteOptions.compact()) -> Result<(), EncodeError> !{io}
```

**options の既定値。** 次の表は、各 factory が定める意味上の既定値を示す。

| factory | 既定値 |
| --- | --- |
| `Base64Options.standard()` | `alphabet = "standard"`、padding あり、空白を無視しない。復号後のバイト列は最大16 MiB。 |
| `std.encode.csv.reader` の `options` 省略時 | delimiter は `,`、quote は `"`、CRLF を許可する。最大 record 長は1 MiB、最大 field 長は256 KiB、最大 field 数は1,024。 |
| `JsonDecodeOptions.strict()` | 最大入力長は16 MiB、最大深さは128。重複 key を拒否する。 |
| `JsonWriteOptions.compact()` | compact 出力、安定した key 順。最大出力長は16 MiB。 |
| `JsonLimits.safe()` | 最大深さは128、最大入力長は16 MiB。両フィールドは正値でなければならない。 |

**base64。** `url_safe` は RFC 4648 の URL-safe alphabet を使う。`encode` は指定された padding 方針で正準テキストを生成する。`decode` は alphabet、padding、空白の扱いを混在させない。不正入力は `std.encode.base64.invalid_input`、上限超過は `std.encode.base64.limit_exceeded` として拒否する。

**binary。** `Endian.Big` と `Endian.Little` の明示的な tag は、それぞれ `0` と `1` である。`BinaryDecode` / `BinaryEncode` を、型を区別しない共通の値表現へ消去しない。

- 読取り不足は `std.encode.binary.unexpected_eof` とし、失敗時は reader の cursor を進めない。
- `write` は encode に成功した後にだけ出力へ追記する。失敗時は部分出力を残さない。

実装注記として、current native v1 の試行対象（pilot）は `u16/u32/u64/i16/i32/i64` の型付き primitive adapter と、Bytes 用に単相化した fixture adapter である。使用する adapter は型辞書または単相化（monomorphized）adapter が選ぶ。

#### `bytes` の途中から数値を読む

`bytes` の位置を指定して読むには、次の関数を使う。`Reader` は使わず、`bytes` も写さない。

```reml
fn std.encode.binary.read_i8(bytes: bytes, at: int) -> Option<int>
fn std.encode.binary.read_u16(bytes: bytes, at: int, endian: Endian) -> Option<int>
fn std.encode.binary.read_i16(bytes: bytes, at: int, endian: Endian) -> Option<int>
fn std.encode.binary.read_u32(bytes: bytes, at: int, endian: Endian) -> Option<int>
fn std.encode.binary.read_i32(bytes: bytes, at: int, endian: Endian) -> Option<int>
fn std.encode.binary.read_u64(bytes: bytes, at: int, endian: Endian) -> Option<u64>
fn std.encode.binary.read_i64(bytes: bytes, at: int, endian: Endian) -> Option<int>
fn std.encode.binary.read_f32(bytes: bytes, at: int, endian: Endian) -> Option<float>
fn std.encode.binary.read_f64(bytes: bytes, at: int, endian: Endian) -> Option<float>
```

- `at` は先頭を 0 とするバイト位置である。値の大きさに揃っていなくてもよい。
- 値の一部でも範囲の外にあれば `None` を返す。`at` が負数のときも同じである。
- `read_u64` だけは `u64` を返す。ほかの整数は `int` に収まる。
- 1バイトの符号なし整数は [`data.get(at)`](../text/reference.md#bytes-を読む) で読む。
- `read_f32` と `read_f64` は、非有限の値もそのまま返す。

**CSV の読取り。** delimiter と quote は、互いに異なる1バイトの ASCII 非制御文字でなければならない。record の解釈と失敗は次に従う。

| 入力・状態 | 結果 |
| --- | --- |
| quote で囲んだ field 内の `""` | 1個の quote として読む。 |
| 引用符で囲んだ field 内の区切り文字・改行 | field の内容として保持する。 |
| 引用符の外側の LF、または許可されている CRLF | record の終端とする。 |
| 空行 | 1個の空 field とする。 |
| 末尾に改行のない完全な record | `Ok(Some(fields))` を返す。 |
| 正常な入力終端 | 繰り返し `Ok(None)` を返す。 |
| 閉じていない quote、単独の CR、引用されていない field 内の quote、閉じた quote の直後の余分な文字、各上限の超過 | 失敗を返して読み取りを終了する。 |
| 失敗による終端後 | `Err` の `code` に `std.encode.csv.reader_terminal` を設定する。 |

`CsvReader` は入力 `Reader`、カーソル、設定、終端状態を所有する一意の可変リソースである。LLVM native AOT では `std.io.reader_open` で得た `Reader` を渡して読み取れる。ABI handle は解放済みの handle、二重解放、異なる種類の handle を拒否する。

`reader` は `FailFast` で読み始める。最初の読み取り・解析エラーを返し、失敗による終端に移る。`reader_with_mode` に `RecoverRecord` を指定した場合は、上限内でレコードの境界を確定でき、フィールドのUTF-8だけが不正なとき、そのレコードのエラーを返して次に進む。引用符内の改行は境界の判定に使わない。回復中もレコードのバイト数、フィールドのバイト数と個数を検査する。構文・上限・読み取りの失敗が見つかった場合は読み取りを終了する。 [CSVの改行と引用符](https://www.rfc-editor.org/rfc/rfc4180.html#section-2)

`CsvReadError.code` は失敗の種類を示し、`message` はその詳細を示す。`record_number` は1から始まり、読み飛ばしたレコードも数える。`byte_offset` は入力の先頭を0とし、引用符の二重化や改行を含む元のバイト位置を示す。読み取り開始前の設定エラーでは、どちらも `None` を返す。`can_continue` が `true` のときは次のレコードか正常なEOFへ進める。失敗による終端後は失敗したレコード番号と位置を返す。`Table.load_csv` と `Table.load_csv_with_header` は最初の失敗を返し、全件が有効な場合に完成したテーブルを返す。

**CSV の書込み。** `write_record` は、すべての field が UTF-8 テキストであることを検証する。delimiter、quote、CR / LF を含む field は quote で囲み、内部の quote を二重化する。record 全体を構築し、各上限を確認した後にだけ writer へ追記する。失敗時は部分出力を残さない。正準の行終端は LF である。

**hex。** `LetterCase.Lower` と `LetterCase.Upper` の明示的な tag は、それぞれ `0` と `1` である。`encode` の既定値は小文字である。`decode` は大文字・小文字の digit を受理するが、空白、prefix、奇数桁、hex 以外の digit を暗黙に補正しない。

**JSON の変換と上限。** 深さ・入出力長の上限、重複 key、構文の違反は、安定した `std.encode.json.*` code で拒否する。JSON の非有限数は許可しない。`parse` は `JsonLimits` の上限を strict decode へ写像し、重複 key の拒否を弱めず、owned `Json` を返す。

これらの関数は `Json` を読み書きする。自作の型は、[`std.encode.data`](#自作の型を変換する)の `from_json` と `to_json` で `Json` と変換する。

| JSON resource | 所有する状態と契約 |
| --- | --- |
| `JsonDecoder<T>` | options と終端状態を所有する一意のリソース。parse に失敗した後は終端状態になる。 |
| `JsonEncoder<T>` | write options、出力 buffer、終端状態を所有する一意のリソース。 |

両リソースの release ABI は、stale、二重解放、異なる kind の利用を拒否する。

**JSON の stream 入出力。** `read` は、reader の全入力を `max_input_bytes` 以内で収集し、UTF-8 を検証してから decode する。失敗時に、入力の一部を成功値として返さない。`write` は、全 JSON テキストを `max_output_bytes` 以内で生成してから writer へ一括で commit する。encode、上限、handle の失敗時は部分出力を残さない。

実装注記として、current native v1 の stream pilot は Bytes reader adapter と、出力サイズに上限を持つ writer handle である。一般的な trait callback ABI を未監査の target へ昇格させない。対応範囲は frontend、direct runtime、macOS arm64 LLVM AOT で実測した範囲に限る。JIT、Linux、Windows、Wasm は未監査であり、ある target での実行結果から別の target の対応済み状態を導かない。

## 9. ガイドと実例

目的に応じて次の資料を読む。

| 確認したいこと | 参照先 |
| --- | --- |
| データ交換とスキーマ移行を学ぶ | [Remlプログラミング V11](../../../docs/books/programming/volumes/V11-network-data-exchange.md)の第11〜12章を参照する。 |
