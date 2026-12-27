# `std.encode`

> 正準名: `std.encode`, `std.encode.base64`, `std.encode.binary`, `std.encode.csv`, `std.encode.hex`, `std.encode.json`, `std.encode.manifest`, `std.encode.schema`
>
> 目的: `std.encode.*` の外部表現 API を扱う。本章では、特に `std.encode.manifest` と `std.encode.schema` のモデル・読込・検証・評価契約を定義する。

## 0. 仕様メタデータ

| 項目 | 内容 |
| --- | --- |
| ステータス | 正式仕様 |
| 効果タグ | `@pure`, `effect {diagnostic}`, `effect {config}`, `effect {io}`, `effect {audit}` |
| 正準名 | `std.encode`, `std.encode.base64`, `std.encode.binary`, `std.encode.csv`, `std.encode.hex`, `std.encode.json`, `std.encode.manifest`, `std.encode.schema` |
| 契約参照モジュール | `std.errors.diagnostic`, `std.system.config`, `std.system.audit`, `std.system.inspect`, `std.math`, `std.collections.table` |
| 相互参照 | [`std.system`](../system/reference.md), [`std.db`](../db/reference.md), [`std.parse`](../parse/reference.md), [`std.tools`](../tools/reference.md), [`std.math`](../math/reference.md) |

