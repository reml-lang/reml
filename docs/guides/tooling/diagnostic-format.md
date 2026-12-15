# 診断出力フォーマット仕様

**対象フェーズ**: Phase 1-6 開発者体験整備
**最終更新**: 2025-10-10

## 概要

Reml コンパイラ (`remlc`) は、エラー、警告、情報メッセージを含む診断情報を複数の形式で出力できます。このドキュメントでは、テキスト形式とJSON形式の診断出力仕様を説明します。

## テキスト形式

### 基本構造

診断メッセージは以下の要素で構成されます：

```
<ファイル名>:<行>:<列>: <重要度>[<コード>] (<ドメイン>): <メッセージ>
   <行番号> | <ソースコード行>
            <ポインタ>
補足: <追加情報>
```

### 例

```
/tmp/test_error.reml:2:3: エラー[E7006] (型システム): 条件式がBool型ではありません
   1 | fn main() -> i64 =
   2 |   if 42 then 1 else 0
         ^^
補足: 期待される型: Bool
補足: 実際の型:     i64
```

### カラー出力

`--color=always` オプションを使用すると、ANSI エスケープシーケンスによる色付け出力が有効になります：

- **エラー**: 赤 (ANSI 91)
- **警告**: 黄 (ANSI 93)
- **情報**: 青 (ANSI 94)
- **行番号**: シアン (ANSI 36)
- **ポインタ**: 重要度と同じ色

カラーモードは以下の優先順位で決定されます：

1. `NO_COLOR` 環境変数が設定されている場合は常に無効
2. `--color=always` の場合は常に有効
3. `--color=never` の場合は常に無効
4. `--color=auto` の場合（デフォルト）:
   - `FORCE_COLOR` が設定されている場合は有効
   - 出力先が TTY の場合は有効
   - それ以外は無効

### ソースコードスニペット

診断メッセージには、エラー位置の前後1行を含むソースコードスニペットが表示されます：

```
   1 | fn main() -> i64 =
   2 |   if x then 1 else 0
         ^^
   3 |   end
```

## JSON 形式

### 基本構造

`--format=json` オプションを使用すると、機械判読可能な JSON 形式で診断が出力されます。

### Reml 独自形式（デフォルト）

```json
{
  "diagnostics": [
    {
      "severity": "error",
      "code": "E7001",
      "domain": "型システム",
      "message": "型が一致しません",
      "location": {
        "file": "/path/to/file.reml",
        "line": 1,
        "column": 18,
        "end_line": 1,
        "end_column": 24
      },
      "notes": [
        "期待される型: i64",
        "実際の型:     String"
      ],
      "expected": [
        "型 'i64'"
      ]
    }
  ]
}
```

### フィールド説明

- **severity**: 重要度（`"error"`, `"warning"`, `"note"`）
- **code**: エラーコード（例: `"E7001"`）
- **domain**: 診断ドメイン（`"構文解析"`, `"型システム"` など）
- **message**: 1行要約メッセージ
- **location**: エラー位置情報
  - **file**: ファイルパス
  - **line**: 開始行番号（1始まり）
  - **column**: 開始列番号（1始まり）
  - **end_line**: 終了行番号
  - **end_column**: 終了列番号
- **notes**: 追加情報のリスト（オプション）
- **expected**: 期待される入力のリスト（オプション）
- **fixits**: 修正提案のリスト（オプション）

### 構造化メタデータの扱い

- `Diagnostic.extensions` と `Diagnostic.audit_metadata` には、公開モジュール名とは別に安定した検索キーを入れることがあります。
- たとえば data quality / histogram 系診断では、runtime は統計詳細を `numeric.statistics.*` に保持しつつ、`std.encode.schema.*` 側の検索語彙として同じ値を `data.stats.*` にも転写します。
- このとき `data.stats.invalid_bucket` は schema/data quality 側の診断コード、`numeric.statistics.*` は runtime 内部の統計 payload キーであり、どちらも旧公開名 alias とは別の構造化診断キーとして扱います。
- 詳細な契約は [std.encode.schema / std.db.migration](../../../libraries/std/encode/reference.md) を正本とします。

### 代表的な警告コード

- `effects.contract.must_await` : `@must_await` が付いた関数の戻り値（`Future`/`Task`）を await せずに破棄した場合に警告。
- `effects.async.task_unjoined` : `std.concurrency.*` 側の spawn API で生成された Task が `join` されないまま終了した場合に警告。

### LSP 互換形式

LSP（Language Server Protocol）互換の JSON 形式も将来的にサポート予定です（Phase 2）。

