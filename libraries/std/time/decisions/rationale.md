# libraries/std/time の設計判断

比較時の記録から、この領域の判断と理由を収録しています。現在の規則と対応範囲は仕様・API 参照資料を優先します。

## N53 日時と単調時計の型と取得API

2026-12-03 JST 採用。`Timestamp` は壁時計の日時を表し、`std.time.now()` から取得する。日時の書式化・保存には `Timestamp` を使う。`Instant` は単調時計の時刻点を表し、`std.time.instant_now()` から取得する。`elapsed` は `Instant` を受けて `Duration` を返し、待機期限の判定も単調時計を使う。`Instant` を日時の書式化へ渡すと型検査で拒否する。 [変更前の時計取得API](../reference.md#513-clocksleeptimer-と-test-clock) [経過時間と期限](../reference.md#512-arithmetic-と-deadline) 変更前の書式化の実測

初回リリース前に、`std.time.monotonic_now()` の利用箇所を `std.time.instant_now()` に、`std.time.timestamp_now()` の利用箇所を `std.time.now()` に移し、時計取得の公開入口をこの二つに揃える。公開の `Time` 効果および時計提供元にも、日時を返す操作は `Timestamp`、単調時計の時刻点を返す操作は `Instant` という区別を適用する。 [Time効果の契約](../reference.md#52-time-効果-surface) [時計提供元と補助API](../reference.md#7-clockprovider-と補助-api) 実施項目と検証

## N54 待機の取消しと失敗の共通契約

2026-12-03 JST 採用。`std.time.sleep` と `Time` 効果の `sleep` は、待機時間 `Duration` と `Cancellation` を明示的に受け取り、`Result<(), AsyncError>` を返す。待機に必要な効果は両入口とも `time` と `io.async` とする。 [変更前のモジュール待機](../reference.md#513-clocksleeptimer-と-test-clock) [変更前のTime効果](../reference.md#52-time-効果-surface)

| 待機の状態 | 結果 |
| --- | --- |
| 待機が完了した | `Ok(())`。完了が確定した後に取消しが届いた場合も成功とする。 |
| 開始時に取消し済み、または完了前に取消しを検知した | `Err` の種別は `AsyncErrorKind::Cancelled`。 |
| 時計や待機を提供する実行環境が失敗した | `Err` の種別は `AsyncErrorKind::RuntimeUnavailable`。元の原因を診断に保持する。 |

効果版は、ハンドラがある場合に、待機時間と呼び出し側が渡した `Cancellation` をハンドラへ渡す。ハンドラがない場合は通常の時計提供元を使う。仮想時計を使う場合も、呼び出し側は同じ結果と効果の契約で待機を扱う。 [非同期処理のエラー契約](../../concurrency/reference.md#12-stdconcurrencytask-asyncerror-契約) N28の取消しと完了 [.NETのTask.Delay](https://learn.microsoft.com/en-us/dotnet/api/system.threading.tasks.task.delay) [Tokioのテスト用時計](https://docs.rs/tokio/latest/tokio/time/fn.pause.html) [Goのテスト用時計](https://pkg.go.dev/testing/synctest#hdr-Time)

F249・F253への反映時には、仕様と公開署名、モジュール・効果の実行経路、ハンドラと利用例を揃える。同じ仮想時計を使い、通常完了、待機前と待機中の取消し、完了確定後の取消し、時計提供元の失敗を両入口で対照する。効果版ではハンドラの優先と通常の時計提供元への委譲を確認し、公開の効果および元の原因を含む診断も照合する。 F249・F253の実行台帳

## N55 日時書式と地域時刻の公開契約

2026-12-03 JST 採用。`std.time` の `TimeFormat::Custom` は、年・月・日・時・分・秒などの数値書式と、単引用符で囲むリテラルを提供する。対応する記号と桁数を仕様に列挙する。例えば `yyyy-MM-dd'T'HH:mm:ss` は同じ日時に対して同じ数値書式を返す。月名を求める `MMMM` などの未対応記号や閉じていない引用符は、該当箇所が分かる診断で返す。 [変更前の書式仕様](../reference.md#6-フォーマットとタイムゾーン) [Javaの書式・ロケール・ゾーン指定](https://docs.oracle.com/en/java/javase/26/docs/api/java.base/java/time/format/DateTimeFormatter.html)

標準のタイムゾーンはUTCと明示した固定オフセットを扱う。`Custom` でオフセットのない入力を読む場合はUTCと解釈する。例えば同じ日付の `09:00+09:00` と `00:00Z` は、オフセット付きの入力として読むと同じ時点を表す。地域名は `official.time.civil` のタイムゾーンデータベースで解決する。現地時刻の候補が二つある場合は `Reject`・`Earlier`・`Later` で方針を明示し、存在しない現地時刻はエラーにする。 [公式のデータベース](../../../plugins/time/reference.md#41-database-identity-and-lookup) [公式の地域時刻と夏時間](../../../plugins/time/reference.md#43-zone-conversion-and-dst) [Pythonのzoneinfo](https://docs.python.org/3/library/zoneinfo.html) [Temporalの曖昧な時刻の扱い](https://tc39.es/proposal-temporal/docs/timezone.html)

月名や曜日名など、言語に依存する表示は、ロケールを明示する公式側の機能として扱う。ロケールデータの固定はN188の方針に従う。F255の反映時には、引用付き数値書式と不正な書式、オフセットなしのUTC解釈と同じ時点を表す固定オフセット、未知のゾーン、地域時刻の候補が二つある場合と存在しない場合を対照する。言語別の表示は、指定したロケールとデータ版で結果を確認する。 [N188の設計判断](../../../plugins/time/decisions/rationale.md#n188-ロケールデータの固定と翻訳選択の再現性) F255の実行台帳

## 日付の交換の上限と、試験用の時計の後始末

2026-12-31 JST 保留。日付と時刻の文字列、暦、タイムゾーンのデータ、期間、精度には、まとめて定めた上限がない。各操作の範囲の検査に従う。外から受け取った文字列で処理が長引く例が見つかったら、上限を定める。

`std.testing` の一時ファイル、試験用の時計、乱数は、それぞれが自分で後始末をする。三つを一緒に使う試験で解放の順序が問題になったら、後始末の持ち主を一つにまとめる。
