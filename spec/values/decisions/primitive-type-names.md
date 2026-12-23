# Reml の基本型名を小文字にする方針

現在の対応範囲は仕様・API 参照資料を優先します。

2026-12-24 追記。表の「移行前の表記」は互換表記としての受理を終了した。旧名は組み込み型を指さず、利用者の宣言がなければ未解決の型名になる。

2026-12-09 JST 採用。Reml のソースに書く基本型名は、固定幅の数値に `i32`・`u32`・`f64`、真偽値と文字に `bool`・`char`、文字列に `string` を使う。固定幅の数値は短く書いても幅が分かり、`label: string` や `Option < string >` では文字列型だと読み取りやすい。

## 採用する表記

| 種類 | 移行前の表記 | 採用する表記 |
| --- | --- | --- |
| 固定幅の符号付き整数 | `Int8`, `Int16`, `Int32`, `Int64` | `i8`, `i16`, `i32`, `i64` |
| 固定幅の符号なし整数 | `UInt8`, `UInt16`, `UInt32`, `UInt64` | `u8`, `u16`, `u32`, `u64` |
| 固定幅の浮動小数点 | `Float32`, `Float64` | `f32`, `f64` |
| 日常用の数値エイリアス | `Int`, `UInt`, `Float` | `int`, `uint`, `float` |
| 真偽値と文字 | `Bool`, `Char` | `bool`, `char` |
| 文字列とバイト列 | `Str`, `Bytes` | `string`, `bytes` |
| 単位型 | `()` | `()` |

小文字化の対象は表の型名と数値エイリアス。`Option<T>`、`Result<T, E>`、`List<T>`、`MemorySize` や利用者定義の `Reading` などの公開型には、既存の `PascalCase` 規約を適用する。 [基本型の仕様](../values-and-types.md#a1-プリミティブ基本型) · [バイト列の仕様](../../../libraries/std/text/reference.md#5-文字列型の層構造) · [公開型の命名規約](../../../docs/reference/project/code-style-guide.md#4-命名規約)

## 型の意味

新しい綴りは、表で対応する現在の型と同じ型を指す。`int`、`uint`、`float` はそれぞれ `i64`、`u64`、`f64` の透明な別名で、ターゲットにかかわらず幅は 64 ビット。期待型のない整数リテラルは `int`、小数リテラルは `float` に解決する。 `string` は不変の UTF-8 文字列で、借用は `&string` と書く。 `char` は Unicode スカラ値を表し、`bytes` は生のバイト列を所有する。 [数値型の同一性](../values-and-types.md#a11-数値型identityとlayout型) · [文字列と借用](../values-and-types.md#a1-プリミティブ基本型) · [文字列型の層構造](../../../libraries/std/text/reference.md#5-文字列型の層構造)

## コード例

固定幅の型、文字列、和型を一緒に使った場合の表記。

```reml
type alias Reading = { sensor_id: i32, label: string, celsius: f64 }

fn alert(
  reading: Reading,
  threshold: f64,
  enabled: bool
) -> Option < string > {
  if enabled && reading.celsius >= threshold then Some(reading.label) else None
}

fn indicator(enabled: bool) -> char = if enabled then '+' else '-'
```

型注釈と `as` のキャスト先は、この表記を既存の組み込み型に解決する。局所で同名の型エイリアスを宣言した場合は、両方の位置で局所宣言を優先する。コンパイラの型識別子と MIR の型表現は従来の型と一致する。

## 仕様と実装への反映時に確認すること

- プロファイル6は `x as i32` を受理する。型注釈とキャストで同じ型に解決し、値域、変換失敗時の挙動、MIR の型トークン、ABI 表現を既存契約と照合する。 [キャストのパーサー](../../../compiler/syntax/src/parser/expr_cast.rs) · [数値型と MIR 表記](../values-and-types.md#a11-数値型identityとlayout型)
- `i32` や `string` を利用者定義型に使っているコードでは、名前解決が意図せず変わらないことを確かめる。旧名はプロファイル6の互換表記として受理し、置換で参照先が変わる箇所には自動修正を提案しない。 実装計画
- 公開 API の型注釈、公式例、診断、LSP のホバーと補完を採用表記にそろえる。ソースを移行する際は、解決先が組み込み型である参照を更新対象にする。