## コマンドラインオプション

### 診断関連オプション

| オプション | 説明 | デフォルト |
|-----------|------|-----------|
| `--format <text\|json>` | 出力形式 | `text` |
| `--color <auto\|always\|never>` | カラーモード | `auto` |

### 環境変数

| 変数名 | 説明 |
|--------|------|
| `NO_COLOR` | 設定されている場合、カラー出力を無効化 |
| `FORCE_COLOR` | 設定されている場合、カラー出力を強制的に有効化 |
| `REMLC_LOG` | ログレベル（`error`, `warn`, `info`, `debug`） |

## 使用例

### テキスト形式（デフォルト）

```bash
remlc input.reml
```

### JSON 形式

```bash
remlc input.reml --format=json
```

### カラー出力を常に有効

```bash
remlc input.reml --color=always
```

### カラー出力を無効

```bash
remlc input.reml --color=never
```

### JSON 形式でパイプライン処理

```bash
remlc input.reml --format=json 2>&1 | jq '.diagnostics[0].message'
```

## 構造化 envelope

公式 CLI は人間向け整形とは別に、`CliDiagnosticEnvelope` 相当の NDJSON を出力する。最小項目は次のとおり。

```json
{
  "command": "Check",
  "phase": "Reporting",
  "diagnostics": [],
  "summary": {
    "inputs": ["libraries/std/diagnostics/tests/examples/pipeline_branch.reml"],
    "started_at": "2026-03-11T00:00:00Z",
    "finished_at": "2026-03-11T00:00:00Z",
    "artifact": null,
    "stats": {
      "diagnostic_count": 0,
      "stream_meta": {
        "packrat_enabled": true,
        "bridge": null
      }
    }
  },
  "exit_code": { "label": "success", "value": 0 }
}
```

- `command`, `phase`, `run_id` は監査 metadata と相関できる値を使います。
- `summary.stats` は自由領域ですが、`diagnostic_count` は常に持たせます。
- streaming/recover を扱う実装では `stream_meta.packrat_enabled`, `stream_meta.bridge` などをここへ入れます。

## CLI エラー報告サンプルの運用

- CLI エラー報告サンプルは仕様本体ではなく、`libraries/std/diagnostics/tests/examples/` とその golden を正本として管理します。
- `pipeline_success.expected.audit.jsonl`, `pipeline_branch.expected.diagnostic.json` のようなサンプルは、`CliDiagnosticEnvelope` と監査ログの回帰確認に使います。
- 更新時は `dev/examples/run_examples.sh --suite std_system_diagnostics --with-audit --update-golden` を実行し、`schema_version`, `diagnostic_count`, `stream_meta.*`, `event.kind`, `pipeline.*` の差分を確認します。
- 実行例や NDJSON の大きな断片はこのガイドへ置き、仕様章には最小契約だけを残します。

## Stable diagnostic wire 4.0.0

current writerは各診断へ`schema_version = "4.0.0"`、`position_encoding = "utf8-byte"`、1基底の行・列、排他的終了位置を出力します。`source`にはpath、内容のSHA-256、利用可能ならdocument versionを含めます。readerは移行用の`4.0.0-alpha` fixtureを受理できますが、stable writerがalphaを生成してはなりません。FixItの適用前にはsource hash/version、範囲、UTF-8境界を照合し、重なるeditまたは同一点への複数insertを拒否します。

`--output human` では、同じ範囲の開始位置を書記素クラスタ単位の1始まりの列で表示します。`--output lsp` とLSPサーバーは、診断を生成したソースから0始まりの行とUTF-16コード単位の `character` を求めます。CRLFはどの出力でも一つの改行として扱います。 [位置情報とUnicodeモデル](../../../spec/source/source-text.md#エラーレポートと位置情報-span)

## 関連仕様書

- [std.errors.diagnostic / std.system.diagnostics](../../../libraries/std/system/reference.md) - 診断モデル本体
- [std.system.audit](../../../libraries/std/system/reference.md) - 監査メタデータと `audit_id`
- [std.tools.cli](../../../libraries/std/system/reference.md) - CLI envelope の最小契約
- [std.parse](../../../libraries/std/parse/reference.md) - parse 基本契約
- [std.parse.recovery](../../../libraries/std/parse/reference.md) - recover / FixIt

## 実装

診断フォーマット出力は以下の実装で構成されています：

- `compiler/frontend/src/bin/reml_frontend.rs` - テキスト/JSON 形式の出力組み立て

---

**作成日**: 2025-10-10
**Phase**: 1-6 開発者体験整備