効果タグ欄は章全体の案内である。各 API に必要な効果は、個別の署名と説明で確認する。たとえば、[§3](#3-stdencodemanifest-側の主要-api)の `load_manifest` は `io` と `config`、[§7.2](#72-infer_schema-と監査根拠)の `infer_schema` は `audit` を要求する。契約参照モジュールの一覧から、すべての API に共通する import や効果の要求を推測しない。

「正式仕様」は文書の区分を表す。処理系・実行方式・target ごとの対応状況は、各 API の実装注記と検証範囲を別に確認する。

## 1. 位置付け

本章は `std.encode` 系列の統合正本章である。外部表現の形式とモデルを定め、実行時設定の有効値決定や migration の運用とは責務を分ける。

| 確認する対象 | 正本 | 本章で扱う範囲 |
| --- | --- | --- |
| Reml manifest | `std.encode.manifest` | `reml.toml` などの外部表現、manifest モデル、読込・検証、DSL metadata、version 整合。§2〜6を参照する |
| schema | `std.encode.schema` | 構造定義、builder、差分、品質評価、統計と評価契約。§7〜8を参照する |
| base64 / binary / CSV / hex / JSON codec | `std.encode.base64`、`std.encode.binary`、`std.encode.csv`、`std.encode.hex`、`std.encode.json` | portable std の表現変換と型付き codec。[ポータブル codec](#ポータブル-codec)を参照する |
| 実行時設定 | [`std.system`](../system/reference.md)の `std.system.config.*` | 有効な設定値と互換モードの解決を同章へ委ねる |
| migration の運用 | [`std.db`](../db/reference.md)の `std.db.migration.*` | 計画、バックアップ、ロールバック、検証実務を同章へ委ねる。論理配置と現行物理互換名の関係は同章§1.1を参照する |

`std.encode.manifest` は Reml manifest モデル専用である。任意の型と TOML の変換には [`std.encode.toml`](#toml-と変換する) を使う。独立 package `reml-official-encode` の `official.encode.toml` は `Json` との変換だけを扱い、日時を読めない。契約は[公式 Encoding Packages](../../plugins/encoding/reference.md)を参照する。

### 1.1 本章の読み方

関心に応じて次の範囲から読む。値の構築、形式の変換、モデルの検証、運用上の処理を読み分ける。

| 知りたいこと | 読む範囲 | 主な内容 |
| --- | --- | --- |
| JSON の値を作り、文字列へ直列化する | [§1.2](#12-stdencodejson-の値構築契約) | `Json` の値構築と `stringify` |
| Reml manifest を扱う | [§2](#2-stdencodemanifest-側の基本構造)〜§6 | manifest モデル、読込、検証、DSL metadata、version 整合 |
| schema を定義・比較・評価する | [§7](#7-stdencodeschema-側の基本データモデル)〜§8.2 | schema モデル、差分、品質評価、統計と高度な操作の候補 |
| ポータブル codec とストリームの寿命を確認する | [ポータブル codec](#ポータブル-codec) | Base64、バイナリ、CSV、16進表記、型付き JSON とストリームの終了条件 |
| 実務の利用例と migration への接続を確認する | [§9](#9-ガイドと実例)・§10 | guide と運用実例、`std.db` 側の責務への導線 |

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

## 2. `std.encode.manifest` 側の基本構造

`reml.toml` 相当の外部表現は、現在は `std.encode.manifest` 名前空間で扱う。言語仕様、DSL metadata、依存関係、ビルド構成を一元管理する manifest モデルは、本章の encode 側責務である。

```reml
type Manifest
type ValidatedConfigManifest

type DslEntry = {
  entry: Path,
  exports: List<DslExportRef>,
  kind: DslCategory,
  expect_effects: Set<EffectTag>,
  allow_prerelease: bool,
  capabilities: List<CapabilityId>,
  summary: Option<string>,
}

pub type DslCategory = string

pub type DslExportRef = {
  name: string,
  signature: Option<DslExportSignature<Json>>,
}
```

| 型 | 役割と公開契約 |
| --- | --- |
| `Manifest` | 読込・更新操作が生成する opaque immutable snapshot |
| `ValidatedConfigManifest` | 構造検証に成功した不変のスナップショット。`prepare_manifest` で作成する |
| `DslEntry` | `@dsl_export` と manifest を接続する中核構造。`std.encode.manifest.dsl` の正本として扱う |
| `DslCategory` | 文字列別名。`language`、`analyzer`、`config`、`runtime_bridge`、`plugin` を正準値とする |
| `DslExportRef` | 利用者が構築できる readonly record。`name` と任意の型付き DSL 署名を保持する |

`DslCategory` は manifest の前方互換性のために拡張値も保持する。未知の値を別のカテゴリへ縮退させない。`capabilities` は、registry 側で検証済みの要求集合を投影した値として扱う。

内部 provider は project / dependencies / dsl / build / registry と runtime metadata を保持する。この Rust/TOML layout は、公開 record ABI ではない。

**実装注記:** 初期の path-backed bridge は narrow adapter であり、path 文字列そのものを `Manifest` の公開表現とはしない。typed immutable snapshot への更新と初期 bridge の違いは、§3の履歴・実装注記を参照する。

実行時 source の優先順位解決は `std.system.config.resolve` 側へ委譲する。manifest の外部表現を読む処理と、実行時の有効値を決める処理を分けて読む。

## 3. `std.encode.manifest` 側の主要 API

次の宣言と表の公開入口は、同じ API を指す。処理の責務を表す区分と、呼び出す API の名前を読み分ける。

```reml
fn load_manifest(path: Path) -> Result<Manifest, Diagnostic>             // `effect {io, config}`
fn validate_manifest(manifest: Manifest) -> Result<(), Diagnostic>      // `@pure`
fn prepare_manifest(manifest: Manifest) -> Result<ValidatedConfigManifest, Diagnostic> // `@pure`
fn as_manifest(validated: ValidatedConfigManifest) -> Manifest            // `@pure`
fn declared_effects(manifest: Manifest, dsl: string) -> Result<Set<EffectTag>, Diagnostic> // `@pure`
fn update_dsl_signature(manifest: Manifest, dsl: string, signature: DslExportSignature<Json>) -> Manifest // `@pure`
fn iter_dsl(manifest: Manifest) -> Iter<(string, DslEntry)>                // `@pure`
```

| 公開入口 | 責務上の区分 | 処理する内容 |
| --- | --- | --- |
| `std.encode.manifest.load_manifest` | `std.encode.manifest.load` | TOML を読み込み、読み込み元のパスを保持する |
| `std.encode.manifest.validate_manifest` | `std.encode.manifest.validate` | 必須フィールド、SemVer、依存バージョン範囲と宣言の形式を検査する |
| `std.encode.manifest.prepare_manifest` | `std.encode.manifest.validate` | 同じ検証を実行し、成功時に検証済みの値を生成する |
| `std.encode.manifest.as_manifest` | `std.encode.manifest.validate` | 検証済みの値を `Manifest` として読み取れるようにする |
| `std.encode.manifest.declared_effects` | `std.encode.manifest.dsl` | manifest 上の DSL metadata にある効果の要求集合を取得する |
| `std.encode.manifest.update_dsl_signature` | `std.encode.manifest.dsl` | manifest 上の DSL 署名 metadata を更新する |
| `std.encode.manifest.iter_dsl` | DSL エントリの走査 | `(string, DslEntry)` を返す iterator。§2のモデルと合わせて読む |

読み込み後の `Manifest` は必須項目の不足や不正なバージョンを含みうる。構造検証はマニフェストのスナップショットだけを使う。参照先ファイルの確認、ソースの公開宣言との照合、その実行で得られた権限の確認は、CLIが後続の段階で行う。パッケージ管理側の `ValidatedManifest` も固有の検証を通過した不変値として扱う。 [CLIでの検証順](../../../tools/reml/reference/package-manager-cli.md#21-ロードシーケンス) [パッケージ管理の検証済み型](../../../runtime/profiles/package/reference.md#マニフェストから依存を解決する)

`reml new` が書き出す `lite` と `minimal` は、`project.stage` のテンプレート識別子として受理する。効果と権限の成熟度には `experimental`、`beta`、`stable` を使う。

**履歴（2026-04-11）:** 最初の fixed pipeline は、[std-canonical-encode-manifest-load-validate-smoke.reml](../../../tests/examples/runtime_smoke/std-canonical-encode-manifest-load-validate-smoke.reml) と [std-canonical-encode-manifest-dsl-fixed-smoke.reml](../../../tests/examples/runtime_smoke/std-canonical-encode-manifest-dsl-fixed-smoke.reml) を検証の起点とする path-backed narrow bridge だった。当時は、成功 payload の path を query ごとに再読込し、`iter_dsl` も collect できることだけを保証していた。この記録を、現在の公開 `Manifest` 表現や完全な `DslEntry` provider の証拠には数えない。

**履歴（2026-09-11）:** bridge は、`load_manifest` の成功 payload を generic ARC で所有する typed immutable `Manifest` snapshot へ変更した。`declared_effects` と `iter_dsl` は snapshot と DSL 名を boxed `reml_value` として借用して使い、query 中に filesystem を再読込しない。`declared_effects` は owned `Set<EffectTag>` または型付き `Diagnostic` を返し、`iter_dsl` は安定した DSL 名順で完全な `(Str, DslEntry)` を構築する。当時は、この2つの query だけを canonical direct-native provider へ昇格し、load / validate / update の v3 execution route は後続判断まで unsupported としていた。

**実装注記（現在の source 定義）:** 主要APIは DirectNative として登録し、対応する versioned symbol を用意する。 [正準カタログ](../../../libraries/std/encode/api/values.rs) [LLVMの生成ルート](../../../compiler/backend/llvm/src/generated/stdlib_v3/encode.rs) [ランタイムABI](../../../runtime/src/manifest_abi.rs)

### 3.1 `declared_effects` の canonical tag ガイドライン

`declared_effects` に記述する値は、公開面で安定している canonical `EffectTag` に限る。代表例は `runtime.async`, `runtime`, `audit`, `diagnostic`, `ffi`, `syscall.libc`, `abi.gnu`, `abi.gnu.versioned` である。

| 確認すること | 規則 |
| --- | --- |
| タグの名前 | capability descriptor が公開する canonical tag を使う。capability alias に由来する表記ゆれ（`io.async`, `core.async.*` など）は避ける |
| 申告する集合 | capability descriptor の primary / auxiliary effect scope を過少申告してはならない。差分検証はこの集合を基準にする |
| 依存グラフ制約 | `depends_on(...)` は `declared_effects` に書かず、診断や監査 metadata で表現する |

`unicode.casefold.simple` / `unicode.casefold.full` のような exact capability を直接扱う場合も、`declared_effects` では `unicode.casefold`, `unicode.casefold.single_scalar`, `unicode.casefold.multi_scalar` のような canonical tag 群を優先する。内部 helper tag には依存しない。

## 4. manifest / schema version 互換

`project.version` と `Schema.version` の整合確認は、manifest 側の形式契約と schema 側の外部表現契約を接続する規約として扱う。

`Schema.version = None` の場合に限り、この version 整合チェックをスキップする。schema に version がある場合は、次の両方を満たさなければならない。

1. manifest と schema の `major` が一致する。
2. SemVerの優先順位で `project.version >= schema.version` である。3つの数値成分を持つ `SchemaVersion` は正式版として扱う。マニフェストのプレリリース識別子は順序に含め、ビルドメタデータは順序に影響しない。

マニフェストが `1.2.3-rc.1` のとき、スキーマ `1.2.2` は両条件を満たし、`1.2.3` は第2条件で拒否される。マニフェスト `1.2.3+release.2` とスキーマ `1.2.3` は同じ優先順位を持つ。メジャー成分が異なる場合は第1条件で拒否する。

| コード | 条件 | メタデータ |
| --- | --- | --- |
| `config.project.version_invalid` | `project.version` を SemVer として解析できない | `manifest_version`, `schema_name`, `version_mismatch = "parse_error"` |
| `config.schema.version_incompatible` | major 不一致または Schema 側が新しい | `manifest_version`, `schema_version`, `schema_name`, `version_mismatch ∈ {"major","schema_ahead"}` |

共通判定は `std.encode.manifest.validate` と `std.encode.schema.model` の接続規約である。上の診断 metadata と、監査ログのキーを読み分ける。監査ログでは `config.schema_name`, `config.schema_version`, `config.version_reason` を KPI として扱う。

## 5. DSL・manifest 連携

DSL 属性と manifest の記述は、次の条件で照合する。

| 確認する対象 | 契約 |
| --- | --- |
| カテゴリの照合 | `dsl.<name>.kind` を明記した場合に、ソースの `@dsl_export(category: ...)` と照合する |
| 効果の照合 | `dsl.<name>.expect_effects` を明記した場合に、ソースの `@dsl_export(allows_effects: ...)` と照合する |
| 効果の不一致 | `manifest.dsl.effect_mismatch` を返し、マニフェストの項目とソース側の宣言位置を示す。明示した空の `expect_effects` は効果がないことを要求する |
| Stage 昇格・prerelease 許可 | capability 要件と一緒に検証する |

カテゴリと効果の照合条件は省略できる。公開メタデータには、型と効果の検査を通ったソースの宣言値を使う。

CLIとLSPは同じ公開契約の照合を行う。不一致の診断では、`manifest_dsl` を段階とし、DSL名と公開入口名、マニフェストが要求する値、ソースが宣言した値を保持する。LSPは対応するソース宣言を指し、関連情報から `reml.toml` の項目に移動できる。ソースを開くか更新したときにマニフェストを読み込み、実行環境の権限・Stage・資源上限が未確認であることを示す。実行CLIの監査では同じ診断を `execution.dsl.diagnostic` に記録する。

本節は manifest 側の整合を扱う。実行時の source merge や profile 解決は `std.system.config` を参照する。manifest 上の宣言の一致と、実行時の設定解決を読み分ける。

### DSL の公開情報と成果物

compiler内部の正準wireは`reml.dsl-export/1`の`DslExportDescriptor`であり、`schema_version`、`declaration_kind`、`public`、`version`はdescriptor projectionが管理する。

これらをsource recordの必須fieldへ混入しない。

source attribute、manifestの`dsl.*.exports[*].signature`、MIRの`dsl_exports[]`、CLIの`summary.stats.dsl_exports`、LSPのexperimental discovery capabilityは、この共通descriptorのschema identityへ接続する。

すべての表現が同じfield配置を持つという意味ではない。

マニフェストを指定して出力するMIRでは、コンパイルするソースのうち、各DSLの `entry` と `exports` が指す公開入口を `dsl_exports[]` に記録する。`type` には型検査で確定した型を出力する。パーサーを返す関数なら `() -> Parser<int>` のように引数と戻り値の型を出力し、実行グラフを返す関数は `declaration_kind` を `execution_graph` とする。CLIの診断要約では、ソースの公開候補を `summary.stats.dsl_exports` から確認できる。

effects/capabilitiesは辞書順かつ重複なしに正規化する。

**manifest付きcheckの拒否。** 公開性とdescriptorの比較で使う診断を、次に分ける。

| 不一致 | 診断 |
| --- | --- |
| exportがない、属性がない、非公開 | `config.dsl.export_missing`、`config.dsl.export_missing_attribute`、`config.dsl.export_not_public` |
| category | `config.dsl.export.category_mismatch` |
| version | `manifest.dsl.version_mismatch` |
| 許可効果、要求Capability | `manifest.dsl.effect_mismatch`、`manifest.dsl.capability_mismatch` |
| Stage境界 | `manifest.dsl.stage_mismatch` |

これらの不一致は拒否し、成功した実行用artifactとして扱わない。

旧説明の`E1301` / `E1302`は将来導入候補であり、上表の現行の比較診断を置き換える案内にしない。

潜在効果と`allows_effects`の包含・graph境界は[DSL エクスポートの効果境界](../../../spec/boundaries/dsl.md#dsl_export_effects)で定める。

metadata比較による`manifest.dsl.effect_mismatch`と、実際の効果の違反を同じ検査とみなさない。

**実装との照合。** 現行frontendには、Parser/ExecutionGraphという型条件を満たさないIntの関数・constもdescriptorを生成して受理するF22が残る。

潜在効果と許可集合・診断の対応はF79、旧capabilities引数の扱いは[効果と Capability](../../../spec/control/effects.md)と[属性契約](../../../spec/compile-time/attributes.md)の説明差も含めて照合中である。

metadata一致だけでこれらの残件を解決済みにしない。

## 6. system / schema との境界

| 本章から委ねる処理 | 参照先 | 責務の境界 |
| --- | --- | --- |
| 互換モード、source 解決、実行時反映、config diff、`parse_yaml_stream` | [`std.system`](../system/reference.md)の `std.system.config.*` | 実行時設定の解決・反映と関連処理を同章で定める |
| migration plan | [`std.db`](../db/reference.md)の `std.db.migration.*` | migration の運用計画を同章で定める |

本章は `std.encode.manifest.*`、`std.encode.schema.*` と、[ポータブル codec](#ポータブル-codec) の正本章である。外部表現とモデル・codec の契約は本章を、実行時の設定解決や migration の運用は上の参照先を読む。

## 7. `std.encode.schema` 側の基本データモデル

schema モデル、差分、品質評価、統計は、現在は `std.encode.schema` 名前空間で扱う。本章の schema 側責務は、構造定義と評価契約を定義する点にある。

```reml
type Schema<T>
type ChangeSet
type ColumnStats
type QualityReport
type DataError
type SchemaVersion
type CompatibilityResult
```

| 型 | 役割 |
| --- | --- |
| `Schema<T>` | データ構造の整合性と進化規則を表す |
| `ChangeSet` | schema diff、review、監査で共有する交換形式。正準的には `std.encode.schema.diff` 側で扱う |
| `ColumnStats` | 列の統計を保持する。個別の統計契約は§8.1で定める |
| `QualityReport` | schema 検証、統計、評価結果をまとめる上位構造 |
| `DataError` | `QualityError` / `Diagnostic` を情報損失なく正規化する encode 診断 carrier |
| `SchemaVersion` | semantic-version の3成分を保持する |
| `CompatibilityResult` | 互換可否、必要な version bump、判定理由を情報損失なく保持する |

`ChangeSet`、`ColumnStats`、`DataError`、`SchemaVersion`、`CompatibilityResult` は、操作が生成する opaque immutable snapshot である。これらの raw record layout を公開 ABI にしない。`SchemaVersion` と `CompatibilityResult` は操作による生成専用である。

`ChangeSet` の正準 provider は、encode schema plan が利用する data change-set model である。差分側の責務区分と、個別 API の返値型を読み分ける。[§8](#8-stdencodeschema-側の差分品質統計契約)では `diff` が `SchemaDiff<T>`、`plan` が `ChangeSet` を返す。この2つの返値型を同じ型として扱わない。

### 7.1 構築 API と命名対応

| 仕様上の呼称 | 実装正準 | 備考 |
| --- | --- | --- |
| `column` | `FieldBuilder::new(...).finish()` | 旧表記は薄い wrapper として扱う |
| `SchemaRecord` | `Schema` + `Schema.fields` | 実体は `Schema` と `fields` map |
| `TypeRef` | `SchemaDataType` | 参照型 / 配列型 / Map 型を含む |

`SchemaRecord<T>` は `Schema<T>` と同じ immutable snapshot identity を指す意味 alias であり、独立した runtime layout を持たない。表の `fields` map は実装上のモデルの対応を表すもので、公開 field ではない。

`TypeRef<T>` は、runtime `SchemaDataType` の primitive / list / map / enum / object / reference / any graph を情報損失なく保持する、操作生成専用の opaque descriptor である。任意の文字列として扱わず、raw 文字列や record literal からの構築も許可しない。

```reml
fn schema<T>(name: string, build: (SchemaBuilder<T>) -> ()) -> Schema<T>         // `@pure`

type SchemaBuilder<T>

impl<T> SchemaBuilder<T> {
  fn field<U>(self, name: string, ty: TypeRef<U>, default: Option<U>) -> Self
  fn optional<U>(self, name: string, ty: TypeRef<U>) -> Self
  fn compute<U>(self, name: string, f: (T) -> U) -> Self
  fn when(self, pred: (T) -> bool, patch: Patch<T>) -> Self
  fn finalize(self) -> Schema<T>
}
```

`SchemaBuilder<T>` の所有権は、次のように扱う。

| 対象 | 契約 |
| --- | --- |
| builder の生成 | unique mutable builder owner であり、raw record literal からは構築できない |
| self を消費する method | owner を次の builder へ移す |
| `finalize` | `Schema<T>` へ一度だけ移送する。この移送を行うのは `finalize` だけである |
| 内部 `fields` map | 公開 field ではない |

`SchemaBuilder` / `FieldBuilder` は `std.encode.schema.build` 側の正準入口である。`Patch<T>` は条件付き更新ルールであり、宣言的 validation と migration 下準備の両方に使う。

ネイティブの既存 patch・migration fixture では、`Schema.schema` に `AuditEnvelope#field=trace_id:string` のような互換 descriptor を渡してフィールドを構築する。この表記は既存の検証入力を読む経路である。
以下は当時の検証範囲と証拠を保持した履歴である。履歴中の「current contract」は記録の日付時点を指し、現在の公開契約や全 target の対応範囲へ読み替えない。

<details>
<summary>2026-04-09のbuild lane検証履歴</summary>

2026-04-09 時点の最初の fixed pipeline owner は [std-canonical-encode-schema-build-smoke.reml](../../../tests/examples/runtime_smoke/std-canonical-encode-schema-build-smoke.reml) である。current contract は `Schema.schema("Name", _builder => ())` の build lane に限定し、当時の出力名は [スキーマ構築の記録](../decisions/smoke-history.md#stdencode) を参照する。

</details>

### 7.2 `infer_schema` と監査根拠

```reml
fn infer_schema<T>(samples: Iter<Json>) -> Result<Schema<T>, DataError>                    // `effect {audit}`
```

| 確認する対象 | 契約 |
| --- | --- |
| 入力と推論結果 | JSON object のサンプルから field 構造を返す |
| 空入力・object以外のroot sample | 安定した `DataError` とする |
| `SchemaRecord<T>` | `Schema<T>` の意味 alias であり、実行時 carrier を増やさない |

`infer_schema` は `effect {audit}` を要求する。暗黙の型昇格や欠損値の扱いを監査面から追跡できることが必須である。監査ログには `data.inference.sample_count`, `data.inference.nullability`, `data.inference.numeric_promotions`, `data.inference.enum_candidates` を記録し、推論経路を再現可能にする。

## 8. `std.encode.schema` 側の差分・品質・統計契約

```reml
pub type SchemaDiff<T> = {
  added: List<Field<T>>,
  removed: List<Field<T>>,
  modified: List<FieldChange<T>>,
}

pub type MetricPoint<T> = {
  name: string,
  value: T,
  timestamp: Timestamp,
  tags: Map<string, string>,
  audit_id: Option<string>,
}

fn diff<T>(old: Schema<T>, new: Schema<T>) -> SchemaDiff<T>                    // `@pure`
fn apply_patch<T>(schema: Schema<T>, patch: Patch<T>) -> Schema<T>             // `@pure`
fn plan<T>(old: Schema<T>, new: Schema<T>) -> ChangeSet                        // `@pure`
```

`diff` と `apply_patch` は `std.encode.schema.diff` 側の責務である。`plan` は migration 実務へ `ChangeSet` を受け渡す接続 API として扱う。

この `plan` は、上の署名どおり schema の比較結果を `ChangeSet` として受け渡す入口である。migration の運用計画、検証、実行、rollback の責務は、§10に従って `std.db` 側へ委ねる。

| 型 | 構築と値の契約 |
| --- | --- |
| `SchemaDiff<T>` | 操作生成専用の readonly record。raw record literal からは構築できない |
| `MetricPoint<T>` | 操作生成専用の readonly record。raw record literal からは構築できない。`T` は値 payload の静的型である |

runtime diagnostics 側の `MetricValue` は、`MetricPoint<T>` との間で情報を保存する adapter として扱う。

`MigrationRiskLevel` の正準名は `None | Low | Medium | High | Critical` である。migration の運用判断自体は `std.db.migration` を参照する。

以下の履歴は、各日付に確認した操作・入力・projection と証拠を保持する。履歴中の「current contract」は当時の範囲を指す。各記録を、すべての型・実行方式・target の検証へ広げない。

<details>
<summary>2026-04-09のplan検証履歴</summary>

2026-04-09 時点の第 2 fixed pipeline owner は [std-canonical-encode-schema-plan-smoke.reml](../../../tests/examples/runtime_smoke/std-canonical-encode-schema-plan-smoke.reml) である。current contract は `Schema.plan(old, new)` が `ChangeSet` bridge を通じて added-field 1 件の差分を返せるところまでに限定し、当時の出力名は [フィールド追加の計画の記録](../decisions/smoke-history.md#stdencode) を参照する。

</details>

<details>
<summary>2026-04-10のdiff・field projection検証履歴</summary>

2026-04-10 時点の第 3 fixed pipeline owner は [std-canonical-encode-schema-diff-smoke.reml](../../../tests/examples/runtime_smoke/std-canonical-encode-schema-diff-smoke.reml)、`std-canonical-encode-schema-diff-removed-smoke.reml`、`std-canonical-encode-schema-diff-changed-smoke.reml`、[std-canonical-encode-schema-diff-changed-projection-smoke.reml](../../../tests/examples/runtime_smoke/std-canonical-encode-schema-diff-changed-projection-smoke.reml)、`std-canonical-encode-schema-diff-required-projection-smoke.reml`、`std-canonical-encode-schema-diff-description-projection-smoke.reml` である。current contract は `Schema.diff(old, new)` が `SchemaDiff` 専用 payload を通じて added-field / removed-field / changed-field 各 1 件の差分を返せ、changed では `attributes` と `previous/current.data_type` に加えて `previous/current.required` と `previous/current.description` の source-level projection まで固定する。native `reml_field_access` を含む bridge 更新は [build.rs](../../../runtime/build.rs) から native archive を自動再生成する前提で運用し、build script は `DEBUG` を native `make` へ伝播させず、必要時は Homebrew 系 `PCRE2_PREFIX` を自動検出する。当時の出力名は [記述変更の差分の記録](../decisions/smoke-history.md#stdencode) を参照する。

</details>

<details>
<summary>2026-04-11のpatch・合成・競合検証履歴</summary>

2026-04-11 時点の第 4 fixed pipeline owner は [std-canonical-encode-schema-apply-patch-smoke.reml](../../../tests/examples/runtime_smoke/std-canonical-encode-schema-apply-patch-smoke.reml)、[std-canonical-encode-schema-apply-set-required-smoke.reml](../../../tests/examples/runtime_smoke/std-canonical-encode-schema-apply-set-required-smoke.reml)、`std-canonical-encode-schema-apply-replace-field-type-smoke.reml`、`std-canonical-encode-schema-apply-set-description-smoke.reml`、`std-canonical-encode-schema-apply-combine-patches-smoke.reml`、[std-canonical-encode-schema-apply-conflicting-required-smoke.reml](../../../tests/examples/runtime_smoke/std-canonical-encode-schema-apply-conflicting-required-smoke.reml)、[std-canonical-encode-schema-apply-replace-field-type-conflict-smoke.reml](../../../tests/examples/runtime_smoke/std-canonical-encode-schema-apply-replace-field-type-conflict-smoke.reml)、[std-canonical-encode-schema-apply-set-description-conflict-smoke.reml](../../../tests/examples/runtime_smoke/std-canonical-encode-schema-apply-set-description-conflict-smoke.reml)、`std-canonical-encode-schema-apply-left-nested-combine-smoke.reml`、[std-canonical-encode-schema-apply-left-nested-four-item-combine-smoke.reml](../../../tests/examples/runtime_smoke/std-canonical-encode-schema-apply-left-nested-four-item-combine-smoke.reml) である。current contract は `Schema.identity_patch()` が最小 `Patch<T>` owner を返し、さらに `Schema.set_required(field_name, required)`、`Schema.replace_field_type(field_name, next_type)`、`Schema.set_description(field_name, description)` が non-identity patch constructor として使えるところまでを含む。`Schema.combine_patches(left, right)` は最小 multi-operation constructor であり、2 つの patch を左から右へ順に適用する current contract を持つ。`Schema.apply_patch(schema, patch)` は identity patch、required patch、field type patch、description patch、二項合成 patch、left-nested 3 項合成 patch、`identity_patch` を含む left-nested 4 項合成 patch を解釈できる。description patch の current nullable surface は `Option<string>` に限定し、canonical dedicated smoke では `Schema.set_description("trace_id", None)` を通して null 経路を固定する。combine lane の canonical smoke は `Schema.combine_patches(Schema.set_required(...), Schema.set_description(...))` を使い、`required + description` の 2 属性差分を 1 patch handle で通す。required conflict lane の canonical smoke は `Schema.combine_patches(Schema.set_required("trace_id", true), Schema.set_required("trace_id", false))` を使い、同一 field の同一属性更新で `right` が勝つ current contract を fixed pipeline owner にする。replace-field-type conflict lane の canonical smoke は `Schema.combine_patches(Schema.replace_field_type("trace_id", "String"), Schema.replace_field_type("trace_id", "int"))` を使い、同一 field の同一 `data_type` 更新で `right` が勝つ current contract を fixed pipeline owner にする。set-description conflict lane の canonical smoke は `Schema.combine_patches(Schema.set_description("trace_id", None), Schema.set_description("trace_id", Some("CurrentTraceId")))` を使い、同一 field の同一 `description` 更新で `right` が勝つ current contract を fixed pipeline owner にする。left-nested lane の canonical smoke は `Schema.combine_patches(Schema.combine_patches(a, b), c)` を使い、`set_required` + `set_description` + `replace_field_type` の 3 項が source 記述順に適用される current contract を fixed pipeline owner にする。left-nested 4 項 lane の canonical smoke は `Schema.combine_patches(Schema.combine_patches(Schema.combine_patches(a, Schema.identity_patch()), b), c)` を使い、単位元性を保ったまま `set_required` + `set_description` + `replace_field_type` の 3 項が source 記述順に適用される current contract を fixed pipeline owner にする。runtime 単体では `schema_apply_patch_set_required_updates_field` / `schema_apply_patch_set_required_is_visible_via_diff_bridge` / `schema_apply_patch_replace_field_type_updates_field` / `schema_apply_patch_replace_field_type_is_visible_via_diff_bridge` / `schema_apply_patch_replace_field_type_conflict_right_wins` / `schema_apply_patch_replace_field_type_conflict_is_visible_via_diff_bridge` / `schema_apply_patch_set_description_updates_field` / `schema_apply_patch_set_description_is_visible_via_diff_bridge` / `schema_apply_patch_set_description_conflict_right_wins` / `schema_apply_patch_set_description_conflict_is_visible_via_diff_bridge` / `schema_apply_patch_combine_patches_applies_left_then_right` / `schema_apply_patch_combine_patches_is_visible_via_diff_bridge` / `schema_apply_patch_combine_patches_right_wins_on_required_conflict` / `schema_apply_patch_combine_patches_required_conflict_is_visible_via_diff_bridge` / `schema_apply_patch_left_nested_combine_applies_three_operations_in_order` / `schema_apply_patch_left_nested_combine_is_visible_via_diff_bridge` / `schema_apply_patch_left_nested_four_item_combine_preserves_identity` / `schema_apply_patch_left_nested_four_item_combine_is_visible_via_diff_bridge` で current effect を固定する。generated binary lane は `schema -> apply_patch(...) -> diff` の接続までを確認する。当時の出力名は [競合する記述変更の適用の記録](../decisions/smoke-history.md#stdencode) を参照する。

</details>

### 8.0.1 `Patch<T>` compose law

`std.encode.schema.apply_patch` の patch 合成則（compose law）は、2026-04-10 時点では次の4規則を正本とする。

| 規則 | 適用したときの効果 |
| --- | --- |
| 単位元 | `Schema.identity_patch()` は左単位元かつ右単位元である。`Schema.apply_patch(schema, Schema.identity_patch()) = schema` が成り立つ。`Schema.combine_patches(Schema.identity_patch(), patch)` と `Schema.combine_patches(patch, Schema.identity_patch())` は、どちらも `patch` と同じ効果を持つ。 |
| 適用順序 | `Schema.combine_patches(left, right)` は、`left` を適用した結果へ `right` を適用する逐次合成である。評価順序はソースの記述順と一致し、右から左へは解釈しない。 |
| 同じ属性の競合 | 同じフィールドの同じ属性を更新する場合は、後に適用する `right` 側を採用する（後勝ち）。 |
| 異なる属性の保持 | 同じフィールドでも、更新する属性が異なれば競合とは見なさず、両方を保持する。 |

最後の規則の例として、`set_required("trace_id", false)` と `set_description("trace_id", None)` を合成すると、`required` と `description` の両方の差分が結果の schema に反映される。

独立した変更を統合するときは `merge_patches` を使う。各入力が最終的に指定する値を、適用前にフィールドと属性ごとに照合する。同じ指定と異なる属性の指定は一つのパッチにまとめられる。同じ属性に異なる値が残る場合は、左右の指定を持つ `PatchConflict` を返す。どちらかの入力が順序付き合成の結果であれば、その入力内の最後の指定を照合する。

```reml
fn merge_patches<T>(left: Patch<T>, right: Patch<T>) -> Result<Patch<T>, PatchConflict>

type PatchConflict =
  | Required(string, bool, bool)
  | FieldType(string, string, string)
  | Description(string, Option<string>, Option<string>)
```

各構築子の引数はフィールド名、左の値、右の値の順である。`FieldType` の値には `replace_field_type` が適用する正準の `int` または `String` が入る。複数の競合がある場合はフィールド名の辞書順で最初の競合を返し、同じフィールド内では型、必須性、説明の順で確認する。

この4規則は、上記時点の runtime 実装と fixed pipeline の検証対象に一致する最小の合成則である。一般的な patch のリスト、builder、`combine_many` の契約までは定めない。3項以上の合成は、現時点では `Schema.combine_patches(Schema.combine_patches(a, b), c)` のような左結合のネストで表現できる範囲に留める。専用 API や追加の合成則は、別の判断で導入する。

### 8.1 品質・統計

`ColumnStats` は最小値、最大値、null 率、重複率などの指標を保持する。`QualityReport` は、schema 検証、統計、migration 前後の評価結果をまとめる上位構造である。診断出力との接続は [`std.system`](../system/reference.md) と整合させる。

```reml
pub type DataQualityRule<T> = {
  name: string,
  description: string,
  validator: (T) -> Result<(), QualityViolation>,
  severity: QualitySeverity,
}

pub type Field<T> = {
  data_type: TypeRef<T>,
  description: Option<string>,
  name: string,
  required: bool,
}

pub type FieldAttribute = string

pub type FieldChange<T> = {
  name: string,
  previous: Field<T>,
  current: Field<T>,
  attributes: List<FieldAttribute>,
}

pub enum QualitySeverity = Info | Warning | Error | Critical

pub type QualityViolation = {
  diagnostic: Diagnostic,
}

fn validate_data_quality<T>(data: Iter<T>, rules: List<DataQualityRule<T>>) -> QualityReport // `@pure`
fn auto_fix_quality_issues<T>(data: T, rules: List<DataQualityRule<T>>) -> Result<T, DataError>
fn validate_with_profile<T>(schema: Schema<T>, incoming: Iter<T>, profile: Profile) -> Result<ValidationReport, Diagnostic>
fn emit_metrics(name: string, payload: MetricsPayload) -> Result<(), Diagnostic>
fn update_stats(column: ColumnStats, values: Iter<Json>) -> Result<ColumnStats, Diagnostic> // `@pure`
fn merge_stats(left: ColumnStats, right: ColumnStats) -> ColumnStats                        // `@pure`
fn as_metric(points: ColumnStats) -> List<MetricPoint<float>>                               // `@pure`
```

**公開型の構築と情報保持。** 次の区別に従う。

| 型 | 公開契約 |
| --- | --- |
| `DataQualityRule<T>`、`DslEntry` | 利用者が構築できる readonly record。runtime 固有の auto-fix closure と `expect_effects_stage` は公開フィールドに含めない。 |
| `Field<T>`、`FieldChange<T>` | schema builder / diff が生成する readonly record。raw record literal からは構築できない。runtime の追加フィールドは内部モデルに留める。 |
| `FieldAttribute` | 正準値は `data_type`、`required`、`description`、`default_value`、`examples`、`rules`、`metadata` の7文字列だけ。未知の値を別の値へ置き換えない。 |
| `QualityViolation` | operation または validator が生成する readonly な診断 record。`Diagnostic` を内包し、runtime の `code/message` 表現は adapter で `Diagnostic` へ正規化する。validator が返す違反は CLI の終了コード決定に使う。 |

`QualitySeverity` は `QualitySeverity.Info`、`QualitySeverity.Warning`、`QualitySeverity.Error`、`QualitySeverity.Critical` の4構築子を持つ閉じた和型である。内部タグは順に0〜3とする。

**操作の責務と結果の接続。** API ごとに次を定める。

| API | 責務・契約 |
| --- | --- |
| `validate_data_quality`、`auto_fix_quality_issues` | `std.encode.schema.quality` の責務。 |
| `validate_with_profile` | `ValidationReport.audit_id` を CLI JSON と監査イベントで共有する。 |
| `emit_metrics("data.validation", ...)` | `latency_ms`、`throughput_per_min`、`error_rate`、`last_audit_id`、`custom.profile` の5項目を同時に送る運用を正準とする。 |
| `update_stats` | 重複した histogram bucket を検出した場合は `data.stats.invalid_bucket` を返す。 |
| `merge_stats`、`as_metric` | `std.encode.schema.stats` の責務。 |

### 8.2 advanced schema ops candidate

本節は、H1 / H3 sample に由来する advanced schema 操作の候補群を扱う。現在の仕様では、以下の署名と個別契約を `std.encode.schema.*` に置く。末尾の deferred 操作とは区別して読む。

```reml
fn check_compatibility(old: SchemaVersion, new: SchemaVersion) -> CompatibilityResult
fn auto_version_schema<T>(old: Schema<T>, new: Schema<T>) -> Result<SchemaVersion, SchemaVersionError>
fn project_schema<T>(schema: Schema<T>, fields: List<string>) -> Schema<T>
fn union_schemas<T>(schemas: List<Schema<T>>) -> Schema<T>
fn intersect_schemas<T>(schemas: List<Schema<T>>) -> Option<Schema<T>>
fn map_schema<T, U>(from: Schema<T>, to: Schema<U>, mapping: FieldMapping) -> Result<Schema<U>, MappingError>
fn transform_data<T, U>(data: T, from_schema: Schema<T>, to_schema: Schema<U>) -> Result<U, TransformError>
fn prepare_mapping<T, U>(from: Schema<T>, to: Schema<U>, mapping: FieldMapping, converters: List<FieldConversion>, read: (T) -> Result<Json, string>, write: (Json) -> Result<U, string>) -> Result<ValidatedMapping<T, U>, MappingError>
fn apply_mapping<T, U>(mapping: ValidatedMapping<T, U>, input: T) -> Result<U, TransformError>
```

**version と互換性。** `check_compatibility` と `auto_version_schema` は schema の version 管理・互換性判定を担う。migration 実務 API には含めない。

| `check_compatibility` の比較結果 | 判定 |
| --- | --- |
| version が逆行する | incompatible |
| major が増加する | breaking |
| minor が増加する | backward-compatible |
| patch が増加する、または同一 version である | compatible |

`auto_version_schema` は旧スキーマの版を基準に採番する。旧スキーマに版がなければ `0.1.0` を基準とする。候補スキーマの版指定は内容の比較に含めない。各成分は0から4,294,967,295までの整数である。

| schema の差分 | 選択する更新 |
| --- | --- |
| 必須フィールドの追加、フィールドの削除、既存フィールドの型・必須性の変更 | majorを増やし、minorとpatchを0にする |
| 任意フィールドの追加 | minorを増やし、patchを0にする |
| 説明・metadataなどの変更 | patchを増やす |
| 内容が同一 | 基準の版を返す |

増やす成分が上限に達している場合は、読み取り専用の `SchemaVersionError` を返す。`component: string` は `major`、`minor`、`patch` のいずれかで、`version: string` は基準の版を `major.minor.patch` で保持する。内容が同一なら上限の版も成功する。現行の公開署名と `check_compatibility` に渡す `SchemaVersion` の所有形式はネイティブABI v2を使う。

**schema の集合操作。** `project_schema`、`union_schemas`、`intersect_schemas` が担う。

- `project_schema` は入力 schema の正準フィールド順を維持する。未知のフィールドは無視し、重複指定は1フィールドへまとめる。
- `union_schemas` は、空入力なら `Union` という名前の空 schema を返す。同名フィールドの型が衝突した場合は `Any` へ、一部の schema にしかないフィールドは optional へ、決定的にまとめる。

**スキーマの対応表と値の変換。** 公開レコードのフィールド順は記載順に固定する。

| 型 | フィールドと構築の制約 |
| --- | --- |
| `FieldMapping` | `{ description: string }` の宣言的な mapping descriptor。 |
| `FieldConversion` | `{ convert: (Json) -> Result<Json, string>, source: string, target: string }`。対応表の1規則に変換関数を指定する。 |
| `ValidatedMapping<T, U>` | `prepare_mapping` が生成する不透明型。検証済みの規則と型付きの入出力関数を保持する。 |
| `MappingError` | `{ code: string }` の読み取り専用レコード。 |
| `TransformError` | `{ code: string, field: Option<string>, reason: string }` の読み取り専用レコード。`field` は失敗した変換先のフィールド名を保持する。 |

`FieldMapping.description` は `source -> target` を1規則とし、複数規則を `,` で区切る。空の名前、source の重複、target の重複、from 側に存在しない source、to 側に存在しない target は、それぞれ安定した `MappingError.code` で拒否する。

`map_schema` は対応表の構文と参照先を検証し、成功時に入力から独立した `Schema<U>` のスナップショットを返す。

`transform_data` の現行契約は、フィールド名と型が一致する同型（isomorphic）の schema 間に限定する。成功時は入力値を retain した owned alias として返す。失敗は `TransformError.code` に次のように保存する。

| 失敗条件 | code |
| --- | --- |
| schema が一致しない | `data.schema.transform.incompatible_schema` |
| from / to の handle が不正である | それぞれ `data.schema.transform.invalid_from` / `data.schema.transform.invalid_to` |

`prepare_mapping` の呼び出しに文字列リテラルを含む対応表レコードを直接渡し、`T` または `U` のフィールドが型から確定する場合は、その側に存在しないフィールド名を型検査で診断する。実行時にも構文、フィールド名、重複を検証する。必須の変換先フィールドには、対応する必須の変換元フィールドか、型に適合する既定値を必要とする。型が異なるフィールド同士を対応させる場合は、変換関数を必ず指定する。変換関数を登録できるのは対応表にある規則ごとに1つである。

| `prepare_mapping` の検証で失敗する条件 | `MappingError.code` |
| --- | --- |
| 対応表の構文が不正 | `data.schema.mapping.invalid_syntax` |
| 変換元または変換先のフィールド名が重複 | `data.schema.mapping.duplicate_field` |
| 参照した変換元または変換先のフィールドが存在しない | `data.schema.mapping.source_missing` または `data.schema.mapping.target_missing` |
| 必須の変換先フィールドを埋められない | `data.schema.mapping.required_target_unfilled` |
| 変換先の既定値がフィールド型に適合しない | `data.schema.mapping.invalid_target_default` |
| 異なるフィールド型に対する変換関数がない | `data.schema.mapping.conversion_required` |
| 変換関数が対応表にない規則を参照するか、同じ規則に重複している | `data.schema.mapping.unmapped_conversion` または `data.schema.mapping.duplicate_conversion` |

`apply_mapping` は、保持している `read` で `T` の値を JSON オブジェクトにし、対応表に従って変換先のオブジェクトを作る。変換関数の指定がない同型の値はそのまま該当フィールドに移す。指定のある規則では変換関数の戻り値を使い、変換先のフィールド型に適合することを確認する。日付と時刻は JSON 文字列、バイト列は `0` から `255` の整数配列、マップは JSON オブジェクトとして扱う。整数・数値・真偽値のマップキーには、対応する値を表す文字列を使う。参照型には JSON オブジェクトを使い、その内容は入出力関数が扱う。

変換元の任意フィールドが欠けている場合と、対応のない変換先フィールドには、指定のある既定値を使う。値も既定値もない任意フィールドは省く。最後に `write` で JSON オブジェクトから `U` を組み立てる。同じ `ValidatedMapping<T, U>` を複数の入力に再利用できる。

フィールドの検査や変換が失敗した場合は、その変換先名を `TransformError.field` に、失敗理由を `reason` に入れる。変換関数が返す `Err` は `data.schema.transform.conversion_failed` となり、その文字列を理由に保持する。`read` と `write` が返す失敗は `data.schema.transform.read_failed` と `data.schema.transform.write_failed` を使い、`field` は `None` となる。`transform_data` のスキーマ単位の失敗も `field` は `None` となる。

`prepare_mapping` と `apply_mapping` は LLVM AOT で利用できる。公開 MIR では `execution.mir.operation_unsupported` を返す。

`generate_from_sample`、`merge_schemas`、`optimize_schema` は dynamic / optimization 群として保留する。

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
| 差分を review する手順の例 | [S3-7-G1-E01-config-diff-review.reml](../config/tests/matrix/S3-7-G1-E01-config-diff-review.reml) を参照する。 |

差分 review の例は、型と補助関数をローカルに定義して手順を示す。標準 API の実装を検証した証拠としては扱わず、例の構成と各 API の契約を読み分ける。

## 10. `std.db` との境界

schema のモデルと評価を定める本章から、運用上の処理を次のように分ける。

| 対象 | 責務を持つ側 |
| --- | --- |
| migration の計画、検証、実行、rollback | [`std.db`](../db/reference.md) の `std.db.migration.*`。 |
| `diff_to_table` / `render_summary` など、人が読むための表示補助 | migration / tooling 側の運用境界。schema の正本には含めない。 |
| manifest、schema のモデル・差分・品質評価・統計、portable codec | 本章の `std.encode.*`。§1の責務分担と各節の公開契約を参照する。 |

`std.db.migration.*` は現行物理互換名であり、論理正準配置は公式 package `reml-official-db` の `official.db.migration.*` である。両者の対応と利用条件は、[`std.db`](../db/reference.md)の§1.1に従う。
