# 監査・メトリクス運用ガイド

診断 JSON、監査ログ、メトリクスの整合性を確認する。実測値は実行条件、対象コミットとともに記録する。

## 入力と検査

- [診断 JSON の検証](../../../dev/json-schema/validate-diagnostic-json.sh)には[診断スキーマ](../../../compiler/frontend/schemas/diagnostic.schema.json)と[検査用の入力](../../schemas/README.md)を使用する。
- [監査スキーマ](../../../dev/runtime/audit-schema.json)を変更したら、[システム API の契約](../../../libraries/std/system/reference.md)と照合する。
- 監査ログから[インデックスを作成](../../../dev/ci/create-audit-index.py)し、[メタデータを検証](../../../dev/ci/verify-audit-metadata.py)する。集計結果は `reports/audit/`、診断の検査結果は `reports/spec-audit/` に保存する。

## 記録する指標

| 指標 | 確認事項 |
| --- | --- |
| `diagnostic.audit_presence_rate` | 診断 JSON と監査ログの必須キー |
| `iterator.stage.audit_pass_rate` | `effect.stage.iterator.*` の Stage と Capability の整合性 |
| `core_io.effect_matrix_pass_rate` | `std.io` と `std.path` の効果と Capability |
| `numeric_time.effect_matrix_pass_rate` | 数値と時刻の API の効果と Capability |
| `runtime.capability_validation` | 実行時の Capability と Stage の判定 |
| `text.mem.zero_copy_ratio` | Text と Bytes のゼロコピー比率 |
| `numeric_time.metric_point_presence_rate` | 数値と時刻の API が送出する `MetricPoint` と監査メタデータ |

以前の集計スクリプトと計画書の比較表は本体に含まれない。指標を報告するときは入力、集計方法、分母と分子を併記し、計測していない項目は未確認とする。

## Numeric/Time の `MetricPoint` 運用

- `std.math` / `std.time` が出力する統計・時計系メトリクスは、個別 JSON ではなく `MetricPoint` に正規化して監査ログへ送る。
- `latency.mean`, `latency.p95`, `clock.syscall.count`, `time.sleep.waited` のような名称は `metric_point.name` へ入れ、単位は `metric_point.unit` に分離する。
- `QuantilePoint` や `Duration` は送出前に scalar 値へ変換し、元の意味は `metric_point.source` や `extensions` へ残す。
- 監査の記録では `AuditId` を省略せず、numeric/time と diagnostics の追跡単位を揃える。

## Diagnostics / Streaming KPI

- diagnostics transport の KPI は `diagnostic_count`, `by_severity`, `by_code`, `stream_meta.packrat_enabled`, `stream_meta.bridge` を基礎系列とする。
- streaming recover 系の集計では `parser.stream.*` 名前空間を使い、`packrat_enabled`, `checkpoint_count`, `outcome`, `bridge` の整合を確認する。
- CLI JSON, LSP data, 監査ログの 3 経路で同じ値が再構成できることを pass 条件とする。

## Net 監査メタデータ欠落の運用

- `net.audit.missing_metadata` は、そのネットワークイベントの必須キーが欠落したときに warning として追加する。 [イベントごとの契約](../../../libraries/std/net/reference.md#10-監査ログと診断キー)
- 診断キーそのものと最小 metadata 契約は [`std.system`](../../../libraries/std/system/reference.md), [`std.system`](../../../libraries/std/system/reference.md), [`std.net`](../../../libraries/std/net/reference.md) を正本とし、本書では検出・集計・CI 判定だけを扱う。
- `scripts/validate-diagnostic-json.sh` または監査メタデータ検証ジョブは、`Diagnostic.domain = Net` または `event.kind = net.*` を持つレコードに対して必須キー欠落を数え、`diagnostic.audit_presence_rate` に含める。
- `net.audit.missing_metadata` が発生した場合、CI では少なくとも `event.kind`, `module`, `helper`, `net.url` の有無、`net.elapsed_ms` の欠落理由をサマリへ残す。
- retry / timeout / capability 差異によって値が空になる実装では、キー自体は `null` で残し、完全欠落と区別する。

## HTTPの終了結果の集計

`REML_EFFECT_LOG_PATH` で取得した監査ログを入力する。複数のログを集計する場合は `--log` を繰り返す。`--as-of` を指定すると、RFC 3339の時刻を基準に再集計できる。省略時は実行時点を使う。

```sh
cargo xtask net-http-audit --log http-audit.jsonl --observation-ms 15000
```

同じ `audit_id` の終了イベントを呼び出し一件として数える。同一レコードの重複を除き、同じIDに異なる終了イベントがあれば `conflicting_finish` に数える。開始か要求だけを観測した呼び出しは、観測期限の前なら `in_progress`、期限に達したら `unobserved` とする。相関情報を持たない旧形式の要求・応答は `legacy_events` で数える。

通信失敗率の分子は `transport_error` と `timed_out`、分母はこれらに `response_complete` を加えた件数とする。分母が0のとき、`failure_rate` は `null` になる。`cancelled`、`rejected`、進行中、結果未観測、終了結果の競合は別に報告する。`warnings` に欠落キーと入力行を記録する。明示された `null` と実測ゼロはキー欠落として扱わない。 [HTTP監査の契約](../../../libraries/std/net/reference.md#10-監査ログと診断キー)

## 関連ドキュメント

- [クロスコンパイルとCIの検証](../runtime/cross-compilation.md#5-ci-テンプレートgithub-actions例)
- [監査情報の公開契約](../../../runtime/reference/diagnostics-audit-capabilities.md#15-stdsystemaudit-ガイドへ委ねる運用詳細)
